use super::quality::{rank, Quality, Source};
use super::song::Song;
use super::word_times::fit_to_release;
use super::{amll, load_lrclib, load_spotify, lrc_red, lyrics_plus, Lyrics};
use crate::client::ApiClient;
use crate::error::SpotifyError;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;
use tokio::time::{timeout_at, Instant};

const PATIENCE: Duration = Duration::from_millis(1_200);

#[derive(Clone, Copy, Debug)]
enum Site {
    LyricsPlus,
    Lrclib,
    LrcRed,
    Amll,
}

const STAGES: [&[Site]; 2] = [&[Site::LyricsPlus, Site::Lrclib], &[Site::LrcRed, Site::Amll]];

type Answers = Vec<(Source, Lyrics)>;

async fn ask(site: Site, api: ApiClient, song: Arc<Song>) -> Answers {
    let answer = match site {
        Site::LyricsPlus => return lyrics_plus::find(&api, &song).await,
        Site::Lrclib => load_lrclib(&api, &song).await.map(|lyrics| (Source::Lrclib, lyrics)),
        Site::LrcRed => lrc_red::find(&api, &song).await,
        Site::Amll => amll::find(&api, &song).await,
    };
    answer.into_iter().collect()
}

struct Findings<F> {
    best: Option<((Quality, Source), Lyrics)>,
    best_is_shown: bool,
    release_lines: Option<(Source, Lyrics)>,
    patient_until: Instant,
    show: F,
}

impl<F: FnMut(Lyrics)> Findings<F> {
    fn new(show: F) -> Self {
        Self { best: None, best_is_shown: false, release_lines: None, patient_until: Instant::now() + PATIENCE, show }
    }

    fn quality(&self) -> Quality {
        self.best.as_ref().map_or(Quality::Nothing, |((quality, _), _)| *quality)
    }

    fn offer(&mut self, source: Source, lyrics: Lyrics) {
        let words_may_be_of_another_recording = Quality::of(&lyrics) == Quality::Words && !source.knows_the_release();
        let lyrics = match &self.release_lines {
            Some(release) if words_may_be_of_another_recording => match fit_to_release(release, source, lyrics) {
                Some(fitted) => fitted,
                None => return,
            },
            _ => lyrics,
        };
        let rank = rank(source, &lyrics);
        let knows_lines_better = self.release_lines.as_ref().is_none_or(|(known, _)| source > *known);
        if source.knows_the_release() && rank.0 >= Quality::Lines && knows_lines_better {
            self.release_lines = Some((source, lyrics.clone()));
        }
        if self.best.as_ref().is_some_and(|(best, _)| *best >= rank) {
            return;
        }
        self.best = Some((rank, lyrics));
        self.best_is_shown = false;
        let ready = self.quality() == Quality::Words || Instant::now() >= self.patient_until;
        if ready && self.waits_to_show() {
            self.show_best();
        }
    }

    fn waits_to_show(&self) -> bool {
        self.quality() > Quality::Nothing && !self.best_is_shown
    }

    fn show_best(&mut self) -> bool {
        let Some((_, lyrics)) = &self.best else { return false };
        if !self.best_is_shown {
            (self.show)(lyrics.clone());
            self.best_is_shown = true;
        }
        true
    }

    async fn search(&mut self, api: &ApiClient, song: Arc<Song>) {
        for sites in STAGES {
            if self.quality() == Quality::Words {
                return;
            }
            let mut answers = JoinSet::new();
            for &site in sites {
                answers.spawn(ask(site, api.clone(), song.clone()));
            }
            self.listen(answers).await;
        }
    }

    async fn listen(&mut self, mut answers: JoinSet<Answers>) {
        while self.quality() < Quality::Words {
            let answer = if self.waits_to_show() {
                match timeout_at(self.patient_until, answers.join_next()).await {
                    Ok(answer) => answer,
                    Err(_) => {
                        self.show_best();
                        continue;
                    }
                }
            } else {
                answers.join_next().await
            };
            let Some(answer) = answer else { return };
            for (source, lyrics) in answer.unwrap_or_default() {
                self.offer(source, lyrics);
            }
        }
    }
}

