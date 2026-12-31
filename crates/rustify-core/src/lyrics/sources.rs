//! Which sources are asked for lyrics, and whose answer is shown.
//!
//! All sources that are on are asked at once. Without priority for Apple-style lyrics the first of
//! them in the listener's order that has timed lines is shown, else the first with any words. With it,
//! Apple-style lyrics timed word by word win, else the first in the order that times words, and only
//! then the order alone decides. So that this costs no waiting, the first lyrics are shown as soon as
//! they are there and replaced if better ones arrive.
use super::{apple, load_lrclib, load_spotify, netease, precision, Lyrics};
use crate::catalog::{load_track, Track};
use crate::client::ApiClient;
use crate::error::SpotifyError;
use crate::lyrics_timing::mend;
use crate::Pathfinder;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::task::JoinSet;
use tokio::time::Instant;

/// How long one source may take.
const SOURCE_TIMEOUT: Duration = Duration::from_secs(12);
/// How long a source further up the order may hold back the lyrics that are there.
const GRACE: Duration = Duration::from_secs(4);
/// What [`precision`] says of lyrics timed by line and by word.
const BY_LINE: u8 = 2;
const BY_WORD: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricSource {
    /// lrc.red: Apple Music-style lyrics, with duets and backing vocals.
    Apple,
    /// Spotify's own lyrics, which Musixmatch provides.
    Spotify,
    Lrclib,
    Netease,
}

impl LyricSource {
    /// The usual order.
    pub const ALL: [Self; 4] = [Self::Lrclib, Self::Apple, Self::Spotify, Self::Netease];

    /// How settings files call it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Apple => "apple",
            Self::Spotify => "spotify",
            Self::Lrclib => "lrclib",
            Self::Netease => "netease",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Apple => "lrc.red · Apple Music",
            Self::Spotify => "Spotify · Musixmatch",
            Self::Lrclib => "LRCLIB",
            Self::Netease => "NetEase",
        }
    }
}

/// The listener's arrangement of the sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LyricSources {
    /// Every source once, first the one that is preferred.
    pub order: Vec<LyricSource>,
    pub off: Vec<LyricSource>,
    /// Apple-style lyrics timed word by word win, and without them any that are, over the order.
    pub apple_first: bool,
}

impl Default for LyricSources {
    fn default() -> Self {
        Self { order: LyricSource::ALL.to_vec(), off: Vec::new(), apple_first: true }
    }
}

impl LyricSources {
    /// From the names in a settings file. Unknown names are left out, and sources the file does not
    /// know yet come last, in the usual order.
    pub fn from_ids(order: &[String], off: &[String], apple_first: bool) -> Self {
        let find = |id: &String| LyricSource::ALL.into_iter().find(|s| s.id() == id);
        let mut sorted: Vec<LyricSource> = Vec::with_capacity(LyricSource::ALL.len());
        for source in order.iter().filter_map(find).chain(LyricSource::ALL) {
            if !sorted.contains(&source) {
                sorted.push(source)
            }
        }
        Self { order: sorted, off: off.iter().filter_map(find).collect(), apple_first }
    }

    /// The sources to ask, in order.
    pub fn plan(&self) -> Vec<LyricSource> {
        self.order.iter().copied().filter(|s| !self.off.contains(s)).collect()
    }

    /// Moves a source one place towards the front (`up`) or the back.
    pub fn move_one(&mut self, source: LyricSource, up: bool) {
        let Some(at) = self.order.iter().position(|s| *s == source) else { return };
        let to = if up { at.checked_sub(1) } else { Some(at + 1).filter(|i| *i < self.order.len()) };
        if let Some(to) = to {
            self.order.swap(at, to)
        }
    }
}

/// What a source found.
#[derive(Debug, Default)]
struct Found {
    lyrics: Lyrics,
    /// Other records of the same recording, which help to mend bad timings.
    others: Vec<Lyrics>,
}
type Answer = Result<Option<Found>, SpotifyError>;

fn level(answer: &Option<Answer>) -> Option<u8> {
    match answer {
        Some(Ok(Some(found))) => Some(precision(&found.lyrics)),
        _ => None,
    }
}

/// Where Apple-style lyrics are in the plan, when they are to take over.
fn taking_over(plan: &[LyricSource], apple_first: bool) -> Option<usize> {
    plan.iter().position(|s| *s == LyricSource::Apple).filter(|_| apple_first)
}

