//! New releases of the artists the listener follows: the bell above the page, its dot for what was
//! not seen yet, and the page with the releases.
use super::*;
use std::hash::Hash;

/// How often the feed is read again while the window is in front.
const POLL: Duration = Duration::from_secs(30 * 60);
/// How long releases that came in with the latest feed stay in the New section.
const FRESH: Duration = Duration::from_secs(60 * 60);
/// Height of a release row: a 56 point cover with 16 above and below.
const RELEASE_ROW: f32 = 88.;
/// Gap between release rows in Liquid Glass, where each row is its own glass panel.
const RELEASE_GAP: f32 = 12.;
/// Width of the What's New column, as on Spotify.
const RELEASE_COLUMN: f32 = 800.;

/// Which releases What's New shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewReleasesFilter {
    #[default]
    All,
    Music,
    Podcasts,
}

impl NewReleasesFilter {
    fn matches(self, card: &Card) -> bool {
        let episode = card.uri.starts_with("spotify:episode:");
        match self {
            Self::All => true,
            Self::Music => !episode,
            Self::Podcasts => episode,
        }
    }
}

/// What is known about the latest feed of new releases.
#[derive(Default)]
pub struct NewReleases {
    /// The releases of the latest feed, newest first.
    pub releases: Vec<String>,
    /// The releases that were not seen when the latest feed came in, and when it did.
    pub fresh: Vec<String>,
    pub fresh_at: Option<Instant>,
    /// Which releases the page shows.
    pub filter: NewReleasesFilter,
    pub error: Option<&'static str>,
    pub in_flight: bool,
    pub fetched_at: Option<Instant>,
    pub request: u64,
    /// Whether the main window is visible and in front, so polling only runs while someone looks at it.
    pub focused: bool,
    /// Failed reads in a row; the next automatic try waits longer each time.
    pub failures: u32,
}

impl NewReleases {
    /// How long to wait before the next automatic read; errors back off by doubling.
    fn wait(&self) -> Duration {
        POLL.saturating_mul(1 << self.failures.min(4))
    }
    /// Takes the answer to `request` if it answers the latest read. Returns whether it was
    /// accepted, and if so, whether it brought a feed rather than an error.
    fn accept(&mut self, request: u64, result: Result<Vec<String>, &'static str>) -> Option<bool> {
        if request != self.request {
            return None;
        }
        self.in_flight = false;
        self.fetched_at = Some(Instant::now());
        match result {
            Ok(list) => {
                let mut seen = HashSet::new();
                self.releases = list
                    .into_iter()
                    .filter(|u| !u.is_empty() && seen.insert(u.clone()))
                    .collect();
                self.error = None;
                self.failures = 0;
                Some(true)
            }
            Err(error) => {
                self.error = Some(error);
                self.failures = self.failures.saturating_add(1);
                Some(false)
            }
        }
    }
    /// Whether the feed has a release that was not seen yet.
    fn has_unread(&self, seen: &[String]) -> bool {
        self.releases.iter().any(|u| !u.is_empty() && !seen.contains(u))
    }
}

