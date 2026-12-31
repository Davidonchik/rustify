//! Apple Music-style lyrics from lrc.red: TTML with a time for every word or syllable, the voice of
//! every line, and backing vocals. The matching and the reading are Isle's (zickrian/isle).
use super::{cues, right_to_left, LyricLine, Lyrics, LRCLIB_AGENT, LONGEST_MS, MOST_LETTERS, MOST_LINES};
use crate::catalog::Track;
use crate::client::ApiClient;
use crate::error::SpotifyError;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde_json::Value;

const SITE: &str = "https://lrc.red";
/// A word's end this close to its beginning was cut off and says nothing.
const MIN_WORD_MS: u64 = 80;
const MOST_BYTES: usize = 2 << 20;

/// A title and artist as a search takes them.
pub(super) fn search_terms(title: &str, artist: &str) -> (String, String) {
    const NOISE: [&str; 14] = ["official", "video", "audio", "lyric", "lyrics", "visualizer", "mv", "m/v", "hd", "4k", "remaster", "remastered", "live", "explicit"];
    let mut clean = String::new();
    let mut rest = title.split(" | ").next().unwrap_or(title);
    while let Some(start) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[start] == b'(' { ')' } else { ']' };
        let Some(length) = rest[start..].find(close) else { break };
        let inner = rest[start + 1..start + length].to_lowercase();
        clean.push_str(&rest[..start]);
        if !inner.split_whitespace().any(|w| NOISE.contains(&w)) {
            clean.push_str(&rest[start..start + length + 1])
        }
        rest = &rest[start + length + 1..];
    }
    clean.push_str(rest);
    let mut title = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    for marker in [" ft. ", " feat. ", " ft ", " feat "] {
        let lower = title.to_lowercase();
        // Lowercasing can change lengths outside ASCII.
        if let Some(at) = lower.find(marker).filter(|_| lower.len() == title.len()) {
            if title.is_char_boundary(at) {
                title.truncate(at)
            }
        }
    }
    (title.trim().to_owned(), artist.trim().to_owned())
}