/// Whose lyrics are shown, of the answers that are there.
fn choose(plan: &[LyricSource], answers: &[Option<Answer>], apple_first: bool) -> Option<usize> {
    if let Some(apple) = taking_over(plan, apple_first).filter(|&i| level(&answers[i]) == Some(BY_WORD)) {
        return Some(apple);
    }
    let first = |least: u8| answers.iter().position(|a| level(a).is_some_and(|l| l >= least));
    // Words before lines where Apple-style lyrics are wanted, then timed lines, any words, and a
    // source that says the song has none.
    apple_first.then(|| first(BY_WORD)).flatten().or_else(|| first(BY_LINE)).or_else(|| first(1)).or_else(|| first(0))
}

/// Whether no answer still to come can change the choice.
fn settled(plan: &[LyricSource], answers: &[Option<Answer>], apple_first: bool) -> bool {
    if answers.iter().all(Option::is_some) {
        return true;
    }
    if let Some(apple) = taking_over(plan, apple_first) {
        match &answers[apple] {
            None => return false,
            answer if level(answer) == Some(BY_WORD) => return true,
            _ => (),
        }
    }
    // With the priority a source further down can still time the words that one above did not.
    let enough = if apple_first { BY_WORD } else { BY_LINE };
    choose(plan, answers, apple_first).is_some_and(|best| level(&answers[best]) >= Some(enough) && answers[..best].iter().all(Option::is_some))
}

/// What can be shown while better lyrics may still come: the choice so far, once no source is awaited
/// that stands above the first with timed lines. Apple's are not waited for.
fn showable(plan: &[LyricSource], answers: &[Option<Answer>], apple_first: bool) -> Option<usize> {
    if !apple_first {
        return None;
    }
    let apple = plan.iter().position(|s| *s == LyricSource::Apple);
    let timed = answers.iter().position(|a| level(a) >= Some(BY_LINE))?;
    answers[..timed].iter().enumerate().all(|(i, a)| Some(i) == apple || a.is_some()).then(|| choose(plan, answers, apple_first)).flatten()
}

/// The lyrics of source `at`, mended with the other records where they are Spotify's or LRCLIB's.
fn lyrics_of(plan: &[LyricSource], answers: &[Option<Answer>], at: usize) -> Option<Lyrics> {
    let Some(Ok(Some(found))) = &answers[at] else { return None };
    let mut lyrics = found.lyrics.clone();
    let mendable = |s: LyricSource| matches!(s, LyricSource::Spotify | LyricSource::Lrclib);
    if mendable(plan[at]) {
        let mut others = found.others.clone();
        for (i, (source, answer)) in plan.iter().zip(answers).enumerate() {
            if let (true, Some(Ok(Some(other)))) = (i != at && mendable(*source), answer) {
                // LRCLIB brings the records of this very recording; only those are trusted.
                if *source == LyricSource::Lrclib {
                    others.extend(other.others.clone())
                } else {
                    others.push(other.lyrics.clone())
                }
            }
        }
        mend(&mut lyrics, &others);
    }
    Some(lyrics)
}

/// The end of it: the chosen lyrics, or why there are none.
fn finish(plan: &[LyricSource], answers: Vec<Option<Answer>>, apple_first: bool) -> Result<Lyrics, SpotifyError> {
    let missing = || SpotifyError::Status { status: 404, body: "no lyrics for this track".into() };
    if let Some(at) = choose(plan, &answers, apple_first) {
        return lyrics_of(plan, &answers, at).ok_or_else(missing);
    }
    // What went wrong, or else that nobody has the song.
    let mut said = None;
    for error in answers.into_iter().flatten().filter_map(Result::err) {
        if !matches!(error, SpotifyError::Status { status: 404, .. }) {
            return Err(error);
        }
        said = Some(error);
    }
    Err(said.unwrap_or_else(missing))
}

async fn ask(source: LyricSource, api: &ApiClient, uri: &str, track: &OnceCell<Option<Track>>) -> Answer {
    let found = |lyrics| Found { lyrics, others: Vec::new() };
    match source {
        LyricSource::Spotify => load_spotify(api, uri).await.map(|l| Some(found(l))),
        LyricSource::Lrclib => Ok(load_lrclib(api, uri).await.map(|(lyrics, others)| Found { lyrics, others })),
        LyricSource::Apple | LyricSource::Netease => {
            let track = track.get_or_init(|| async { load_track(&Pathfinder::new(api.clone()), uri).await.ok() }).await;
            let Some(track) = track else { return Ok(None) };
            let lyrics = if source == LyricSource::Apple { apple::load(api, track).await } else { netease::load(api, track).await };
            lyrics.map(|l| l.map(found))
        }
    }
}

