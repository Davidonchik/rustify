use super::verse::{LineDraft, Verse};
use super::xml_name;
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Voice {
    Lead,
    Backing,
    Aside,
}

struct Span {
    voice: Voice,
    sung: Option<(u64, u64)>,
}

struct Paragraph {
    start_ms: u64,
    end_ms: Option<u64>,
    lead: LineDraft,
    backing: LineDraft,
    spans: Vec<Span>,
    unsaved_text: String,
}

impl Paragraph {
    fn begin(element: &BytesStart, reader: &Reader<&[u8]>) -> Option<Self> {
        Some(Self {
            start_ms: clock_ms(&attribute(element, b"begin", reader)?)?,
            end_ms: attribute(element, b"end", reader).and_then(|end| clock_ms(&end)),
            lead: LineDraft::default(),
            backing: LineDraft::default(),
            spans: Vec::new(),
            unsaved_text: String::new(),
        })
    }

    fn open_span(&mut self, element: &BytesStart, reader: &Reader<&[u8]>) {
        self.save_text();
        let voice = match attribute(element, b"role", reader).as_deref() {
            None => self.spans.last().map_or(Voice::Lead, |span| span.voice),
            Some("x-bg") => Voice::Backing,
            Some(_) => Voice::Aside,
        };
        let begin = attribute(element, b"begin", reader).and_then(|begin| clock_ms(&begin));
        let end = attribute(element, b"end", reader).and_then(|end| clock_ms(&end));
        let sung = begin.map(|begin| (begin, end.unwrap_or(begin)));
        self.spans.push(Span { voice, sung });
    }

    fn close_span(&mut self) {
        self.save_text();
        self.spans.pop();
    }

    fn save_text(&mut self) {
        let text = std::mem::take(&mut self.unsaved_text);
        let voice = self.spans.last().map_or(Voice::Lead, |span| span.voice);
        let sung = self.spans.iter().rev().find_map(|span| span.sung);
        match voice {
            Voice::Lead => self.lead.push(&text, sung),
            Voice::Backing => self.backing.push(&text, sung),
            Voice::Aside => (),
        }
    }

    fn finish(mut self) -> Option<Verse> {
        self.save_text();
        Verse::new(self.lead, self.backing, self.start_ms, self.end_ms)
    }
}

pub(super) fn verses(source: &str) -> Option<Vec<Verse>> {
    let mut reader = Reader::from_str(source);
    let mut verses = Vec::new();
    let mut paragraph: Option<Paragraph> = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(element) => match (xml_name(element.name().as_ref()), &mut paragraph) {
                (b"p", _) => paragraph = Paragraph::begin(&element, &reader),
                (b"span", Some(paragraph)) => paragraph.open_span(&element, &reader),
                _ => (),
            },
            Event::End(element) => match (xml_name(element.name().as_ref()), &mut paragraph) {
                (b"p", _) => verses.extend(paragraph.take().and_then(Paragraph::finish)),
                (b"span", Some(paragraph)) => paragraph.close_span(),
                _ => (),
            },
            Event::Empty(element) if xml_name(element.name().as_ref()) == b"br" => {
                if let Some(paragraph) = &mut paragraph {
                    paragraph.unsaved_text.push(' ');
                }
            }
            Event::Text(text) => {
                if let Some(paragraph) = &mut paragraph {
                    paragraph.unsaved_text.push_str(&text.decode().ok()?);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(paragraph) = &mut paragraph {
                    paragraph.unsaved_text.push_str(&referenced_text(&reference));
                }
            }
            Event::Eof => return Some(verses),
            _ => (),
        }
    }
}

fn attribute(element: &BytesStart, name: &[u8], reader: &Reader<&[u8]>) -> Option<String> {
    let attribute = element.attributes().flatten().find(|attribute| xml_name(attribute.key.as_ref()) == name)?;
    let value = attribute.decoded_and_normalized_value(XmlVersion::Implicit1_0, reader.decoder()).ok()?;
    Some(value.into_owned())
}

fn referenced_text(reference: &BytesRef) -> String {
    if let Ok(Some(letter)) = reference.resolve_char_ref() {
        return letter.to_string();
    }
    match reference.decode().as_deref() {
        Ok("nbsp") => " ".to_owned(),
        Ok(name) => resolve_xml_entity(name).unwrap_or_default().to_owned(),
        Err(_) => String::new(),
    }
}

pub(super) fn clock_ms(clock: &str) -> Option<u64> {
    let mut seconds = 0.0;
    for unit in clock.trim().trim_end_matches('s').split(':') {
        let digits_only = unit.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
        seconds = seconds * 60.0 + unit.parse::<f64>().ok().filter(|_| digits_only)?;
    }
    Some((seconds * 1000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::LyricLine;

    fn cues(line: &LyricLine) -> Vec<(&str, u64, Option<u64>)> {
        line.syllables.iter().map(|cue| (&line.words[cue.start..], cue.start_ms, cue.end_ms)).collect()
    }

    #[test]
    fn clocks_come_with_and_without_minutes_and_hours() {
        for (clock, ms) in [("27.395", 27_395), ("1:00.964", 60_964), ("00:01.000", 1_000), ("1:02:03.4", 3_723_400), ("5s", 5_000)] {
            assert_eq!(clock_ms(clock), Some(ms));
        }
        for unreadable in ["", "soon", "1:-2", "inf", "1:nan"] {
            assert_eq!(clock_ms(unreadable), None);
        }
    }

    #[test]
    fn words_syllables_and_apostrophes_are_read() {
        let found = verses(
            r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div><p begin="12.100" end="14.500">
                <span begin="12.100" end="12.400">We&apos;ll</span> <span begin="13.200" end="13.700">en</span><span begin="13.700" end="14.500">ter</span>
            </p></div></body></tt>"#,
        )
        .unwrap();
        assert_eq!(found[0].lead.words, "We'll enter");
        assert_eq!(cues(&found[0].lead), [
            ("We'll enter", 12_100, Some(12_400)),
            ("enter", 13_200, Some(13_700)),
            ("ter", 13_700, Some(14_500)),
        ]);
    }

    #[test]
    fn backing_vocals_are_apart_and_translations_are_left_out() {
        let found = verses(
            r#"<tt xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><body><p begin="10" end="14"><span begin="10" end="11">Row</span> <span begin="11" end="12">on</span>
            <span ttm:role="x-bg"><span begin="11.5" end="12.5">(Row</span> <span begin="12.5" end="14">on)</span><span ttm:role="x-translation">греби</span></span>
            <span ttm:role="x-translation" xml:lang="ru">Греби дальше</span></p></body></tt>"#,
        )
        .unwrap();
        let backing = found[0].backing.as_ref().unwrap();
        assert_eq!((found[0].lead.words.as_str(), found[0].lead.end_ms), ("Row on", Some(12_000)));
        assert_eq!((backing.words.as_str(), backing.end_ms), ("(Row on)", Some(14_000)));
    }

    #[test]
    fn lines_without_word_times_are_kept_and_untimed_ones_are_not() {
        let found = verses(r#"<tt><body><p begin="1.5" end="3">First &amp; last</p><p>No time</p></body></tt>"#).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].lead.words.as_str(), found[0].lead.start_ms), ("First & last", 1_500));
        assert!(found[0].lead.syllables.is_empty());
    }
}