pub async fn load_lyrics(api: &ApiClient, track_uri: &str, show: impl FnMut(Lyrics)) -> Result<(), SpotifyError> {
    let mut findings = Findings::new(show);
    let (spotify, song) = tokio::join!(load_spotify(api, track_uri), Song::load(api, track_uri));
    let mut refusal = Ok(());
    match spotify {
        Ok(lyrics) => findings.offer(Source::Spotify, lyrics),
        Err(error) => refusal = Err(error),
    }
    if let Some(song) = song {
        findings.search(api, Arc::new(song)).await;
    }
    if findings.show_best() {
        Ok(())
    } else {
        refusal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::{LyricLine, Syllable};

    fn song(quality: Quality, line_ms: u64) -> Lyrics {
        let texts = ["one two three", "four five six", "seven eight nine", "ten eleven twelve"];
        let line = |(n, text): (usize, &str)| {
            let start_ms = 10_000 + line_ms * n as u64;
            let words = vec![Syllable { start: 0, start_ms, end_ms: Some(start_ms + 1_000) }];
            let syllables = if quality == Quality::Words { words } else { Vec::new() };
            LyricLine { start_ms, words: text.into(), syllables, ..Default::default() }
        };
        let sync_type = if quality == Quality::Text { "UNSYNCED" } else { "LINE_SYNCED" };
        Lyrics { sync_type: sync_type.into(), lines: texts.into_iter().enumerate().map(line).collect(), ..Default::default() }
    }

    fn shown_from(answers: &[(Source, Quality, u64)], patience: Duration) -> Vec<Quality> {
        let mut shown = Vec::new();
        let mut findings = Findings::new(|lyrics| shown.push(Quality::of(&lyrics)));
        findings.patient_until = Instant::now() + patience;
        for &(source, quality, line_ms) in answers {
            findings.offer(source, song(quality, line_ms));
        }
        findings.show_best();
        drop(findings);
        shown
    }

    #[test]
    fn words_are_shown_at_once_and_the_rest_only_after_a_wait() {
        let answers = [
            (Source::Lrclib, Quality::Text, 3_000),
            (Source::Spotify, Quality::Lines, 3_000),
            (Source::Lrclib, Quality::Lines, 3_000),
            (Source::Apple, Quality::Words, 3_000),
        ];
        assert_eq!(shown_from(&answers, PATIENCE), [Quality::Words]);
        assert_eq!(shown_from(&answers[..3], PATIENCE), [Quality::Lines]);
        assert_eq!(shown_from(&answers, Duration::ZERO), [Quality::Text, Quality::Lines, Quality::Words]);
    }

    #[test]
    fn words_of_a_slower_recording_do_not_replace_the_lines_of_this_one() {
        let slower = (Source::OtherRelease, Quality::Words, 6_000);
        assert_eq!(shown_from(&[(Source::Spotify, Quality::Lines, 3_000), slower], PATIENCE), [Quality::Lines]);
        assert_eq!(shown_from(&[slower], PATIENCE), [Quality::Words]);
    }

    #[tokio::test]
    async fn lines_are_shown_while_a_better_answer_is_on_its_way() {
        let (seen, lines_are_seen) = tokio::sync::oneshot::channel();
        let (mut seen, mut shown) = (Some(seen), Vec::new());
        let mut findings = Findings::new(|lyrics| {
            shown.push(Quality::of(&lyrics));
            seen.take().map(|seen| seen.send(()));
        });
        findings.patient_until = Instant::now() + Duration::from_millis(10);
        let mut answers = JoinSet::new();
        answers.spawn(async { vec![(Source::Lrclib, song(Quality::Lines, 3_000))] });
        answers.spawn(async {
            lines_are_seen.await.unwrap();
            vec![(Source::Apple, song(Quality::Words, 3_000))]
        });
        findings.listen(answers).await;
        drop(findings);
        assert_eq!(shown, [Quality::Lines, Quality::Words]);
    }

    #[tokio::test]
    #[ignore = "asks every lyrics site over the network"]
    async fn every_site_knows_a_famous_song() {
        let famous = Arc::new(Song {
            spotify_id: "0VjIjW4GlUZAMYd2vXMi3b".into(),
            isrc: Some("USUG11904206".into()),
            title: "Blinding Lights".into(),
            artists: vec!["The Weeknd".into()],
            album: "After Hours".into(),
            duration_ms: 200_040,
        });
        for &site in STAGES.into_iter().flatten() {
            let answers = ask(site, ApiClient::new(""), famous.clone()).await;
            assert!(answers.iter().any(|(_, lyrics)| Quality::of(lyrics) == Quality::Words), "{site:?} gave no words");
        }
    }
}