/// Asks the sources. `early` gets the lyrics to show while better ones may still come, at most once.
pub(super) async fn load(api: &ApiClient, uri: &str, sources: &LyricSources, early: impl FnOnce(Lyrics) + Send) -> Result<Lyrics, SpotifyError> {
    let (plan, apple_first) = (sources.plan(), sources.apple_first);
    let track = Arc::new(OnceCell::new());
    let mut asked = JoinSet::new();
    for (i, source) in plan.iter().copied().enumerate() {
        let (api, uri, track) = (api.clone(), uri.to_owned(), track.clone());
        asked.spawn(async move {
            let answer = tokio::time::timeout(SOURCE_TIMEOUT, ask(source, &api, &uri, &track))
                .await
                .unwrap_or_else(|_| Err(SpotifyError::Status { status: 408, body: format!("{} took too long", source.name()) }));
            (i, answer)
        });
    }
    gather(&plan, apple_first, GRACE, asked, early).await
}

/// Takes the answers as they come in, each with its place in the plan, until the choice is made.
async fn gather(plan: &[LyricSource], apple_first: bool, grace: Duration, mut asked: JoinSet<(usize, Answer)>, early: impl FnOnce(Lyrics)) -> Result<Lyrics, SpotifyError> {
    let mut answers: Vec<Option<Answer>> = plan.iter().map(|_| None).collect();
    let mut early = Some(early);
    let mut deadline: Option<Instant> = None;
    // Waited long enough for those further up the order.
    let mut late = false;
    while !settled(plan, &answers, apple_first) {
        let next = match deadline.filter(|_| !late) {
            Some(at) => match tokio::time::timeout_at(at, asked.join_next()).await {
                Ok(next) => next,
                Err(_) => {
                    late = true;
                    // Without the priority that is the end of it. With it, what is there is shown,
                    // and better lyrics are still waited for.
                    if !apple_first {
                        break;
                    }
                    let shown = choose(plan, &answers, apple_first).and_then(|i| lyrics_of(plan, &answers, i)).filter(|l| !l.lines.is_empty());
                    if let Some(lyrics) = shown {
                        if let Some(early) = early.take() {
                            early(lyrics)
                        }
                    }
                    continue;
                }
            },
            None => asked.join_next().await,
        };
        let Some(done) = next else { break };
        let Ok((i, answer)) = done else { continue };
        if deadline.is_none() && matches!(&answer, Ok(Some(f)) if !f.lyrics.lines.is_empty()) {
            deadline = Some(Instant::now() + grace)
        }
        answers[i] = Some(answer);
        if early.is_some() && !settled(plan, &answers, apple_first) {
            if let Some(lyrics) = showable(plan, &answers, apple_first).and_then(|i| lyrics_of(plan, &answers, i)) {
                if let Some(early) = early.take() {
                    early(lyrics)
                }
            }
        }
    }
    // Dropping the set stops what has not answered.
    finish(plan, answers, apple_first)
}

#[cfg(test)]
mod tests {
    use super::super::{LyricLine, Syllable};
    use super::*;
    use LyricSource::{Apple, Lrclib, Netease, Spotify};

    fn lyrics(name: &str, level: u8) -> Answer {
        let cue = |start| Syllable { start, start_ms: 0, end_ms: None };
        let syllables = if level == 3 { vec![cue(0), cue(3)] } else { Vec::new() };
        let lines = if level == 0 { Vec::new() } else { vec![LyricLine { words: "la la".into(), syllables, ..Default::default() }] };
        let sync_type = if level == 1 { "UNSYNCED" } else { "LINE_SYNCED" }.into();
        Ok(Some(Found { lyrics: Lyrics { sync_type, lines, provider: Some(name.into()), ..Default::default() }, others: Vec::new() }))
    }
    fn shown(plan: &[LyricSource], answers: Vec<Option<Answer>>) -> String {
        finish(plan, answers, true).unwrap().provider.unwrap()
    }
    fn in_order(plan: &[LyricSource], answers: Vec<Option<Answer>>) -> String {
        finish(plan, answers, false).unwrap().provider.unwrap()
    }