impl Desk {
    /// Asks for the newest releases now, unless a read is already on its way.
    pub fn refresh_new_releases(&mut self) {
        if self.new_releases.in_flight {
            return;
        }
        self.new_releases.in_flight = true;
        self.new_releases.request += 1;
        self.new_releases.fetched_at = Some(Instant::now());
        self.jobs.new_releases(self.new_releases.request);
    }
    /// A read of the new releases came back.
    pub fn new_releases_loaded(&mut self, request: u64, result: Result<Vec<String>, &'static str>) {
        if self.new_releases.accept(request, result) == Some(true) {
            let fresh: Vec<String> = self
                .new_releases
                .releases
                .iter()
                .filter(|u| !self.extra.whats_new_seen.contains(u))
                .cloned()
                .collect();
            if !fresh.is_empty() {
                self.new_releases.fresh = fresh;
                self.new_releases.fresh_at = Some(Instant::now());
            }
            if self.viewing_new_releases() {
                self.mark_new_releases_seen();
            }
        }
    }
    /// Reads the feed again every half an hour while the window is in front. Errors back off.
    pub fn new_releases_tick(&mut self, ctx: &mut Context) {
        if self.new_releases.in_flight || !self.new_releases.focused {
            return;
        }
        let wait = self.new_releases.wait();
        match self.new_releases.fetched_at.map(|at| at.elapsed()) {
            Some(elapsed) if elapsed < wait => ctx.request_repaint_after(wait - elapsed),
            _ => self.refresh_new_releases(),
        }
    }
    /// Whether the latest feed has a release that was not shown on the page yet.
    pub fn has_unread_new_releases(&self) -> bool {
        self.new_releases.has_unread(&self.extra.whats_new_seen)
    }
    /// Whether the open page shows the new releases of followed artists.
    fn viewing_new_releases(&self) -> bool {
        self.route == Route::Home(WHATS_NEW.into()) || apple::Place::of(&self.route) == Some(apple::Place::New)
    }
    /// Remembers the latest feed as seen.
    pub fn mark_new_releases_seen(&mut self) {
        let releases = self.new_releases.releases.clone();
        self.mark_new_releases_seen_uris(releases);
    }
    /// Remembers `uris`, newest first, as seen. The newest stay in the saved list longest.
    pub fn mark_new_releases_seen_uris(&mut self, uris: impl IntoIterator<Item = String>) {
        let uris: Vec<String> = uris.into_iter().collect();
        if self.extra.mark_whats_new_seen(uris.into_iter().rev()) {
            self.save();
        }
    }
    /// The bell that opens the new releases, with a dot while there is something not seen yet.
    pub fn new_releases_button(&mut self, ui: &mut Ui, a: Rect) {
        let on = self.route == Route::Home(WHATS_NEW.into());
        let clicked = icon(ui, "new-releases", a, Icon::Bell, tr("New releases"), on);
        if self.has_unread_new_releases() {
            let side = a.width().min(a.height());
            let at = a.center() + vec2(side * 0.25, -side * 0.25);
            let halo = if css::spotify() { spotify::panel_color() } else { Color::black(0.55) };
            let mut p = ui.painter();
            p.fill(Rect::from_center_size(at, Vec2::splat(10.)), Corner::Capsule, halo);
            p.fill(Rect::from_center_size(at, Vec2::splat(6.)), Corner::Capsule, accent_color());
        }
        if clicked {
            self.go(Route::Home(WHATS_NEW.into()));
        }
    }
    /// The page of the new releases of the artists and shows one follows, in the shape of Spotify's
    /// What's New.
    pub fn new_releases_page(&mut self, ui: &mut Ui, route: &Route, p: Option<&Page>) {
        ui.spacing = 0.;
        let width = ui.available_width().min(RELEASE_COLUMN);
        ui.vertical(width, |ui| {
            ui.spacing = 0.;
            page_title(ui, tr("What's New"));
            let sub = row(ui, 22.);
            text(ui, sub, tr("The latest releases from artists, podcasts, and shows you follow."), 14., Weight::Regular, muted_color());
            ui.space(16.);
            self.new_releases_filters(ui);
            ui.space(24.);
            let Some(Page::Home(h)) = p else {
                return self.pending(ui, route);
            };
            let cards: Vec<Card> = h.sections.iter().flat_map(|s| s.cards.iter().cloned()).collect();
            if !cards.is_empty() {
                let unseen: Vec<String> = cards
                    .iter()
                    .filter(|c| !self.extra.whats_new_seen.contains(&c.uri))
                    .map(|c| c.uri.clone())
                    .collect();
                if !unseen.is_empty() {
                    let stale = self.new_releases.fresh_at.is_none_or(|at| at.elapsed() > FRESH);
                    if stale {
                        self.new_releases.fresh.clear();
                        self.new_releases.fresh_at = Some(Instant::now());
                    }
                    for uri in unseen {
                        if !self.new_releases.fresh.contains(&uri) {
                            self.new_releases.fresh.push(uri);
                        }
                    }
                }
            }
            let filter = self.new_releases.filter;
            let shown: Vec<Card> = cards.iter().filter(|c| filter.matches(c)).cloned().collect();
            if shown.is_empty() {
                new_releases_empty(ui, filter);
            } else {
                let fresh: HashSet<String> = self.new_releases.fresh.iter().cloned().collect();
                let fresh_count = new_release_count(&shown, &fresh, self.new_releases.fresh_at, Instant::now());
                self.release_sections(ui, &shown, fresh_count);
            }
            self.mark_new_releases_seen_uris(cards.into_iter().map(|c| c.uri));
        });
    }

