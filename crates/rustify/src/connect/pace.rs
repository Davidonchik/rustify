//! How often the volume of another device is sent. Spotify refuses the account for a while after too
//! many requests, so only the newest value goes out, a few times in a second, and it waits and tries
//! again when it is refused.
use std::time::Duration;
use tokio::time::Instant;

const GAP: Duration = Duration::from_millis(250);
/// The first wait after a refusal. Every further one is twice as long.
const WAIT: Duration = Duration::from_secs(3);
/// A value that is older than this may no longer be what the listener wants.
const LONGEST: Duration = Duration::from_secs(30);
const TRIES: u32 = 4;

pub struct Pace {
    held: Option<(String, u32)>,
    next: Instant,
    refused: u32,
}
impl Pace {
    pub fn new() -> Self {
        Self { held: None, next: Instant::now(), refused: 0 }
    }
    /// Takes the place of a value that has not been sent yet.
    pub fn set(&mut self, target: String, raw: u32) {
        self.held = Some((target, raw))
    }
    /// When the value that waits may go out.
    pub fn due(&self) -> Option<Instant> {
        self.held.as_ref().map(|_| self.next)
    }
    pub fn take(&mut self) -> Option<(String, u32)> {
        self.held.take()
    }
    pub fn sent(&mut self, now: Instant) {
        self.refused = 0;
        self.next = now + GAP
    }
    /// Spotify had too many requests, and may have said how long it wants none. Returns whether it is
    /// time to give up and tell the listener.
    pub fn refused(&mut self, now: Instant, value: (String, u32), after: Option<Duration>) -> bool {
        self.refused += 1;
        let wait = after.unwrap_or(WAIT * (1 << (self.refused - 1).min(4)));
        self.next = now + wait.clamp(Duration::from_secs(1), 2 * LONGEST);
        let over = self.refused >= TRIES || wait > LONGEST;
        if !over {
            self.held.get_or_insert(value);
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_sends_only_the_newest_value() {
        let mut p = Pace::new();
        let start = Instant::now();
        let (mut now, mut sent) = (start, Vec::new());
        // Two seconds with the slider in hand, a new value every 4 ms.
        for n in 0..500 {
            p.set("speaker".into(), n);
            if p.due().is_some_and(|at| at <= now) {
                sent.push(p.take().unwrap().1);
                p.sent(now)
            }
            now += Duration::from_millis(4)
        }
        assert!((7..=9).contains(&sent.len()), "{sent:?}");
        // The value it was left at still goes out.
        now += GAP;
        assert!(p.due().unwrap() <= now && p.take() == Some(("speaker".into(), 499)));
        p.sent(now);
        assert!(p.due().is_none(), "and nothing after it");
    }
    #[test]
    fn a_refusal_waits_and_tries_again() {
        let mut p = Pace::new();
        let now = Instant::now();
        let value = || ("speaker".to_owned(), 7);
        for wait in [3, 6, 12] {
            assert!(!p.refused(now, value(), None));
            assert_eq!(p.due(), Some(now + Duration::from_secs(wait)));
            assert_eq!(p.take(), Some(value()));
        }
        assert!(p.refused(now, value(), None) && p.due().is_none());
        // What was set meanwhile is newer.
        p.sent(now);
        p.set("speaker".into(), 9);
        assert!(!p.refused(now, value(), Some(Duration::from_secs(5))));
        assert_eq!((p.due(), p.take()), (Some(now + Duration::from_secs(5)), Some(("speaker".into(), 9))));
        // Too long to keep it.
        assert!(p.refused(now, value(), Some(Duration::from_secs(600))) && p.due().is_none());
    }
}