    #[test]
    fn the_order_decides_unless_words_are_timed() {
        let plan = [Lrclib, Apple, Spotify, Netease];
        assert_eq!(shown(&plan, vec![Some(lyrics("l", 3)), Some(lyrics("a", 3)), None, None]), "a");
        // Without Apple's words, anyone's words come before lines, in the order.
        assert_eq!(shown(&plan, vec![Some(lyrics("l", 2)), Some(lyrics("a", 2)), None, Some(lyrics("n", 3))]), "n");
        assert_eq!(shown(&plan, vec![Some(lyrics("l", 2)), Some(Ok(None)), Some(lyrics("s", 3)), Some(lyrics("n", 3))]), "s");
        assert_eq!(shown(&plan, vec![Some(lyrics("l", 2)), Some(lyrics("a", 2)), Some(lyrics("s", 2)), None]), "l");
        assert_eq!(in_order(&plan, vec![Some(lyrics("l", 2)), Some(lyrics("a", 2)), None, Some(lyrics("n", 3))]), "l");
        assert_eq!(shown(&plan, vec![Some(lyrics("l", 1)), Some(Ok(None)), Some(lyrics("s", 2)), None]), "s");
        assert_eq!(shown(&plan, vec![Some(lyrics("l", 0)), Some(Ok(None)), Some(lyrics("s", 1)), None]), "s");
        assert_eq!(in_order(&plan, vec![Some(lyrics("l", 2)), Some(lyrics("a", 3)), None, None]), "l");
        assert_eq!(in_order(&plan, vec![Some(Ok(None)), Some(lyrics("a", 3)), None, None]), "a");
    }

    #[test]
    fn lrclib_shows_at_once_and_apple_replaces_it() {
        let plan = [Lrclib, Apple, Spotify];
        let early = [Some(lyrics("l", 2)), None, None];
        assert_eq!(showable(&plan, &early, true), Some(0));
        assert!(!settled(&plan, &early, true), "Apple's may still come");
        let done = [Some(lyrics("l", 2)), Some(lyrics("a", 3)), None];
        assert!(settled(&plan, &done, true));
        assert_eq!(choose(&plan, &done, true), Some(1));
        // Without the priority LRCLIB's are the answer, and nothing is shown ahead of it.
        assert!(settled(&plan, &early, false));
        assert_eq!(showable(&plan, &early, false), None);
        // Apple's on top of the list do not hold LRCLIB's back.
        assert_eq!(showable(&[Apple, Lrclib], &[None, Some(lyrics("l", 2))], true), Some(1));
        // Spotify's do not go ahead of LRCLIB's.
        assert_eq!(showable(&plan, &[None, None, Some(lyrics("s", 2))], true), None);
    }

    #[test]
    fn it_only_waits_for_those_who_could_change_the_choice() {
        let plan = [Lrclib, Apple, Spotify, Netease];
        assert!(!settled(&plan, &[Some(lyrics("l", 3)), None, None, None], true));
        assert!(settled(&plan, &[None, Some(lyrics("a", 3)), None, None], true));
        assert!(!settled(&plan, &[Some(lyrics("l", 2)), Some(Ok(None)), None, None], true), "a source below may time the words");
        assert!(settled(&plan, &[Some(lyrics("l", 3)), Some(Ok(None)), None, None], true));
        assert!(settled(&plan, &[Some(lyrics("l", 2)), Some(Ok(None)), None, None], false));
        assert!(!settled(&plan, &[None, Some(Ok(None)), Some(lyrics("s", 2)), None], true));
        assert!(!settled(&plan, &[Some(lyrics("l", 1)), Some(Ok(None)), None, None], true));
        assert!(settled(&[], &[], true));
    }

    /// Runs the loop with sources that answer after so many milliseconds. Returns what was shown
    /// early and what came out in the end.
    async fn run(plan: &[LyricSource], apple_first: bool, answers: Vec<(u64, Answer)>) -> (Option<String>, String) {
        let mut asked = JoinSet::new();
        for (i, (ms, answer)) in answers.into_iter().enumerate() {
            asked.spawn(async move {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                (i, answer)
            });
        }
        let mut early = None;
        let last = gather(plan, apple_first, Duration::from_millis(150), asked, |l| early = l.provider).await;
        (early, last.unwrap().provider.unwrap())
    }