    /// The Music and Podcasts & Shows chips, or the chosen one and a clear button while a filter is on.
    fn new_releases_filters(&mut self, ui: &mut Ui) {
        const H: f32 = 32.;
        let filter = self.new_releases.filter;
        let choices: Vec<(NewReleasesFilter, &str, &str)> = match filter {
            NewReleasesFilter::All => vec![
                (NewReleasesFilter::Music, tr("Music"), "whats-new-music"),
                (NewReleasesFilter::Podcasts, tr("Podcasts & Shows"), "whats-new-podcasts"),
            ],
            // While a filter is on, Spotify shows only it beside the clear button.
            NewReleasesFilter::Music => vec![(NewReleasesFilter::Music, tr("Music"), "whats-new-music")],
            NewReleasesFilter::Podcasts => vec![(NewReleasesFilter::Podcasts, tr("Podcasts & Shows"), "whats-new-podcasts")],
        };
        let area = row(ui, H);
        let mut x = 0.;
        let mut next = filter;
        if filter != NewReleasesFilter::All {
            let a = sub(area, 0., 0., H, H);
            let (r, h) = hit(ui, "whats-new-clear", a, tr("Clear filters"));
            let gel = PressEffect::update(ui.ctx, &r, ui.enabled as u8 as f32);
            let mut p = ui.painter();
            if css::spotify() {
                p.stroke(a, Corner::Capsule, 1., Color::white(0.35 + 0.35 * h));
                p.icon(a.center(), 14., Icon::Close, text_color().lerp(WHITE, 0.35 * h));
            } else {
                p.fill(a, Corner::Capsule, Color::white(0.12 + 0.1 * h));
                p.stroke(a, Corner::Capsule, 1., Color::white(0.18 + 0.1 * h));
                p.icon(a.center(), 14., Icon::Close, text_color());
            }
            touch_light(&mut p, &gel, Corner::Capsule, 0.15);
            if r.clicked() {
                next = NewReleasesFilter::All;
            }
            x = H + 8.;
        }
        for (target, label, key) in choices {
            let w = ui.ctx.measure(label, 13.5, Weight::Semibold).x + 32.;
            let on = filter == target;
            let a = sub(area, x, 0., w, H);
            let clicked = if css::spotify() {
                whats_new_chip(ui, key, a, label, on)
            } else {
                chip_on(ui, key, a, label, 13.5, on, None)
            };
            if clicked {
                next = if on { NewReleasesFilter::All } else { target };
            }
            x += w + 8.;
        }
        if next != filter {
            self.new_releases.filter = next;
        }
    }

    /// The New and Earlier sections of releases, with a row for each.
    fn release_sections(&mut self, ui: &mut Ui, cards: &[Card], fresh_count: usize) {
        let glass = !css::spotify() && !css::apple();
        for (i, c) in cards.iter().enumerate() {
            if i == 0 && fresh_count > 0 {
                section_title(ui, tr("New"));
                ui.space(4.);
            }
            if i == fresh_count && fresh_count < cards.len() {
                if i > 0 {
                    ui.space(16.);
                }
                section_title(ui, tr("Earlier"));
                ui.space(4.);
            }
            // Glass rows stand apart as separate panels instead of sharing one sheet.
            if glass && i > 0 && i != fresh_count {
                ui.space(RELEASE_GAP);
            }
            let on = self.audio.is_context_active(&c.uri);
            let b = row(ui, RELEASE_ROW);
            self.release_row(ui, i, b, c, on);
        }
        ui.space(24.);
    }