fn name_key(text: &str) -> String {
    let same: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{2bc}' | '`' | '\u{b4}' => '\'',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c => c,
        })
        .collect();
    same.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Names written alike: one holds the other.
pub(super) fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (name_key(a), name_key(b));
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// The ISRC of the search result that is this song. Better none than a wrong one.
fn pick_song(answer: &Value, title: &str, artist: &str, length_s: f64) -> Option<String> {
    let first = |v: &Value, names: &[&str]| names.iter().find_map(|n| v.get(*n).filter(|v| !v.is_null()).cloned());
    let list = match answer {
        Value::Array(list) => list.clone(),
        other => first(other, &["results", "hits", "songs", "data", "items"])?.as_array()?.clone(),
    };
    struct Hit {
        isrc: String,
        title: String,
        artists: Vec<String>,
        seconds: f64,
    }
    let hits: Vec<Hit> = list
        .iter()
        .filter_map(|v| {
            let text = |v: Value| v.as_str().map(str::to_owned);
            let isrc = first(v, &["isrc", "ISRC"]).and_then(text).filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))?;
            let artists = match v.get("artists").and_then(Value::as_array) {
                Some(all) => all.iter().filter_map(|a| a.get("name").unwrap_or(a).as_str().map(str::to_owned)).collect(),
                None => first(v, &["artist", "artistName", "artist_name"]).and_then(text).into_iter().collect(),
            };
            let duration = first(v, &["duration", "duration_ms", "durationMs", "length"]).and_then(|d| d.as_f64().or_else(|| d.as_str()?.parse().ok())).unwrap_or(0.);
            // Milliseconds or seconds: no song lasts a thousand seconds here.
            let seconds = if duration > 1000. { duration / 1000. } else { duration };
            Some(Hit { isrc, title: first(v, &["name", "title", "trackName", "track_name"]).and_then(text).unwrap_or_default(), artists, seconds })
        })
        .collect();
    let fits = |h: &Hit, within: f64| length_s <= 0. || h.seconds == 0. || (h.seconds - length_s).abs() <= within;
    let by_artist = |h: &Hit| h.artists.iter().any(|a| same_name(a, artist));
    // The artist a song is listed under is sometimes only named in the other side's title.
    let names_artist = |h: &Hit| by_artist(h) || same_name(&h.title, artist);
    hits.iter()
        .find(|h| by_artist(h) && same_name(&h.title, title) && fits(h, 3.))
        .or_else(|| hits.iter().find(|h| by_artist(h) && fits(h, 2.)))
        .or_else(|| hits.iter().find(|h| length_s > 0. && same_name(&h.title, title) && fits(h, 2.) && names_artist(h)))
        .map(|h| h.isrc.clone())
}

/// lrc.red finds nothing for a query with a bracket in it.
fn without_brackets_part(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => (),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

async fn get(api: &ApiClient, url: &str) -> Result<Option<Vec<u8>>, SpotifyError> {
    match api.get_public_bytes(url, &[("User-Agent", LRCLIB_AGENT)]).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(SpotifyError::Status { status: 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

async fn search(api: &ApiClient, title: &str, artist: &str, length_s: f64) -> Result<Option<String>, SpotifyError> {
    let Ok(url) = reqwest::Url::parse_with_params(&format!("{SITE}/search.json"), [("q", format!("{title} {artist}"))]) else { return Ok(None) };
    let Some(bytes) = get(api, url.as_str()).await? else { return Ok(None) };
    Ok(pick_song(&serde_json::from_slice(&bytes)?, title, artist, length_s))
}

pub(super) async fn load(api: &ApiClient, track: &Track) -> Result<Option<Lyrics>, SpotifyError> {
    let artist = track.artists.first().map_or(&track.artist_names, |a| &a.name);
    let (title, artist) = search_terms(&track.title, artist);
    if title.is_empty() || artist.is_empty() {
        return Ok(None);
    }
    let length_s = track.duration_ms as f64 / 1000.;
    let mut isrc = search(api, &title, &artist, length_s).await?;
    let plain = without_brackets_part(&title);
    if isrc.is_none() && !plain.is_empty() && plain != title {
        isrc = search(api, &plain, &artist, length_s).await?;
    }
    let Some(isrc) = isrc else { return Ok(None) };
    let Some(bytes) = get(api, &format!("{SITE}/s/{isrc}.ttml")).await? else { return Ok(None) };
    Ok(std::str::from_utf8(&bytes).ok().and_then(parse_ttml))
}

/// "12.345", "1:02.5", "00:01:02.500" or "12.5s" in milliseconds.
fn clock(value: &str) -> Option<u64> {
    let value = value.trim();
    let value = value.strip_suffix('s').unwrap_or(value);
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let (seconds, above) = parts.split_last()?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (whole, fraction) = seconds.split_once('.').map_or((*seconds, None), |(w, f)| (w, Some(f)));
    if !digits(whole) || fraction.is_some_and(|f| !digits(f)) || !above.iter().all(|p| digits(p)) {
        return None;
    }
    let mut total = 0f64;
    for part in above {
        total = total * 60. + part.parse::<f64>().ok()?;
    }
    total = total * if above.is_empty() { 1. } else { 60. } + seconds.parse::<f64>().ok()?;
    let ms = (total * 1000.).round();
    (ms <= LONGEST_MS as f64).then_some(ms as u64)
}

/// The value of an attribute, whatever its namespace is called.
fn attr(element: &BytesStart, name: &str, reader: &Reader<&[u8]>) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|a| super::xml_name(a.key.as_ref()) == name.as_bytes())
        .and_then(|a| a.decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder()).ok().map(|v| v.into_owned()))
}

#[derive(Clone)]
struct Word {
    from: u64,
    until: Option<u64>,
    text: String,
}

/// The words or backing vocals of one paragraph, as they are collected.
#[derive(Default)]
struct Voice {
    words: Vec<Word>,
    /// Text that no timed span holds.
    bare: String,
    space: bool,
}

struct Span {
    skip: bool,
    background: bool,
    from: Option<u64>,
    until: Option<u64>,
    text: String,
    /// It holds other spans, so its own text is only what stands between them.
    parent: bool,
}

struct Paragraph {
    from: u64,
    until: Option<u64>,
    voice: String,
    group: bool,
    chorus: bool,
    lead: Voice,
    back: Voice,
}

fn is_background(role: Option<&str>) -> bool {
    role.is_some_and(|r| r.split_whitespace().any(|r| r == "x-bg"))
}

/// Words with the spaces at the ends of the line gone, and none that are only spaces.
fn tidy(words: &mut Vec<Word>) {
    words.retain(|w| !w.text.trim().is_empty());
    if let Some(first) = words.first_mut() {
        first.text = first.text.trim_start().to_owned();
    }
    if let Some(last) = words.last_mut() {
        last.text = last.text.trim_end().to_owned();
    }
}

/// A line out of its words, or out of its bare text when nothing is timed.
fn line(from: u64, until: Option<u64>, words: &[Word], bare: &str) -> Option<LyricLine> {
    let until = until.filter(|t| *t > from);
    if words.is_empty() {
        let text: String = bare.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MOST_LETTERS).collect();
        return (!text.is_empty()).then(|| LyricLine { start_ms: from, end_ms: until, words: text, ..Default::default() });
    }
    let text: String = words.iter().map(|w| w.text.as_str()).collect::<String>().chars().take(MOST_LETTERS).collect();
    let parts: Vec<LyricLine> = words.iter().map(|w| LyricLine { start_ms: w.from, end_ms: w.until, words: w.text.clone(), ..Default::default() }).collect();
    Some(LyricLine { start_ms: from, end_ms: until, syllables: cues(&text, &parts).unwrap_or_default(), words: text, ..Default::default() })
}

/// The backing vocals of a paragraph, without the brackets they are written in.
fn backing(start: u64, until: Option<u64>, mut voice: Voice) -> Option<LyricLine> {
    let strip = |s: &str| s.replace(['(', ')', '\u{ff08}', '\u{ff09}'], "");
    for word in &mut voice.words {
        word.text = strip(&word.text);
    }
    tidy(&mut voice.words);
    // A space that ends one word is not repeated by the next.
    for i in 1..voice.words.len() {
        if voice.words[i - 1].text.ends_with(char::is_whitespace) {
            voice.words[i].text = voice.words[i].text.trim_start().to_owned();
        }
    }
    let from = voice.words.first().map_or(start, |w| w.from);
    let end = voice.words.iter().filter_map(|w| w.until).max().or(until);
    line(from, end, &voice.words, &strip(&voice.bare))
}

/// Puts the backing vocals of a paragraph of their own under the line before it.
fn merge(into: &mut Option<Box<LyricLine>>, more: LyricLine) {
    let Some(old) = into else {
        *into = Some(Box::new(more));
        return;
    };
    let parts = |l: &LyricLine| -> Vec<Word> {
        let mut out = Vec::with_capacity(l.syllables.len());
        for (i, s) in l.syllables.iter().enumerate() {
            let end = l.syllables.get(i + 1).map_or(l.words.len(), |n| n.start);
            out.push(Word { from: s.start_ms, until: s.end_ms, text: l.words[s.start..end].to_owned() });
        }
        out
    };
    let (mut words, new) = (parts(old), parts(&more));
    if words.is_empty() || new.is_empty() {
        old.words = format!("{} {}", old.words, more.words).trim().to_owned();
        old.syllables.clear();
        old.end_ms = old.end_ms.max(more.end_ms);
        return;
    }
    words.extend(new);
    words.sort_by_key(|w| w.from);
    for i in 1..words.len() {
        if !words[i - 1].text.ends_with(char::is_whitespace) && !words[i].text.starts_with(char::is_whitespace) {
            words[i].text.insert(0, ' ');
        }
    }
    let from = old.start_ms.min(more.start_ms);
    let until = old.end_ms.max(more.end_ms);
    if let Some(joined) = line(from, until, &words, "") {
        **old = joined;
    }
}

fn finish_paragraph(mut p: Paragraph, lines: &mut Vec<LyricLine>) {
    tidy(&mut p.lead.words);
    let back = backing(p.from, p.until, p.back);
    if p.chorus {
        // A paragraph of backing vocals belongs under the line before it.
        let Some(back) = back else { return };
        match lines.last_mut() {
            Some(last) => merge(&mut last.background, back),
            None => lines.push(LyricLine { voice: p.voice, group: p.group, ..back }),
        }
        return;
    }
    let lead = line(p.from, p.until, &p.lead.words, &p.lead.bare);
    let mut lead = match (lead, &back) {
        (Some(lead), _) => lead,
        (None, Some(_)) => LyricLine { start_ms: p.from, end_ms: p.until.filter(|t| *t > p.from), ..Default::default() },
        (None, None) => return,
    };
    lead.voice = p.voice;
    lead.group = p.group;
    lead.background = back.map(Box::new);
    lines.push(lead);
}

/// Reads Apple-style TTML: a `<p>` for every line, a `<span>` for every word. Spans with the role
/// `x-bg` are backing vocals. Spans with other roles, such as translations, are left out.
pub(super) fn parse_ttml(source: &str) -> Option<Lyrics> {
    if source.len() > MOST_BYTES {
        return None;
    }
    let mut reader = Reader::from_str(source);
    reader.config_mut().trim_text(false);
    let mut groups: Vec<String> = Vec::new();
    let mut body_voice = None;
    let mut divs: Vec<Option<String>> = Vec::new();
    let mut paragraph: Option<Paragraph> = None;
    let mut spans: Vec<Span> = Vec::new();
    let mut lines: Vec<LyricLine> = Vec::new();
    let mut language = None;
    let text_of = |text: &str, spans: &mut Vec<Span>, p: &mut Paragraph| {
        if spans.iter().any(|s| s.skip) {
            return;
        }
        if text.trim().is_empty() {
            (p.lead.space, p.back.space) = (true, true);
        }
        let background = p.chorus || spans.iter().any(|s| s.background);
        match spans.last_mut() {
            Some(span) if span.from.is_some() => span.text.push_str(text),
            _ if text.trim().is_empty() => (),
            _ if background => p.back.bare.push_str(text),
            _ => p.lead.bare.push_str(text),
        }
    };
    loop {
        let event = reader.read_event().ok()?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name();
                match super::xml_name(name.as_ref()) {
                    b"tt" => language = attr(&e, "lang", &reader),
                    b"agent" => {
                        if attr(&e, "type", &reader).is_some_and(|t| t.eq_ignore_ascii_case("group")) {
                            groups.extend(attr(&e, "id", &reader));
                        }
                    }
                    b"body" => body_voice = attr(&e, "agent", &reader),
                    b"div" if !empty => divs.push(attr(&e, "agent", &reader)),
                    b"p" if !empty => {
                        spans.clear();
                        let Some(from) = attr(&e, "begin", &reader).and_then(|v| clock(&v)) else { continue };
                        let named = attr(&e, "agent", &reader).or_else(|| divs.last().cloned().flatten()).or_else(|| body_voice.clone()).unwrap_or_default();
                        let names: Vec<&str> = named.split_whitespace().collect();
                        paragraph = Some(Paragraph {
                            from,
                            until: attr(&e, "end", &reader).and_then(|v| clock(&v)),
                            group: names.len() > 1 || names.first().is_some_and(|n| groups.iter().any(|g| g == n)),
                            voice: names.join(" "),
                            chorus: is_background(attr(&e, "role", &reader).as_deref()),
                            lead: Voice::default(),
                            back: Voice::default(),
                        });
                    }
                    b"span" if !empty && paragraph.is_some() => {
                        let role = attr(&e, "role", &reader);
                        let outer_background = spans.last().is_some_and(|s| s.background);
                        let background = paragraph.as_ref().is_some_and(|p| p.chorus) || is_background(role.as_deref()) || outer_background;
                        let skip = spans.last().is_some_and(|s| s.skip) || role.is_some() && !background;
                        if let Some(outer) = spans.last_mut() {
                            outer.parent = true;
                        }
                        spans.push(Span {
                            skip,
                            background,
                            from: attr(&e, "begin", &reader).and_then(|v| clock(&v)),
                            until: attr(&e, "end", &reader).and_then(|v| clock(&v)),
                            text: String::new(),
                            parent: false,
                        });
                    }
                    _ => (),
                }
            }
            Event::Text(e) => {
                if let Some(p) = paragraph.as_mut() {
                    text_of(&e.decode().ok()?, &mut spans, p)
                }
            }
            Event::CData(e) => {
                if let Some(p) = paragraph.as_mut() {
                    text_of(&String::from_utf8_lossy(e.as_ref()), &mut spans, p)
                }
            }
            // `&amp;` and the like come by themselves.
            Event::GeneralRef(e) => {
                if let Some(p) = paragraph.as_mut() {
                    let letter = e.resolve_char_ref().ok()?.or_else(|| {
                        let name = e.decode().ok()?;
                        quick_xml::escape::resolve_predefined_entity(&name)?.chars().next()
                    });
                    if let Some(c) = letter {
                        text_of(c.encode_utf8(&mut [0; 4]), &mut spans, p)
                    }
                }
            }
            Event::End(e) => {
                let name = e.name();
                match super::xml_name(name.as_ref()) {
                    b"div" => {
                        divs.pop();
                    }
                    b"span" => {
                        let (Some(done), Some(p)) = (spans.pop(), paragraph.as_mut()) else { continue };
                        let Some(from) = done.from else { continue };
                        if done.skip || done.parent || done.text.trim().is_empty() {
                            continue;
                        }
                        let voice = if done.background { &mut p.back } else { &mut p.lead };
                        if std::mem::take(&mut voice.space) {
                            if let Some(last) = voice.words.last_mut().filter(|w| !w.text.ends_with(char::is_whitespace)) {
                                last.text.push(' ');
                            }
                        }
                        // Its own spaces stay: they tell syllables of one word from words.
                        let mut text = String::with_capacity(done.text.len());
                        for c in done.text.chars() {
                            if !c.is_whitespace() {
                                text.push(c)
                            } else if !text.ends_with(' ') {
                                text.push(' ')
                            }
                        }
                        voice.words.push(Word { from, until: done.until, text });
                    }
                    b"p" => {
                        if let Some(p) = paragraph.take() {
                            if lines.len() < MOST_LINES {
                                finish_paragraph(p, &mut lines)
                            }
                        }
                    }
                    _ => (),
                }
            }
            Event::Eof => break,
            _ => (),
        }
    }
    // Some of lrc.red's lines are cut off right after their last word began.
    for l in &mut lines {
        let Some(last) = l.syllables.last_mut() else { continue };
        if last.end_ms.is_none_or(|end| end.saturating_sub(last.start_ms) >= MIN_WORD_MS) {
            continue;
        }
        let from = last.start_ms;
        last.end_ms = None;
        if l.end_ms.is_some_and(|end| end.saturating_sub(from) < MIN_WORD_MS) {
            l.end_ms = None;
        }
    }
    lines.sort_by_key(|l| l.start_ms);
    if lines.is_empty() {
        return None;
    }
    let timed = lines.len() > 1 || lines.iter().any(|l| !l.syllables.is_empty());
    Some(Lyrics {
        sync_type: if timed { "LINE_SYNCED" } else { "UNSYNCED" }.into(),
        is_rtl: right_to_left(&lines),
        lines,
        provider: Some("lrc.red".into()),
        provider_display_name: Some("lrc.red".into()),
        language,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DUET: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata" xml:lang="en">
<head><metadata><ttm:agent type="person" xml:id="v1"/><ttm:agent type="person" xml:id="v2"/><ttm:agent type="group" xml:id="v1000"/></metadata></head>
<body><div begin="1.000" end="30.000">
<p begin="1.000" end="4.000" ttm:agent="v1"><span begin="1.000" end="1.400">Ma</span><span begin="1.400" end="1.900">king</span> <span begin="2.000" end="2.500">it</span> <span ttm:role="x-bg"><span begin="3.000" end="3.400">(it</span> <span begin="3.500" end="3.900">works)</span></span><span ttm:role="x-translation" xml:lang="de">Es geht</span></p>
<p begin="0:05.000" end="0:08.000" ttm:agent="v2"><span begin="5.000" end="5.500">Rock</span> <span begin="6.000" end="6.500">&amp;</span> <span begin="7.000" end="7.500">roll</span></p>
<p begin="00:00:09.000" end="00:00:12.000" ttm:agent="v1000"><span begin="9.000" end="9.500">All</span> <span begin="10.000" end="10.500">of</span> <span begin="11.000" end="11.500">us</span></p>
<p begin="12.500s" end="14.000s" ttm:role="x-bg"><span begin="12.500" end="13.000">ooh</span></p>
</div></body></tt>"#;

    fn parts(l: &LyricLine) -> Vec<(&str, u64)> {
        let end = |i: usize| l.syllables.get(i + 1).map_or(l.words.len(), |n| n.start);
        l.syllables.iter().enumerate().map(|(i, s)| (&l.words[s.start..end(i)], s.start_ms)).collect()
    }

    #[test]
    fn voices_backing_vocals_and_syllables_are_read() {
        let l = parse_ttml(DUET).unwrap();
        assert_eq!((l.sync_type.as_str(), l.language.as_deref(), l.lines.len()), ("LINE_SYNCED", Some("en"), 3));
        assert_eq!(l.lines.iter().map(|l| (l.voice.as_str(), l.group)).collect::<Vec<_>>(), [("v1", false), ("v2", false), ("v1000", true)]);
        let first = &l.lines[0];
        assert_eq!(first.words, "Making it");
        assert_eq!(parts(first), [("Ma", 1000), ("king ", 1400), ("it", 2000)]);
        let back = first.background.as_ref().unwrap();
        assert_eq!((back.words.as_str(), back.start_ms, back.end_ms), ("it works", 3000, Some(3900)));
        assert_eq!(parts(back), [("it ", 3000), ("works", 3500)]);
        assert_eq!(l.lines[1].words, "Rock & roll");
        // A paragraph that is all backing vocals goes under the line before.
        assert_eq!(l.lines[2].background.as_ref().unwrap().words, "ooh");
    }

    #[test]
    fn a_cut_off_end_is_not_believed() {
        let l = parse_ttml(r#"<tt><body><p begin="1.0" end="1.51"><span begin="1.0" end="1.4">one</span> <span begin="1.5" end="1.51">two</span></p></body></tt>"#).unwrap();
        assert_eq!((l.lines[0].end_ms, l.lines[0].syllables[1].end_ms), (None, None));
        assert!(parse_ttml("<tt><body></body></tt>").is_none());
        assert!(parse_ttml("<tt><body><p begin=\"x\">a</p></body></tt>").is_none());
    }

    #[test]
    fn times_of_every_form_are_read() {
        for (text, ms) in [("12.345", 12_345), ("1:02.5", 62_500), ("00:01:02.500", 62_500), ("12.5s", 12_500), ("7", 7000)] {
            assert_eq!(clock(text), Some(ms), "{text}");
        }
        for bad in ["", "x", "1:2:3:4", "-1", "1.", "99999999999"] {
            assert_eq!(clock(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_same_song_is_picked() {
        let found = json!({"results": [
            {"isrc": "AAA", "name": "Song", "artists": [{"name": "Other"}], "duration": 200},
            {"isrc": "BBB", "title": "Song", "artist": "The Band", "duration_ms": 201000},
        ]});
        assert_eq!(pick_song(&found, "Song", "The Band", 200.).as_deref(), Some("BBB"));
        assert_eq!(pick_song(&found, "Song", "The Band", 260.), None);
        assert_eq!(pick_song(&found, "Song", "Nobody", 200.), None);
        assert_eq!(search_terms("Song (feat. X) [Official Video]", " A "), ("Song (feat. X)".into(), "A".into()));
        assert_eq!(search_terms("Song feat. X", "A").0, "Song");
        assert_eq!(without_brackets_part("Nothin' on You (feat. Bruno Mars)"), "Nothin' on You");
    }
}