    #[tokio::test]
    async fn what_is_shown_first_is_replaced_by_apples() {
        let plan = [Lrclib, Apple, Spotify];
        let said = |early: &str, last: &str| (Some(early.to_owned()).filter(|e| !e.is_empty()), last.to_owned());
        // LRCLIB first, Apple's later: shown, then replaced.
        let out = run(&plan, true, vec![(10, lyrics("l", 2)), (60, lyrics("a", 3)), (5000, lyrics("s", 2))]).await;
        assert_eq!(out, said("l", "a"));
        // Apple has nothing: what was shown stays.
        let out = run(&plan, true, vec![(10, lyrics("l", 2)), (60, Ok(None)), (5000, Ok(None))]).await;
        assert_eq!(out, said("l", "l"));
        // Apple's come first: nothing else is shown.
        let out = run(&plan, true, vec![(60, lyrics("l", 2)), (10, lyrics("a", 3)), (5000, Ok(None))]).await;
        assert_eq!(out, said("", "a"));
        // LRCLIB is slow: Spotify's are shown once the wait is over, and Apple's still replace them.
        let out = run(&plan, true, vec![(5000, lyrics("l", 2)), (400, lyrics("a", 3)), (10, lyrics("s", 2))]).await;
        assert_eq!(out, said("s", "a"));
        // Apple has nothing: words from further down replace the lines shown first.
        let out = run(&plan, true, vec![(10, lyrics("l", 2)), (60, Ok(None)), (400, lyrics("s", 3))]).await;
        assert_eq!(out, said("l", "s"));
        // Without the priority nothing is waited for below the one shown.
        let out = run(&plan, false, vec![(10, lyrics("l", 2)), (5000, lyrics("a", 3)), (5000, Ok(None))]).await;
        assert_eq!(out, said("", "l"));
        // And nobody waits for long for those above it.
        let out = run(&plan, false, vec![(5000, lyrics("l", 2)), (10, lyrics("a", 3)), (5000, Ok(None))]).await;
        assert_eq!(out, said("", "a"));
    }

    /// Line-synced lyrics as they can come: the only tag inside a line is that of its end. Chinese has no
    /// spaces, and the whole line is then one "word".
    const BY_THE_LINE: &str = "[00:01.00]<00:01.00>听见了吗<00:03.00>\n[00:03.00]<00:03.00>有没有听见<00:05.00>";

    #[tokio::test]
    async fn words_timed_later_replace_lines_with_a_single_time_each() {
        let found = |l: Lyrics, name: &str| -> Answer { Ok(Some(Found { lyrics: Lyrics { provider: Some(name.into()), ..l }, others: Vec::new() })) };
        let lines = super::super::parse_lrc(true, BY_THE_LINE.as_bytes()).unwrap();
        assert_eq!(precision(&lines), BY_LINE);
        let words = "[00:01.00]<00:01.00>听<00:01.50>见<00:02.00>了<00:02.50>吗<00:03.00>\n[00:03.00]<00:03.00>有<00:03.50>没<00:04.00>有<00:05.00>";
        let words = super::super::parse_lrc(true, words.as_bytes()).unwrap();
        assert_eq!(precision(&words), BY_WORD);
        let plan = [Lrclib, Apple, Netease];
        let out = run(&plan, true, vec![(10, found(lines, "l")), (60, Ok(None)), (400, found(words, "n"))]).await;
        assert_eq!(out, (Some("l".into()), "n".into()));
    }

    #[test]
    fn errors_are_told_apart_from_songs_without_lyrics() {
        let missing = || Some(Err(SpotifyError::Status { status: 404, body: String::new() }));
        let broken = || Some(Err(SpotifyError::Status { status: 500, body: String::new() }));
        let status = |answers| match finish(&[Apple, Spotify], answers, true) {
            Err(SpotifyError::Status { status, .. }) => status,
            other => panic!("{other:?}"),
        };
        assert_eq!(status(vec![Some(Ok(None)), missing()]), 404);
        assert_eq!(status(vec![broken(), missing()]), 500);
        assert_eq!(status(vec![None, None]), 404);
    }

    #[test]
    fn the_arrangement_survives_old_and_new_settings_files() {
        let names = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(LyricSources::from_ids(&[], &[], true), LyricSources::default());
        let mut s = LyricSources::from_ids(&names(&["netease", "gone", "netease", "apple"]), &names(&["spotify", "gone"]), false);
        assert_eq!(s.order, [Netease, Apple, Lrclib, Spotify]);
        assert_eq!((s.plan(), s.apple_first), (vec![Netease, Apple, Lrclib], false));
        s.move_one(Netease, true);
        s.move_one(Spotify, false);
        assert_eq!(s.order, [Netease, Apple, Lrclib, Spotify], "not past the ends");
        s.move_one(Lrclib, true);
        assert_eq!(s.order, [Netease, Lrclib, Apple, Spotify]);
    }
}