    /// One release of What's New: cover, title, kind and artists, and the day it came out.
    fn release_row(&mut self, ui: &mut Ui, n: usize, b: Rect, c: &Card, on: bool) {
        const COVER: f32 = 56.;
        let flat = css::spotify();
        let art = sub(b, 8., (b.height() - COVER) * 0.5, COVER, COVER);
        let text_x = art.right() - b.left() + 32.;
        let button = 36.;
        self.card(ui, ("release", n, &c.uri), b, c, self.card_target(c), (art, false), |d, ui, r, h| {
            let down = press(ui, r);
            if flat {
                if h < 0.5 {
                    ui.painter().fill(sub(b, 8., 0., b.width() - 16., 1.), 0., Color::white(0.08));
                }
                ui.painter().fill(b, 4., Color::white(0.10 * h + 0.04 * down));
            } else if css::apple() {
                ui.painter().fill(b, 12., Color::white(0.06 + 0.06 * h + 0.05 * down));
            } else {
                let gel = PressEffect::update(ui.ctx, r, ui.enabled as u8 as f32);
                let mut g = Glass::new(b, 12., ui.ctx.theme.regular);
                ui.ctx.prepare_glass(r.id.with("glass"), &mut g, true);
                gel.apply(&mut g);
                ui.painter().glass(&g);
                if h > 0.001 || down > 0.001 {
                    ui.painter().fill(b, 12., Color::white(0.05 * h + 0.04 * down));
                }
            }
            d.cover(ui, art, &c.art, false, crate::pages::fallback(c));
            let a = sub(b, b.width() - button - 8., (b.height() - button) * 0.5, button, button);
            let text_w = (a.left() - b.left() - text_x - 12.).max(40.);
            text(ui, sub(b, text_x, 12., text_w, 22.), item_title(&c.uri, &c.title), 15.5, Weight::Regular, if on { accent_color() } else { WHITE });
            let subtitle = i18n::subtitle(&strip_html(&c.subtitle));
            text(ui, sub(b, text_x, 35., text_w, 18.), &subtitle, 13.5, Weight::Regular, muted_color());
            let when = format_release_date(&c.release_date);
            if !when.is_empty() {
                text(ui, sub(b, text_x, 55., text_w, 18.), &when, 13.5, Weight::Regular, muted_color());
            }
            if on && h < 0.99 {
                let old = ui.opacity;
                ui.opacity *= 1. - h;
                bars(ui, a.center(), 15., d.audio.is_on());
                ui.opacity = old;
            }
            d.card_play(ui, r.id, a, c, h)
        });
    }
}

/// The chip of a What's New filter in the Spotify skin: an outlined pill, or a green one when on.
fn whats_new_chip(ui: &mut Ui, key: impl Hash, a: Rect, label: &str, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let gel = PressEffect::update(ui.ctx, &r, ui.enabled as u8 as f32);
    let corner = Corner::Capsule;
    let mut p = ui.painter();
    if on {
        p.fill(gel.rect, corner, SPOTIFY_GREEN.lerp(WHITE, 0.12 * h));
    } else {
        if h > 0.001 {
            p.fill(gel.rect, corner, Color::white(0.08 * h));
        }
        p.stroke(gel.rect, corner, 1., Color::white(0.32 + 0.28 * h));
    }
    button_words(ui, a.expand2(vec2(4., 0.)), &gel, label, None, 13.5, Weight::Semibold, if on { WHITE } else { text_color() });
    r.clicked()
}

/// The message of What's New when there is nothing to show for the chosen filter.
fn new_releases_empty(ui: &mut Ui, filter: NewReleasesFilter) {
    match filter {
        NewReleasesFilter::Music => {
            state(ui, Icon::Music, tr("Nothing new in music"), tr("Follow your favorite artists and we'll keep you updated on them."), None);
        }
        NewReleasesFilter::Podcasts => {
            state(ui, Icon::Mic, tr("Nothing new in podcasts"), tr("Follow your favorite podcasts and we'll keep you updated on them."), None);
        }
        NewReleasesFilter::All => {
            state(
                ui,
                Icon::Bell,
                tr("We don't have any updates for you yet"),
                tr("When there's news, we'll post it here. Follow your favorite artists and podcasts to stay updated on them too."),
                None,
            );
        }
    }
}

/// How many releases at the top of `cards` belong in the New section: those that came in with the
/// latest feed, before the first one that did not, for as long as the snapshot is under an hour old.
fn new_release_count(cards: &[Card], fresh: &HashSet<String>, fresh_at: Option<Instant>, now: Instant) -> usize {
    let fresh_enough = fresh_at.is_some_and(|at| now.checked_duration_since(at).unwrap_or_default() <= FRESH);
    if !fresh_enough {
        return 0;
    }
    cards.iter().take_while(|c| fresh.contains(&c.uri)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unread_releases_only_cover_what_is_not_seen() {
        let mut state = NewReleases {
            request: 1,
            ..Default::default()
        };
        assert_eq!(
            state.accept(1, Ok(vec!["b".into(), "a".into(), "b".into(), String::new()])),
            Some(true)
        );
        assert_eq!(state.releases, ["b", "a"]);
        assert!(state.has_unread(&[]));
        assert!(state.has_unread(&["b".into()]));
        assert!(!state.has_unread(&["b".into(), "a".into()]));
        state.releases.clear();
        assert!(!state.has_unread(&[]));
    }

    #[test]
    fn stale_and_failed_reads_keep_what_was_there_and_back_off() {
        let mut state = NewReleases {
            request: 2,
            in_flight: true,
            ..Default::default()
        };
        // A reply to an older read changes nothing.
        assert_eq!(state.accept(1, Ok(vec!["old".into()])), None);
        assert!(state.in_flight && state.releases.is_empty());
        assert_eq!(state.accept(2, Ok(vec!["a".into()])), Some(true));
        assert!(!state.in_flight);
        assert_eq!((state.failures, state.wait()), (0, POLL));
        state.request = 3;
        assert_eq!(state.accept(3, Err("offline")), Some(false));
        assert_eq!(state.error, Some("offline"));
        assert_eq!(state.releases, ["a"]);
        assert_eq!((state.failures, state.wait()), (1, POLL * 2));
        for _ in 0..10 {
            state.request += 1;
            assert_eq!(state.accept(state.request, Err("offline")), Some(false));
        }
        // The wait stops growing at sixteen times the usual one.
        assert_eq!(state.wait(), POLL * 16);
        state.request += 1;
        assert_eq!(state.accept(state.request, Ok(Vec::new())), Some(true));
        assert_eq!((state.error, state.failures, state.wait()), (None, 0, POLL));
        assert!(state.releases.is_empty());
    }

    fn release(uri: &str) -> Card {
        Card {
            uri: uri.into(),
            kind: if uri.starts_with("spotify:episode:") { EntityKind::Other } else { EntityKind::Album },
            title: String::new(),
            subtitle: String::new(),
            release_date: String::new(),
            art: ImageSet::default(),
            color: None,
            round: false,
            track: None,
        }
    }

    #[test]
    fn new_releases_are_the_fresh_ones_before_the_first_old_one() {
        let cards: Vec<Card> = ["spotify:album:a", "spotify:album:b", "spotify:album:c"].map(release).into();
        let fresh: HashSet<String> = ["spotify:album:a", "spotify:album:b"].map(String::from).into();
        let now = Instant::now();
        assert_eq!(new_release_count(&cards, &fresh, Some(now), now), 2);
        // A fresh release below an old one does not make a New section.
        let lower: HashSet<String> = ["spotify:album:b", "spotify:album:c"].map(String::from).into();
        assert_eq!(new_release_count(&cards, &lower, Some(now), now), 0);
        let all: HashSet<String> = cards.iter().map(|c| c.uri.clone()).collect();
        assert_eq!(new_release_count(&cards, &all, Some(now), now), 3);
        // After an hour they all move to Earlier.
        assert_eq!(new_release_count(&cards, &fresh, Some(now - FRESH - Duration::from_secs(1)), now), 0);
        assert_eq!(new_release_count(&cards, &fresh, None, now), 0);
    }

    #[test]
    fn release_filters_split_music_and_episodes() {
        let album = release("spotify:album:a");
        let episode = release("spotify:episode:e");
        assert!(NewReleasesFilter::All.matches(&album) && NewReleasesFilter::All.matches(&episode));
        assert!(NewReleasesFilter::Music.matches(&album) && !NewReleasesFilter::Music.matches(&episode));
        assert!(!NewReleasesFilter::Podcasts.matches(&album) && NewReleasesFilter::Podcasts.matches(&episode));
        assert_eq!(NewReleasesFilter::default(), NewReleasesFilter::All);
    }
}
