//! Pages: what a playlist, an album, a person or a search result looks like.
use super::*;
use changes::Change;
use library::{readable, Rows};
use menus::Menu;
use rust_glass::widgets::scroll::{restore_scroll_offset, scroll_offset, scroll_position, scroll_to, set_scroll_offset};
use std::hash::Hash;

fn tracks_exhausted(s: &SearchData) -> bool {
    s.tracks.is_empty() && !s.next.contains_key(&SearchGroup::Tracks)
}

#[test]
fn a_video_only_page_can_still_have_songs_after_it() {
    let v = serde_json::json!({"data": {"searchV2": {
        "tracksV2": {"totalCount": 2, "items": [
            {"item": {"data": {
                "__typename": "Track", "uri": "spotify:track:v", "name": "Clip",
                "trackMediaType": "VIDEO"
            }}}
        ]}
    }}});
    let mut s = rustify_core::catalog::parse_search(&v, "q");
    assert!(s.tracks.is_empty());
    assert!(!tracks_exhausted(&s));
    s.extend(SearchGroup::Tracks, SearchData::default());
    assert!(tracks_exhausted(&s));
}

/// Lines of a table get no longer than this on a very wide window.
const PAGE: f32 = 2200.;
/// Settings and other pages of text and switches.
pub const TEXT: f32 = 880.;
/// Height of a page head, which is also its cover.
const HEAD: f32 = 132.;
const TIGHT_HEAD: f32 = 112.;
/// The chips above the liked songs are asked for again after this long.
const MOODS_LAST: Duration = Duration::from_secs(3600);
/// Height of a compact card.
const ENTRY: f32 = 58.;
/// Height of a card in a list.
const LIST_ROW: f32 = 64.;
/// Below this width a page gives its covers up to keep names readable.
pub const TIGHT: f32 = 440.;
/// How long the parts of a page take to change places, and when the old one has left.
const SWAP: f64 = 0.24;
const LEFT: f64 = 0.26;
const SEARCH_FILTERS: &[&str] = &[
    "All",
    "Tracks",
    "Albums",
    "Playlists",
    "Profiles",
    "Artists",
    "Podcasts & Shows",
    "Audiobooks",
    "Authors",
];

/// What the head of a playlist, album, artist, song or podcast says.
pub struct Head<'a> {
    pub title: &'a str,
    /// Known facts only, so a missing year leaves no gap behind.
    pub facts: Vec<String>,
    pub text: String,
    pub art: &'a ImageSet,
    pub artists: &'a [ArtistRef],
    /// Account the playlist belongs to, when that is somebody else.
    pub owner: &'a str,
    pub owner_id: &'a str,
    /// Members of a collaborative playlist, owner first.
    pub members: &'a [rustify_core::catalog::PlaylistMember],
    pub round: bool,
    pub verified: bool,
    pub liked: bool,
    /// What saving this page stores. `None` when it cannot be saved.
    pub saves: Option<LibraryKind>,
    pub own: bool,
    /// Playlist page URI when this page can be downloaded for offline listening.
    pub download: Option<&'a str>,
    pub rows: Rows<'a>,
}
impl<'a> Head<'a> {
    fn of(p: &'a Page) -> Option<Self> {
        let count = |n: u64, one: &str, many: &str| i18n::tn(one, many, n);
        let long = |ms: u64| if ms < 60_000 { String::new() } else { format_duration_long(ms) };
        let (name, uri, tracks) = p.playback()?;
        let added_by = match p {
            Page::List(l) => Some(l.added_by.as_slice()),
            _ => None,
        };
        let mut h = Head {
            title: name,
            facts: Vec::new(),
            text: String::new(),
            art: match p {
                Page::List(l) => &l.art,
                Page::Album(a) => &a.art,
                Page::Artist(a) => &a.art,
                Page::Track(t) => &t.art,
                Page::Show(s, _) => &s.show.art,
                _ => return None,
            },
            artists: &[],
            owner: "",
            owner_id: "",
            members: &[],
            round: false,
            verified: false,
            liked: false,
            saves: None,
            own: false,
            download: None,
            rows: Rows { name, uri, tracks, order: None, own: None, added_by, limit: usize::MAX, art: true },
        };
        match p {
            Page::List(l) => {
                h.liked = l.uri == LIKED;
                h.own = !h.liked && l.owner == "You";
                h.saves = (!h.liked && !h.own).then_some(LibraryKind::Playlist);
                h.download = Some(&l.uri);
                h.rows.own = h.own.then_some(l);
                h.text = strip_html(&l.description);
                if h.saves.is_some() && readable(&l.owner) && l.owner != "Unknown" {
                    h.owner = &l.owner;
                    h.owner_id = &l.owner_id
                }
                if l.members.len() > 1 {
                    h.members = &l.members
                }
                h.facts = vec![count(l.total_tracks, "{count} song", "{count} songs"), long(l.total_ms)];
                if css::apple() && !is_liked(&l.uri) {
                    h.facts.insert(0, l.public.map_or("", |p| if p { tr("Public") } else { tr("Private") }).to_owned())
                }
            }
            Page::Album(a) => {
                h.artists = &a.artists;
                h.saves = Some(LibraryKind::Album);
                h.download = Some(&a.uri);
                h.rows.art = false;
                h.facts = vec![a.year.clone(), count(a.tracks.len() as u64, "{count} song", "{count} songs"), long(a.total_ms)];
            }
            Page::Artist(a) => {
                h.round = true;
                h.verified = a.verified;
                h.saves = Some(LibraryKind::Artist);
                h.facts = vec![
                    tf("{count} monthly listeners", &[("count", &format_count(a.monthly_listeners))]),
                    count(a.followers, "{count} follower", "{count} followers"),
                ];
            }
            Page::Track(t) => {
                h.artists = &t.artists;
                h.facts = vec![t.album.as_ref().map_or_else(String::new, |a| a.name.clone()), format_ms(t.duration_ms)];
            }
            Page::Show(s, _) => {
                let book = s.show.is_audiobook;
                h.saves = Some(if book { LibraryKind::Audiobook } else { LibraryKind::Show });
                h.text = strip_html(&s.show.description);
                h.facts = vec![
                    s.show.publisher.clone(),
                    if book {
                        count(s.total_episodes, "{count} chapter", "{count} chapters")
                    } else {
                        count(s.total_episodes, "{count} episode", "{count} episodes")
                    },
                ];
            }
            _ => (),
        }
        h.facts.retain(|f| !f.is_empty());
        if h.title.is_empty() {
            h.title = tr("Untitled");
        }
        Some(h)
    }
}
/// "2026-12-22T19:00:00Z" as "December 22", or with its `year`. Nothing for a date that is not one.
pub fn day(stamp: &str, year: bool) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut parts = stamp.split('T').next().unwrap_or_default().split('-');
    let y = parts.next().unwrap_or_default();
    let mut number = || parts.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    let (m, d) = (number(), number());
    if !(1..=12).contains(&m) || d == 0 {
        return String::new();
    }
    if i18n::current() != Language::English {
        return i18n::format_date(year.then_some(y), m, d);
    }
    let month = MONTHS[m - 1];
    if year { format!("{month} {d}, {y}") } else { format!("{month} {d}") }
}
/// Compact cards next to each other.
fn columns(ui: &Ui) -> usize {
    (ui.available_width() / 310.).floor().clamp(2., 4.) as usize
}
pub fn is_liked(uri: &str) -> bool {
    uri == LIKED || uri == LIKED_SONGS_URI
}
/// The pointer is in the visible part of `a`, whichever widget there takes the press.
fn inside(ui: &Ui, a: Rect) -> bool {
    ui.pointer_in(a)
}
pub(crate) fn fallback(c: &Card) -> Icon {
    if is_liked(&c.uri) { Icon::Heart } else { Icon::Music }
}
/// How a card rises below the pointer in Liquid Glass. The other themes only light it up or darken it.
fn raised(ui: &Ui, h: f32) -> Vec2 {
    let still = css::spotify() || css::apple() || ui.ctx.theme.reduce_motion;
    vec2(0., if still { 0. } else { -4. * h })
}

/// Builds a saveable [`LibraryItem`] from a card when its URI can live in Your Library.
pub fn card_library_item(c: &Card) -> Option<LibraryItem> {
    let uri = canonical_uri(&c.uri);
    let kind = if uri.starts_with("spotify:playlist:") {
        LibraryKind::Playlist
    } else if uri.starts_with("spotify:album:") {
        LibraryKind::Album
    } else if uri.starts_with("spotify:artist:") {
        LibraryKind::Artist
    } else if uri.starts_with("spotify:show:") {
        LibraryKind::Show
    } else if uri.starts_with("spotify:audiobook:") {
        LibraryKind::Audiobook
    } else if uri.starts_with("spotify:episode:") {
        LibraryKind::Episode
    } else {
        return None;
    };
    Some(LibraryItem {
        uri,
        kind,
        name: c.title.clone(),
        subtitle: strip_html(&c.subtitle),
        art: c.art.clone(),
        color: c.color,
        ..Default::default()
    })
}
/// The one entry that is playing now: the last play of the song, or else of the list it comes
/// from. An evening with one record leaves both in the history many times over.
fn playing_now(items: &[RecentItem], song: &str, list: &str) -> Option<usize> {
    let last = |uri: &str| items.iter().position(|i| !uri.is_empty() && (i.uri == uri || is_liked(&i.uri) && is_liked(uri)));
    last(song).or_else(|| last(list))
}

/// The buttons at the ends of a shelf in the Apple Music version, and how far they are from its edge.
pub const PADDLE: Vec2 = vec2(26., 48.);
pub const PADDLE_EDGE: f32 = 20.;

/// Keep the bar inside the window and clear of panel resize handles. Only search in the
/// Spotify layout has a margin outside its view.
fn scroll_page(ui: &mut Ui, scroll: ScrollArea, skin: Skin, search: bool, draw: impl FnOnce(&mut Ui)) {
    let outside = match skin {
        Skin::Glass => SCROLL_GUTTER,
        Skin::Apple => apple::PAD - 3.,
        Skin::Spotify if search => spotify::SIDE,
        Skin::Spotify => 0.,
    };
    let outer = ui.clip;
    let edge = ui.max_rect.right() + outside - SCROLL_GUTTER;
    scroll.bar_inset(-outside).show(ui, |ui| {
        if skin == Skin::Apple {
            ui.clip.min.x = outer.left();
            ui.clip.max.x = outer.right();
        }
        // Shelves run up to the clip, including partial covers. On glass they stop at the
        // column itself, leaving a little room for focus rings and selected theme outlines.
        ui.clip.max.x = ui.clip.right().min(if skin == Skin::Glass { edge + 4. } else { edge });
        draw(ui)
    })
}

fn shelf_bleed(ui: &Ui, skin: Skin) -> (f32, f32) {
    if skin == Skin::Glass {
        return (0., 0.);
    }
    let x = ui.next_pos().x;
    (x - ui.clip.left(), ui.clip.right() - x - ui.available_width())
}

/// How the tile of a genre is laid out in the Music version, in the proportions of Spotify. `k` is 1 except
/// on the narrowest pages, see [`Desk::genre_cells`].
#[derive(Clone, Copy)]
struct GenreTile {
    w: f32,
    k: f32,
}
impl GenreTile {
    /// How far the cover is turned, in degrees.
    const TURN: f32 = 25.;
    /// The size of the title, and the smallest it gets for a word that is too long.
    const TITLE: (f32, f32) = (15., 11.);
    fn new(size: Vec2) -> Self {
        Self { w: size.x, k: size.y / apple::GENRE_TILE.y }
    }
    /// Where the title begins.
    fn title(self) -> Vec2 {
        vec2(14., 10.) * self.k
    }
    /// The cover before it is turned. It goes out over the lower right corner.
    fn cover(self) -> Rect {
        Rect::from_center_size(vec2(self.w - 25. * self.k, (apple::GENRE_TILE.y - 34.) * self.k), Vec2::splat(76. * self.k))
    }
    /// How wide a line of the title may be that ends `low` below its top. The left edge of the cover leans,
    /// so the first line has more room than those below it.
    fn room(self, low: f32) -> f32 {
        let (y, c) = (self.title().y + low, self.cover());
        if y > (apple::GENRE_TILE.y - 8.) * self.k {
            return 0.;
        }
        let (sin, cos) = Self::TURN.to_radians().sin_cos();
        let half = c.width() * 0.5;
        let corner = c.center() + vec2(half * (sin - cos), -half * (sin + cos));
        corner.x - (y - corner.y).max(0.) * sin / cos - 6. * self.k - self.title().x
    }
}

/// What the page of a shelf of an artist is called.
pub fn shelf_title(shelf: ArtistShelf, name: &str) -> String {
    match shelf {
        ArtistShelf::Albums => tr("Albums").into(),
        ArtistShelf::Singles => tr("Singles & EPs").into(),
        ArtistShelf::Compilations => tr("Compilations").into(),
        ArtistShelf::AppearsOn => tr("Appears on").into(),
        ArtistShelf::Related => tr("Similar artists").into(),
        ArtistShelf::Featuring => tf("Featuring {artist}", &[("artist", name)]),
    }
}

impl Desk {
    pub fn page(&mut self, ui: &mut Ui, route: &Route, p: Option<&Page>) {
        if let Some(place) = apple::Place::of(route).filter(|_| css::apple()) {
            return self.place_apple(ui, place);
        }
        let covers = matches!((route, p), (Route::Home(_), _) | (_, Some(Page::Library(_) | Page::Search(..) | Page::Recent(_) | Page::Browse(_) | Page::User(_) | Page::Cards(_) | Page::Records(_) | Page::Genre(_))));
        let draw = |ui: &mut Ui| match (route, p) {
            (Route::Settings, _) => self.settings(ui),
            (Route::Themes, _) => self.themes_page(ui),
            (Route::Theme(id), _) => self.theme_page(ui, id),
            (Route::Home(id), _) => self.home(ui, route, id, p),
            (_, None) => self.pending(ui, route),
            (Route::Recents(from), Some(Page::Recent(r))) => self.recents(ui, *from, r),
            (_, Some(p)) => match p {
                Page::Library(_) => self.library_page(ui, route),
                Page::Search(s) => self.results(ui, s),
                Page::Browse(cards) => self.browse(ui, cards),
                Page::List(_) | Page::Album(_) | Page::Artist(_) | Page::Track(_) | Page::Show(..) => self.collection(ui, p),
                Page::Episode(e) => self.episode(ui, e),
                Page::User(u) => self.user(ui, route, u),
                Page::Cards(c) => self.cards_page(ui, route, c),
                Page::Records(a) => self.discography(ui, a),
                Page::Genre(g) => self.genre_page(ui, g),
                Page::Files(ts) => self.files(ui, ts),
                _ => (),
            },
        };
        // Settings, Themes and the editor share a column, including their headings and tabs.
        if route.is_local() {
            return ui.with_max_width(TEXT, draw);
        }
        let most = if covers { f32::MAX } else if matches!(p, Some(Page::Episode(_))) { TEXT } else { PAGE };
        // Narrower pages keep the left edge of the others, so titles do not jump.
        let w = ui.available_width().min(most);
        ui.vertical(w, draw);
        if p.is_some_and(Page::is_cut) {
            self.cut_line(ui, route)
        }
    }
    /// Below a page of which some is missing: says so, and asks for it again.
    fn cut_line(&mut self, ui: &mut Ui, route: &Route) {
        ui.space(24.);
        let r = row(ui, 56.);
        let a = visible_row(ui, r);
        if self.loading.contains_key(route) {
            return sized_spinner(ui, a.center(), 0.8, 9.);
        }
        center(ui, sub(a, 0., 0., a.width(), 24.), tr("Some of this page couldn’t be loaded."), 13.5, Weight::Regular, MUTED);
        let label = tr("Try again");
        let w = ui.ctx.measure(label, 13.5, Weight::Semibold).x + 2.;
        if link_text_ex(ui, "cut-again", Rect::from_center_size(vec2(a.center().x, a.top() + 40.), vec2(w, 24.)), label, 13.5, Weight::Semibold, accent_color()).0 {
            self.reload(route.clone())
        }
    }
    fn search_filters(&self, ui: &mut Ui) -> usize {
        let labels: Vec<_> = SEARCH_FILTERS.iter().map(|l| tr(l)).collect();
        let widths: Vec<f32> = labels.iter().map(|l| ui.ctx.measure(l, 13.5, Weight::Semibold).x + 26.).collect();
        let at = flow(&widths, 8., ui.available_width());
        let a = row(ui, 34. * (1 + at.last().map_or(0, |p| p.1)) as f32);
        let items: Vec<_> = labels.into_iter().enumerate().map(|(n, l)| (sub(a, at[n].0, at[n].1 as f32 * 34. + 1., widths[n], 32.), l)).collect();
        // A search that slides out next to the new one has buttons of its own.
        let twin = self.v.rendering_old && matches!(self.route, Route::Search(_));
        let on = self.v.search_filter;
        choose(&mut steady(ui, Id::new(("search-filters", twin)), a), Choices::Buttons, &items, 14., Some(on)).unwrap_or(on)
    }
    /// How far what was there `at` that time has left, and how far the next has come.
    fn swap(&self, ctx: &mut Context, at: f64) -> (f32, f32) {
        if self.extra.reduce || ctx.theme.reduce_motion {
            return (1., 1.);
        }
        let ease_out = |v: f32| 1. - (1. - v.clamp(0., 1.)).powi(3);
        let x = ((ctx.time - at) / motion::secs(Move::Page, SWAP)) as f32;
        if x < 1. {
            ctx.request_repaint()
        }
        // The same timing as page switches: the old one leaves first.
        (ease_out(x / LEFT as f32), ease_out((x - 0.20) / 0.80))
    }
    /// The page of `route` in its scroll area. Search keeps its filters above
    /// the area, and every filter scrolls on its own. Returns how far the
    /// page is scrolled.
    pub fn page_view(
        &mut self,
        ui: &mut Ui,
        route: &Route,
        p: Option<&Page>,
        area: Rect,
        insets: (f32, f32),
        fade: (f32, f32),
    ) -> f32 {
        if css::apple() && apple::Place::of(route) == Some(apple::Place::Artists) {
            let whole = area.expand2(vec2(apple::PAD, 0.));
            ui.in_rect(route, whole, |ui| {
                self.artists_apple(ui, whole);
                self.artists_edge(ui, whole)
            });
            return 0.;
        }
        let search = matches!(route, Route::Search(q) if !q.is_empty());
        if !search {
            return self.page_body(ui, route, p, area, insets, fade);
        }
        let filter = self.v.search_filter;
        let (selected, top) = ui.in_rect("search-line", area, |ui| {
            ui.spacing = 0.;
            ui.space(insets.0);
            let selected = self.search_filters(ui);
            ui.space(6.);
            (selected, ui.next_pos().y)
        });
        let area = Rect { min: vec2(area.left(), top), max: area.max };
        let insets = (4., insets.1);
        let (opacity, enabled, mut by) = (ui.opacity, ui.enabled, 0.);
        if let Some((from, at)) = self.v.filter_swap.filter(|_| !self.v.rendering_old && p.is_some()) {
            let (out, inn) = self.swap(ui.ctx, at);
            let dir = if filter > from { 1. } else { -1. };
            if out < 1. {
                (ui.opacity, ui.enabled) = (opacity * (1. - out) / OFF, false);
                (self.v.search_filter, self.v.rendering_old) = (from, true);
                self.page_body(ui, route, p, area.translate(vec2(-dir * 8. * out, 0.)), insets, fade);
                (self.v.search_filter, self.v.rendering_old) = (filter, false);
                ui.enabled = enabled
            }
            if inn >= 1. {
                self.v.filter_swap = None
            }
            by = dir * 16. * (1. - inn);
            ui.opacity = opacity * inn
        }
        let position = self.page_body(ui, route, p, area.translate(vec2(by, 0.)), insets, fade);
        ui.opacity = opacity;
        if selected != filter && !self.v.rendering_old {
            self.v.search_filter = selected;
            self.v.filter_swap = Some((filter, ui.ctx.time));
            ui.ctx.request_repaint();
        }
        position
    }
    /// The part of [`Self::page_view`] that scrolls.
    fn page_body(
        &mut self,
        ui: &mut Ui,
        route: &Route,
        p: Option<&Page>,
        area: Rect,
        insets: (f32, f32),
        fade: (f32, f32),
    ) -> f32 {
        let search = matches!(route, Route::Search(q) if !q.is_empty());
        let key = (route.clone(), if search { self.v.search_filter } else { 0 });
        let column = if css::spotify() && !search {
            if route.is_local() {
                area.width() - 48.
            } else {
                spotify::page_column(area.width())
            }
        } else {
            0.
        };
        let mut position = 0.;
        ui.in_rect(&key, area, |ui| {
            if search {
                ui.spacing = 0.;
                if let Some(place) = self.v.search_scroll.get_mut(&key).filter(|_| p.is_some()) {
                    if place.resized(area.width()) || scroll_offset(ui, "page").y == 0. {
                        restore_scroll_offset(ui, "page", vec2(0., place.y));
                    }
                }
                self.v.search_list = None;
            }
            if *route == Route::Themes && std::mem::take(&mut self.themes.from_top) {
                set_scroll_offset(ui, "page", Vec2::ZERO)
            }
            self.keep_grids(ui, "page", route);
            let mut scroll = ScrollArea::new()
                .id("page")
                .height(ui.available_height())
                .fade(fade.0, fade.1)
                .insets(insets.0, insets.1);
            if column > 0. {
                scroll = scroll.content_width(column);
            }
            scroll_page(ui, scroll, self.extra.skin.unwrap_or_default(), search, |ui| {
                ui.spacing = 10.;
                self.page(ui, route, p)
            });
            position = scroll_position(ui, "page").y;
            if search && p.is_some() && !self.v.rendering_old {
                let y = scroll_offset(ui, "page").y;
                if y > 0.5 {
                    let list = self
                        .v
                        .search_list
                        .map(|(k, top)| (k, top - area.top() + position));
                    let place = self.v.search_scroll.entry(key.clone()).or_default();
                    place.scrolled(y);
                    if place.laid_out(list, area.width()) {
                        restore_scroll_offset(ui, "page", vec2(0., place.y));
                        ui.ctx.request_repaint();
                    }
                } else {
                    self.v.search_scroll.remove(&key);
                }
            }
        });
        position
    }
    /// What a route shows before its page is there: the reason it failed, or its outline.
    pub fn pending(&mut self, ui: &mut Ui, route: &Route) {
        if let Some(why) = self.errors.get(route).copied() {
            lower(ui);
            if state(ui, Icon::WifiOff, tr("Couldn’t open this page"), why, Some((tr("Try again"), Icon::Refresh))) {
                self.reload(route.clone())
            }
        } else {
            lower(ui);
        }
    }

    // ----- collections -----

    fn collection(&mut self, ui: &mut Ui, p: &Page) {
        let mut liked_list = false;
        let mut order: Option<Vec<usize>> = None;
        let mut sort_setting: Option<PlaylistSortSetting> = None;
        if let Page::List(l) = p {
            liked_list = l.uri == LIKED || l.uri == LIKED_SONGS_URI || self.route.uri() == LIKED;
            let sort = self.playlist_sort_for(&l.uri, liked_list);
            sort_setting = Some(sort);
            order = Some(playlist_sort_order(&l.tracks, sort));
            if liked_list {
                self.want_moods(&l.tracks);
                // Play and Shuffle take those that are shown.
                order = order.map(|o| self.in_mood(&l.tracks, o))
            }
        }
        if let Page::Album(a) = p {
            order = self.album_order(a)
        }
        let Some(mut h) = Head::of(p) else { return };
        if let (Page::List(l), true) = (p, css::apple()) {
            // Spotify writes the account there, which has a name of its own.
            let name = match self.pages.get(&Route::Profile).map(AsRef::as_ref) {
                Some(Page::Profile(me)) if me.username.eq_ignore_ascii_case(&l.made_for) && !me.display_name.is_empty() => &me.display_name,
                _ => &l.made_for,
            };
            if !name.is_empty() && readable(name) {
                h.facts.insert(0, tf("Made for {name}", &[("name", name)]))
            }
        }
        ui.spacing = 0.;
        if let (Page::Artist(a), true) = (p, css::apple()) {
            return self.artist_apple(ui, a, &h);
        }
        self.head(ui, &h, order.as_deref());
        ui.space(if css::apple() { 20. } else { 12. });
        // A playlist has its description in the head there.
        let told = css::spotify() && matches!(p, Page::List(_));
        if !h.text.is_empty() && !told {
            if css::apple() {
                self.about_apple(ui, h.rows.uri, &h.text)
            } else {
                self.blurb(ui, h.rows.uri, &h.text, 2);
                ui.space(12.)
            }
        }
        let own = h.own;
        match p {
            Page::Show(s, tracks) => {
                // In the look of Apple Music a button at the top sorts them.
                if s.show.is_podcast && !css::apple() {
                    self.episode_sort_control(ui, &s.show.uri);
                    if !css::spotify() {
                        ui.space(8.)
                    }
                }
                if css::apple() {
                    self.show_facts(ui, &s.show)
                }
                self.episodes(ui, s, tracks)
            }
            Page::Artist(a) => {
                if !h.rows.tracks.is_empty() {
                    section_title(ui, tr("Popular"));
                    self.some_rows(ui, h.rows, 5)
                }
                for (title, shelf, cards) in [
                    ("Albums", ArtistShelf::Albums, &a.albums),
                    ("Singles & EPs", ArtistShelf::Singles, &a.singles),
                    ("Compilations", ArtistShelf::Compilations, &a.compilations),
                ] {
                    let all = Route::Shelf(a.uri.clone(), shelf);
                    self.shelf_strip_to(ui, title, None, cards, self.look.card, Some((all, cards.len())));
                }
                let bio = strip_html(&a.bio);
                if !bio.is_empty() {
                    ui.space(24.);
                    section_title(ui, tr("About"));
                    ui.space(4.);
                    self.blurb(ui, "bio", &bio, 5)
                }
            }
            _ if h.rows.tracks.is_empty() => {
                let action = own.then_some((tr("Find songs"), Icon::Search));
                if state(ui, Icon::Music, tr("No songs here yet"), if own { tr("Search for one and add it from its menu") } else { tr("Check back later") }, action) {
                    self.v.focus_search = true;
                    self.go(Route::Search(String::new()))
                }
            }
            Page::Track(t) => self.song(ui, t, h.rows),
            Page::List(l) => {
                let above = self.mix_beside(ui, &l.uri);
                let picked = if css::apple() {
                    // The button next to the search field has the orders there.
                    self.playlist_sort_for(&l.uri, liked_list)
                } else {
                    self.playlist_sort_control(ui, &l.uri, liked_list)
                };
                if Some(picked) != sort_setting {
                    order = Some(playlist_sort_order(&l.tracks, picked));
                    if liked_list {
                        order = order.map(|o| self.in_mood(&l.tracks, o))
                    }
                }
                if liked_list {
                    self.mood_chips(ui)
                }
                // Next to Play in the Apple Music version, see `actions_apple`.
                if !css::apple() {
                    self.mix_tools(ui, l, own, above);
                    if !css::spotify() {
                        ui.space(8.)
                    }
                }
                let art = h.rows.art && ui.available_width() >= TIGHT;
                if let Some(((sort, mood), out, inn)) = self.list_turns(ui.ctx, picked) {
                    self.v.rows_in = Some(if out < 1. { (1. - out, 0.) } else { (inn, 10. * (1. - inn)) });
                    if out < 1. {
                        let old = playlist_sort_order(&l.tracks, sort);
                        order = Some(if liked_list { self.of_mood(&l.tracks, old, mood.as_ref()) } else { old })
                    }
                }
                let order = self.found_in_page(ui.ctx, &l.tracks, order.as_deref()).or(order);
                self.rows(ui, Rows { art, order: order.as_deref(), ..h.rows });
            }
            _ => {
                if matches!(p, Page::Album(a) if a.tracks.len() > 1) && !css::apple() {
                    self.mix_album(ui, h.rows.uri);
                }
                let art = h.rows.art && ui.available_width() >= TIGHT;
                let found = self.found_in_page(ui.ctx, h.rows.tracks, order.as_deref()).or(order);
                self.rows(ui, Rows { art, order: found.as_deref(), ..h.rows });
                if let Page::Album(a) = p {
                    ui.space(16.);
                    para(ui, &a.copyright);
                    if css::apple() {
                        self.album_shelves(ui, a)
                    }
                }
            }
        }
    }
    /// What a list showed before another order or mood was chosen, how far that has left, and how far
    /// the next has come. Only Liquid Glass has a transition there.
    fn list_turns(&mut self, ctx: &mut Context, sort: PlaylistSortSetting) -> Option<(ListLook, f32, f32)> {
        if css::apple() || css::spotify() || self.v.rendering_old {
            return None;
        }
        let now = (sort, self.v.moods.on.clone());
        if let Some(was) = self.v.list_look.replace(now.clone()).filter(|was| *was != now) {
            (self.v.list_old, self.v.list_at) = (Some(was), ctx.time)
        }
        let old = self.v.list_old.clone()?;
        let (out, inn) = self.swap(ctx, self.v.list_at);
        if inn >= 1. {
            self.v.list_old = None
        }
        Some((old, out, inn))
    }
    fn playlist_sort_control(&mut self, ui: &mut Ui, uri: &str, liked: bool) -> PlaylistSortSetting {
        let current = self.playlist_sort_for(uri, liked);
        let mut choices = if liked { LIKED_SORTS.to_vec() } else { PLAYLIST_SORTS.to_vec() };
        if !choices.contains(&current.key) {
            // Chosen in the Apple Music version, which has more of them.
            choices.push(current.key)
        }
        let labels: Vec<&str> = choices.iter().map(|k| playlist_sort_label(*k, liked)).collect();
        let mut idx = choices.iter().position(|k| *k == current.key).unwrap_or(0);
        let combo = self.order_place(ui, 38., labels[idx]);
        if css::spotify() && self.mixes(uri) {
            let r = ui.interact(ui.make_id(("mixed-sort", uri)), combo, Sense::Hover);
            text(ui, sub(combo, 12., 0., combo.width() - 36., combo.height()), tr("Custom order"), 14., Weight::Medium, MUTED);
            ui.painter().icon(vec2(combo.right() - 12., combo.center().y), 16., Icon::Sliders, MUTED);
            if r.hovered {
                ui.ctx.cursor = rust_glass::context::Cursor::NotAllowed;
                tooltip(ui.ctx, r.id, combo, tr("Turn off mix to change your sort order"));
            }
            return current;
        }
        let picked = ui.in_rect(("playlist-sort", uri), combo, |ui| {
            ComboBox::new(&mut idx, &labels)
                .width(combo.width())
                .show(ui)
        });
        let mut next = current;
        if picked {
            if let Some(key) = choices.get(idx).copied() {
                next = PlaylistSortSetting::new(key);
            }
        }
        if next.key != PlaylistSort::Custom {
            let dir = sub(combo, combo.width() + 6., 1., 32., 32.);
            let label = if next.desc { tr("Descending") } else { tr("Ascending") };
            if icon(
                ui,
                ("playlist-sort-dir", uri),
                dir,
                if next.desc { Icon::ArrowDown } else { Icon::ArrowUp },
                label,
                false,
            ) {
                next.desc = !next.desc;
            }
        }
        if next != current {
            self.extra.playlist_sort.insert(uri.to_string(), next);
            self.save();
        }
        next
    }
    /// Oldest or newest episode first, in the same place as a playlist's order.
    fn episode_sort_control(&mut self, ui: &mut Ui, uri: &str) {
        let current = self.episode_sort_for(uri);
        let choices = EpisodeSort::ALL;
        let labels: Vec<&str> = choices.iter().map(|k| k.label()).collect();
        let mut idx = choices.iter().position(|k| *k == current).unwrap_or(0);
        let combo = self.order_place(ui, 0., labels[idx]);
        let picked = ui.in_rect(("episode-sort", uri), combo, |ui| {
            ComboBox::new(&mut idx, &labels)
                .width(combo.width())
                .show(ui)
        });
        if picked {
            if let Some(&next) = choices.get(idx) {
                if next != current {
                    self.set_episode_sort(uri, next);
                }
            }
        }
    }
    /// One song makes a short page, so it is shown among the rest of its album.
    fn song(&mut self, ui: &mut Ui, t: &Track, alone: Rows) {
        let album = t.album.as_ref().filter(|a| a.uri.starts_with("spotify:album:")).map(|a| Route::item(&a.uri));
        if let Some(r) = &album {
            self.ensure(r)
        }
        match album.as_ref().and_then(|r| self.pages.get(r).cloned()).as_deref() {
            Some(Page::Album(a)) if a.tracks.len() > 1 => {
                section_title(ui, &tf("From {title}", &[("title", &a.title)]));
                let order = self.album_order(a);
                self.rows(ui, Rows { name: &a.title, uri: &a.uri, tracks: &a.tracks, order: order.as_deref(), own: None, added_by: None, limit: usize::MAX, art: false })
            }
            _ => {
                // Wait for the album page instead of briefly flashing the
                // single-track fallback (with cover) before the album rows.
                if album
                    .as_ref()
                    .is_some_and(|r| !self.pages.contains_key(r) && !self.errors.contains_key(r))
                {
                    return;
                }
                self.rows(ui, alone)
            }
        }
    }
    /// Where the cover of a page head is while the page is not scrolled.
    pub fn hero_slot(body: Rect, inset: f32) -> Rect {
        if css::apple() {
            return apple::hero_slot(body, inset);
        }
        Self::hero_slot_in(body, inset, css::spotify())
    }
    fn hero_slot_in(body: Rect, inset: f32, spotify_skin: bool) -> Rect {
        if spotify_skin {
            // The Spotify page is a column centered in its panel.
            let column = spotify::page_column(body.width()).min(body.width());
            let indent = ((body.width() - column) * 0.5).max(0.);
            let z = spotify::head_cover(column);
            return rect(body.left() + indent, body.top() + inset, z, z);
        }
        let w = body.width().min(PAGE);
        let z = if w < TIGHT { TIGHT_HEAD } else { HEAD };
        rect(body.left(), body.top() + inset, z, z)
    }
    /// The cover of a page head, unless it is still on its way from the card that opened the page.
    pub fn hero_cover(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, round: bool, fallback: Icon) {
        if !self.v.rendering_old {
            self.v.hero_current = Some((self.route.clone(), a));
            if let Some(b) = self.v.morph_back.as_mut().filter(|b| b.dest == self.route && b.hero.is_none()) {
                b.hero = Some(a)
            }
        }
        if self.morph_hides_hero(ui.ctx.time) {
            // On its way already, so that it is there when the cover lands.
            self.art.picture(ui.ctx, &self.jobs, art, a.width().max(a.height()), self.extra.artwork);
            return;
        }
        let stand = self.v.hero_stand.as_ref().filter(|s| s.0 == self.route && !self.v.rendering_old).map(|s| (s.1, s.2));
        self.cover_over(ui, a, art, round, fallback, stand);
        // Pressed it opens large, as in Spotify. A listener has no cover.
        if !round && !self.v.rendering_old && hit(ui, "hero-cover", a, tr("Open cover")).0.clicked() {
            self.open_cover(ui.ctx, art, fallback)
        }
    }
    /// Cover, name, facts and actions within the height of the cover.
    fn head(&mut self, ui: &mut Ui, h: &Head, order: Option<&[usize]>) {
        if css::spotify() {
            return self.spotify_head(ui, h, order);
        }
        if css::apple() {
            return self.head_apple(ui, h, order);
        }
        let tight = ui.available_width() < TIGHT;
        let (z, gap, size, line) = if tight { (TIGHT_HEAD, 16., 22., 28.) } else { (HEAD, 24., 30., 40.) };
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 0., 0., z, z), h.art, h.round, if h.liked { Icon::Heart } else { Icon::Music });
        let b = Rect { min: vec2(a.left() + z + gap, a.top()), max: a.max };
        let w = b.width();
        self.head_title(ui, sub(b, 0., 0., w, line), h.title, size, h.verified);
        let mut y = line;
        if !h.artists.is_empty() {
            let t = Track { artists: h.artists.to_vec(), ..Default::default() };
            self.artist_line(ui, ui.make_id("by"), sub(b, 0., y, w, 20.), &t, 14.);
            y += 20.;
        }
        let mut x = self.owner_links(ui, sub(b, 0., y, w, 20.), h, 14., Weight::Regular, MUTED);
        if x > 0. && !h.facts.is_empty() {
            text(ui, sub(b, x, y, w - x, 20.), ", ", 14., Weight::Regular, MUTED);
            x += ui.ctx.measure(", ", 14., Weight::Regular).x;
        }
        text(ui, sub(b, x, y, w - x, 20.), &h.facts.join(", "), 14., Weight::Regular, MUTED);
        let a = sub(b, 0., z - 44., w, 44.);
        let end = self.actions(ui, a, h, order);
        self.v.head_actions = Rect { min: a.min + vec2(end + 8., 0.), max: a.max };
    }
    /// The owner or the members of a playlist as links to their profiles. Returns how far they
    /// reached in `a`.
    pub(crate) fn owner_links(&mut self, ui: &mut Ui, a: Rect, h: &Head, size: f32, weight: Weight, color: Color) -> f32 {
        if h.members.len() > 1 {
            let names: Vec<(&str, &str)> = h
                .members
                .iter()
                .map(|m| (library::member_name(m), m.username.as_str()))
                .filter(|(name, id)| !name.is_empty() && (!id.is_empty() || *name == "You"))
                .collect();
            let sep = ", ";
            let sep_w = ui.ctx.measure(sep, size, weight).x;
            let mut x = 0.;
            let mut go = None;
            for (n, (name, id)) in names.iter().enumerate() {
                let sw = if n > 0 { sep_w } else { 0. };
                let w = ui.ctx.measure(name, size, weight).x;
                if x + sw + w > a.width() && n > 0 {
                    break;
                }
                if n > 0 {
                    text(ui, sub(a, x, 0., sw + 1., a.height()), sep, size, weight, color);
                    x += sw;
                }
                let (open, _) = link_text_ex(ui, ("member", n, id), sub(a, x, 0., w.min((a.width() - x).max(0.)) + 1., a.height()), name, size, weight, color);
                if open && !id.is_empty() {
                    go = Some((*id).to_string())
                }
                x += w;
            }
            if let Some(id) = go {
                self.go(Route::User(format!("spotify:user:{id}")));
            }
            return x.min(a.width());
        }
        if h.owner.is_empty() {
            return 0.;
        }
        let x = ui.ctx.measure(h.owner, size, weight).x.min(a.width());
        if link_text_ex(ui, "owner", sub(a, 0., 0., x + 1., a.height()), h.owner, size, weight, color).0 {
            self.go(Route::User(format!("spotify:user:{}", h.owner_id)))
        }
        x
    }
    /// The head of a page without songs: a cover and a name, in one of two `sizes`. Returns what is
    /// next to the cover, its height, and where the lines under the name begin.
    fn small_head(&mut self, ui: &mut Ui, cover: (&ImageSet, bool, Icon), kind: &str, title: &str, sizes: (f32, f32)) -> (Rect, f32, f32) {
        if css::spotify() {
            let below = 92.;
            return (self.poster(ui, cover, kind, title, None, below), below, 0.);
        }
        let tight = ui.available_width() < TIGHT;
        let (z, gap, size, line) = if tight { (TIGHT_HEAD, 16., sizes.1, 28.) } else { (HEAD, 24., sizes.0, 40.) };
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 0., 0., z, z), cover.0, cover.1, cover.2);
        let b = Rect { min: vec2(a.left() + z + gap, a.top()), max: a.max };
        self.head_title(ui, sub(b, 0., 0., b.width(), line), title, size, false);
        (b, z, line)
    }
    fn head_title(&mut self, ui: &mut Ui, a: Rect, title: &str, size: f32, verified: bool) {
        let name = sub(a, 0., 0., a.width() - if verified { 32. } else { 0. }, a.height());
        mark_heading(ui, name, title);
        text(ui, name, title, size, Weight::Bold, WHITE);
        let full = ui.ctx.measure(title, size, Weight::Bold).x;
        if verified {
            verified_badge(ui, vec2(a.left() + full.min(name.width()) + 18., a.center().y + 1.), size * 0.74)
        }
        if full > name.width() {
            let r = ui.interact(ui.make_id("name"), name, Sense::Hover);
            if r.hovered {
                tooltip(ui.ctx, r.id, name, title)
            }
        }
    }
    /// Play, shuffle, save and more, left-aligned in `a`. Its height is that of the play button.
    /// Returns how much of the line they take.
    pub fn actions(&mut self, ui: &mut Ui, a: Rect, h: &Head, order: Option<&[usize]>) -> f32 {
        let (name, uri, raw) = (h.rows.name, h.rows.uri, h.rows.tracks);
        let ordered: Vec<Track>;
        let ts: &[Track] = if let Some(o) = order {
            ordered = o.iter().filter_map(|&i| raw.get(i).cloned()).collect();
            &ordered
        } else {
            raw
        };
        let on = self.audio.is_context_active(uri);
        let (flat, z) = (css::spotify(), a.height());
        let mid = |x: f32, w: f32, h: f32| sub(a, x, (z - h) * 0.5, w, h);
        // Buttons without words, and the step from one to the next.
        let (side, step) = if flat { (48., 52.) } else { (40., 44.) };
        let mut x = 0.;
        if !ts.is_empty() {
            let pressed = if flat && self.mixes(uri) && !css::see_through() {
                mixer::mix_play(ui, mid(0., z, z), on && self.audio.is_playing(), on && self.audio.audio_loading)
            } else {
                play(ui, "context", mid(0., z, z), on && self.audio.is_playing(), on && self.audio.audio_loading)
            };
            if pressed {
                if on { self.toggle() } else { self.start(name, uri, ts, 0) }
            }
            x = z + if flat { 20. } else { 14. };
            // Episodes have an order, and one song has nothing to shuffle.
            if ts.len() > 1 && !uri.starts_with("spotify:show:") {
                let (i, label) = self.shuffle_look(on);
                if icon(ui, "random", mid(x - 4., side, side), i, label, on && self.audio.shuffle) {
                    if on {
                        self.toggle_shuffle_active()
                    } else if flat && self.mixes(uri) {
                        self.request_mix_action(mixer::MixAction::ShuffleList(name.into(), uri.into(), ts.to_vec(), ui.ctx.frame as usize % ts.len()), ui.ctx);
                    } else {
                        self.player.set_shuffle(true);
                        self.start(name, uri, ts, ui.ctx.frame as usize % ts.len())
                    }
                }
                x += if flat { step } else { 46. }
            }
        }
        if let Some(kind) = h.saves {
            let saved = self.saved(uri);
            let label = match (matches!(kind, LibraryKind::Artist | LibraryKind::Show), saved) {
                (true, true) => tr("Following|done"),
                (true, false) => tr("Follow"),
                (false, true) => tr("Saved"),
                (false, false) => tr("Save"),
            };
            let i = match (flat, saved) {
                (true, true) => Icon::CheckCircle,
                (true, false) => Icon::PlusCircle,
                (false, true) => Icon::Check,
                (false, false) => Icon::Plus,
            };
            // In the smallest window with a side panel the words would push the menu out of the page.
            let save_w = button_width(ui, label, 14., 51., 116.);
            let words = !flat && a.width() >= x + save_w + 48.;
            // People and podcasts are followed, which has a word there too.
            let follow = flat && matches!(kind, LibraryKind::Artist | LibraryKind::Show);
            let mut follow_w = 0.;
            let pressed = if follow {
                let (w, pressed) = follow_button(ui, "save", a.min + vec2(x + 4., z * 0.5), false, saved);
                follow_w = w;
                pressed
            } else if words {
                pill(ui, "save", mid(x, save_w, 36.), label, Some(i), saved)
            } else {
                icon(ui, "save", mid(x, side, side), i, label, saved)
            };
            if pressed {
                let item = LibraryItem { name: name.into(), uri: uri.into(), kind, art: h.art.clone(), ..Default::default() };
                self.change(ui.ctx, Change::Save(item, !saved))
            }
            x += if follow { follow_w + 16. } else if words { save_w + 8. } else { step };
        }
        if let Some(uri) = h.download {
            let uri = canonical_uri(uri);
            let state = match self.download.as_ref().filter(|d| d.uri == uri) {
                Some(d) => DownloadButton::Active {
                    done: d.done,
                    total: d.total,
                    canceling: d.canceling,
                },
                None if self.is_downloaded(&uri) => DownloadButton::Done,
                None => DownloadButton::Idle,
            };
            let kind = match state {
                DownloadButton::Active { .. } => 1u8,
                DownloadButton::Done => 2,
                DownloadButton::Idle => 0,
            };
            let icon_only = a.width() >= x + 44. + 40. + 4.;
            if icon_only {
                // Slightly larger in Liquid Glass so it sits evenly beside the other actions.
                let dl = if flat { side } else { side + 4. };
                let pressed = download_button(ui, "download", mid(x - (dl - side) * 0.5, dl, dl), state);
                if pressed {
                    match kind {
                        1 => self.cancel_download(ui.ctx, &uri),
                        2 => self.remove_download(ui.ctx, &uri),
                        _ => self.start_download(ui.ctx, &uri),
                    }
                }
                x += if flat { step } else { side + 8. };
            }
        }
        if icon(ui, "more", mid(x, side, side), Icon::Ellipsis, tr("More options"), false) {
            self.popup(ui.ctx, Menu::Details(uri.into(), name.into(), h.own))
        }
        x + side
    }
    /// Where the choice of an order goes: to the end of the line of buttons above, `spare` before
    /// its edge, or to a line of its own if the buttons leave no room. `label` is the present one: a
    /// [`ComboBox`] gets wider for it, and would lie on what is behind it.
    fn order_place(&mut self, ui: &mut Ui, spare: f32, label: &str) -> Rect {
        let need = (ui.ctx.measure(label, ui.ctx.theme.body_size, Weight::Semibold).x + 48.).ceil();
        let (flat, free) = (css::spotify(), self.v.head_actions);
        let w = need.max(176.);
        if flat && free.width() >= w + spare {
            return sub(free, free.width() - w - spare, 11., w, 34.);
        }
        let a = row(ui, if flat { 46. } else { 38. });
        self.v.head_actions = a;
        sub(a, 0., 2., if flat { w } else { (a.width() * 0.4).clamp(150., 240.).max(need) }, 34.)
    }
    /// Running text cut to a few lines, with a way to read the rest.
    pub fn blurb(&mut self, ui: &mut Ui, key: &str, s: &str, lines: usize) {
        let w = ui.available_width().min(680.);
        let open = self.v.opened.contains(key);
        let short = clamp(ui, s, 13.5, Weight::Regular, w, lines);
        let whole = ui.layout_text(s, &TextStyle::new(13.5).wrap(w));
        let l = if open { whole.clone() } else { short.clone() };
        let a = row(ui, l.size.y);
        ui.painter().text(a.min, &l, MUTED);
        if whole.size.y > short.size.y + 1. {
            let a = row(ui, 24.);
            if link_text_ex(ui, ("read", key), a, if open { tr("Show less") } else { tr("Show more") }, 13., Weight::Semibold, WHITE).0 && !self.v.opened.remove(key) {
                self.v.opened.insert(key.into());
            }
        }
    }
    /// The first rows, and the rest in place when asked for.
    fn some_rows(&mut self, ui: &mut Ui, list: Rows, few: usize) {
        let (all, key) = (list.tracks.len(), format!("{:?}", self.route));
        let open = self.v.opened.contains(&key);
        let art = ui.available_width() >= TIGHT;
        self.rows(ui, Rows { limit: if open { usize::MAX } else { few }, art, ..list });
        if all > few {
            ui.space(8.);
            let label = if open {
                tr("Show fewer").to_string()
            } else {
                tf("Show all {count} songs", &[("count", &all.to_string())])
            };
            let w = ui.ctx.measure(&label, 13., Weight::Semibold).x + 28.;
            let a = row(ui, 32.);
            if chip(ui, ("all", &key), sub(a, 0., 0., w, 32.), &label, 13., false) && !self.v.opened.remove(&key) {
                self.v.opened.insert(key);
            }
        }
    }
    fn episodes(&mut self, ui: &mut Ui, s: &ShowPage, tracks: &[Track]) {
        section_title(ui, if s.show.is_audiobook { tr("Chapters") } else { tr("Episodes") });
        ui.space(4.);
        if s.episodes.is_empty() {
            state(ui, Icon::Mic, tr("Nothing here yet"), tr("New episodes show up on this page"), None);
        }
        let find = if css::apple() { self.v.apple.find.trim().to_lowercase() } else { String::new() };
        let fits = |e: &podcast::Episode| e.name.to_lowercase().contains(&find);
        if !find.is_empty() && !s.episodes.iter().any(fits) {
            state(ui, Icon::Search, tr("No results"), "", None);
        }
        for (i, (e, t)) in s.episodes.iter().zip(tracks).enumerate().filter(|(_, (e, _))| fits(e)) {
            if css::apple() {
                self.episode_row(ui, s, tracks, i);
                continue;
            }
            let b = sub(row(ui, 68.), 0., 0., ui.available_width(), 66.);
            if !ui.clip.intersects(&b) {
                continue;
            }
            self.v.right_targets.push((b, Menu::track(t.clone(), None)));
            let (r, _) = hit(ui, ("episode", &e.uri), b, &e.name);
            let on = self.current(&e.uri);
            let h = ui.ctx.animate_bool(r.id.with("inside"), r.hovered || self.over(ui, b), Tuning::SNAP);
            ui.painter().fill(b, 12., Color::white(0.075 * h).lerp(accent_color().fade(0.13), on as u8 as f32));
            self.cover(ui, sub(b, 8., 7., 52., 52.), &e.art, false, Icon::Mic);
            let w = b.width() - 76. - 64.;
            text(ui, sub(b, 76., 12., w, 22.), &e.name, 15., Weight::Semibold, if on { accent_color() } else { WHITE });
            text(ui, sub(b, 76., 35., w, 20.), &self.episode_facts(e), 13., Weight::Regular, MUTED);
            let old = ui.opacity;
            if !on {
                ui.opacity *= h
            }
            let pressed = play(ui, ("play", i), sub(b, b.width() - 52., 14., 38., 38.), self.playing(&e.uri), on && self.audio.audio_loading);
            ui.opacity = old;
            if pressed {
                self.play_index(&s.show.name, &s.show.uri, tracks, i, ui.ctx.time)
            } else if r.clicked() {
                self.open(ui.ctx, &e.uri)
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::track(t.clone(), None))
            }
        }
        self.episode_paging(ui, s, 40)
    }
    /// The page that is being drawn, which can be the one that is left.
    fn drawn_route(&self) -> Route {
        self.v.prev_route.clone().filter(|_| self.v.rendering_old).unwrap_or_else(|| self.route.clone())
    }
    /// Whether another part of the same list takes the place of what is seen.
    pub fn turns_page(&self) -> bool {
        match (&self.v.prev_route, &self.route) {
            (Some(Route::Item(a, _)), Route::Item(b, _)) => a == b,
            (Some(Route::Recents(_)), Route::Recents(_)) => true,
            _ => false,
        }
    }
    /// Next to the buttons at the end of a list, while they wait for what comes next.
    fn paging_waits(&mut self, ui: &mut Ui, a: Rect, x: f32) {
        if self.v.rendering_old && self.turns_page() && self.loading.contains_key(&self.route) {
            sized_spinner(ui, vec2(a.left() + x + 14., a.center().y), 0.8, 8.)
        }
    }
    /// Podcasts start with the oldest episode. Their route offset counts from
    /// there, so "newer" is the way forward and "older" is the way back.
    fn episode_paging(&mut self, ui: &mut Ui, s: &ShowPage, size: u64) {
        if !s.show.is_podcast || self.episode_sort_for(&s.show.uri) == EpisodeSort::Newest {
            return self.paging(ui, s.next_offset, size);
        }
        let Route::Item(uri, at) = self.drawn_route() else {
            return;
        };
        let older = (at > 0).then(|| at.saturating_sub(size));
        let newer = s.next_offset.filter(|n| *n > at);
        if older.is_none() && newer.is_none() {
            return;
        }
        ui.space(24.);
        let a = row(ui, 32.);
        let mut x = 0.;
        if let Some(n) = older {
            if chip(ui, "older", sub(a, x, 0., 88., 32.), tr("Older"), 13., false) {
                self.go(Route::Item(uri.clone(), n));
            }
            x += 96.;
        }
        if let Some(n) = newer {
            if chip(ui, "newer", sub(a, x, 0., 88., 32.), tr("Newer"), 13., false) {
                self.go(Route::Item(uri, n));
            }
            x += 96.;
        }
        self.paging_waits(ui, a, x)
    }
    pub fn episode_facts(&self, e: &podcast::Episode) -> String {
        let video = if e.is_video { tr("plays as audio") } else { "" };
        [day(&e.release_date, true), self.episode_left(e).0, video.into()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
    }
    fn episode(&mut self, ui: &mut Ui, e: &podcast::Episode) {
        ui.spacing = 0.;
        if css::apple() {
            return self.episode_apple(ui, e);
        }
        let title = if e.name.is_empty() { tr("Untitled") } else { &e.name };
        let (b, z, line) = self.small_head(ui, (&e.art, false, Icon::Mic), tr("Episode"), title, (26., 20.));
        let w = b.width();
        let quiet = if css::spotify() { WHITE } else { MUTED };
        if link_text_ex(ui, "show", sub(b, 0., line, w, 20.), &e.show_name, 14., Weight::Regular, quiet).0 {
            self.open(ui.ctx, &e.show_uri)
        }
        text(ui, sub(b, 0., line + 20., w, 20.), &self.episode_facts(e), 14., Weight::Regular, quiet);
        let t = e.as_track();
        let c = sub(b, 0., z - 44., w, 44.);
        let on = self.current(&e.uri);
        if play(ui, "play", sub(c, 0., 0., 44., 44.), self.playing(&e.uri), on && self.audio.audio_loading) {
            if on { self.toggle() } else { self.single(&t) }
        }
        let queue = button_width(ui, tr("Add to queue"), 14., 51., 134.).min(c.width() - 142.);
        if pill(ui, "queue", sub(c, 58., 4., queue, 36.), tr("Add to queue"), Some(Icon::Queue), false) {
            self.queue_track_active(&t, false);
            ui.ctx.toast(Some(Icon::Check), tr("Added to queue"))
        }
        self.heart(ui, "like", sub(c, queue + 64., 4., 36., 36.), &t, 1.);
        if icon(ui, "more", sub(c, queue + 102., 2., 40., 40.), Icon::Ellipsis, tr("More options"), false) {
            self.popup(ui.ctx, Menu::track(t, None))
        }
        ui.space(20.);
        if !e.playable {
            para(ui, tr("This title may need a separate purchase or subscription."));
            ui.space(12.);
        }
        para(ui, &strip_html(&e.description))
    }
    /// Newer and older pages of a list that comes in pieces of `size`.
    fn paging(&mut self, ui: &mut Ui, next: Option<u64>, size: u64) {
        let (at, route): (u64, Box<dyn Fn(u64) -> Route>) = match self.drawn_route() {
            Route::Item(u, n) => (n, Box::new(move |i| Route::Item(u.clone(), i))),
            Route::Recents(n) => (n, Box::new(Route::Recents)),
            _ => return,
        };
        let older = next.filter(|n| *n > at);
        if at == 0 && older.is_none() {
            return;
        }
        ui.space(24.);
        let a = row(ui, 32.);
        let newer = button_width(ui, tr("Newer"), 13., 28., 88.);
        let mut x = 0.;
        if at > 0 {
            if chip(ui, "newer", sub(a, 0., 0., newer, 32.), tr("Newer"), 13., false) {
                self.go(route(at.saturating_sub(size)))
            }
            x += newer + 8.
        }
        if let Some(n) = older {
            let older = button_width(ui, tr("Older"), 13., 28., 88.);
            if chip(ui, "older", sub(a, x, 0., older, 32.), tr("Older"), 13., false) {
                self.go(route(n))
            }
            x += older + 8.
        }
        self.paging_waits(ui, a, x)
    }

    // ----- home, recents, people -----

    fn home(&mut self, ui: &mut Ui, route: &Route, id: &str, p: Option<&Page>) {
        if css::apple() {
            return self.home_apple(ui, route, p);
        }
        if id == WHATS_NEW {
            return self.new_releases_page(ui, route, p);
        }
        let h = match p {
            Some(Page::Home(h)) => Some(h),
            _ => None,
        };
        if let Some(h) = h.filter(|h| !h.chips.is_empty()) {
            self.v.chips = h.chips.clone();
        }
        ui.spacing = 0.;
        let mut chips: Vec<_> = self.v.chips.iter().map(|c| (c.id.clone(), tr(&c.label).to_string())).collect();
        if !chips.iter().any(|c| c.0.is_empty()) {
            chips.insert(0, (String::new(), tr("All").into()))
        }
        let labels: Vec<_> = chips.iter().map(|c| c.1.as_str()).collect();
        let active = chips.iter().position(|c| c.0 == id).unwrap_or(0);
        let picked = self.choices(ui, "facets", &labels, active);
        ui.space(16.);
        self.home_cards(ui, route, h);
        if let Some(n) = picked {
            if let Some(h) = h {
                self.v.home_prev = Some(h.clone());
                self.v.home_dir = if n >= active { 1. } else { -1. };
                self.v.home_at = ui.ctx.time;
            }
            // Only the cards below slide: the facet buttons stay still.
            self.v.next_transition = Some(Transition::None);
            self.go(Route::Home(chips[n].0.clone()));
        }
    }
    fn home_cards(&mut self, ui: &mut Ui, route: &Route, h: Option<&HomeData>) {
        let w = ui.available_width();
        let top = ui.next_pos().y;
        let Some(h) = h else {
            if let Some(prev) = self.v.home_prev.clone() {
                // The cards leave at once, and the next ones come in when they are there.
                let (out, _) = self.swap(ui.ctx, self.v.home_at);
                if out < 1. {
                    let entered = std::mem::replace(&mut self.v.entered, f64::NEG_INFINITY);
                    self.home_layer(ui, &prev, vec2(-self.v.home_dir * 8. * out, 0.), 1. - out, top, w, 0);
                    self.v.entered = entered
                }
                self.v.home_at = self.v.home_at.max(ui.ctx.time - SWAP * LEFT);
            }
            return self.pending(ui, route);
        };
        if h.sections.is_empty() {
            self.v.home_prev = None;
            state(ui, Icon::Music, tr("Nothing in this category yet"), tr("Choose another one above"), None);
            return;
        }
        let switching = self.v.home_prev.is_some();
        let dir = if self.v.home_dir == 0. { 1. } else { self.v.home_dir };
        // The new body slides in from the side the chosen button points at.
        let (out, inn) = if switching { self.swap(ui.ctx, self.v.home_at) } else { (1., 1.) };
        let (old_dx, new_dx) = (-dir * 8. * out, dir * 16. * (1. - inn));
        let (old_alpha, new_alpha) = (1. - out, inn);
        let entered = self.v.entered;
        if switching {
            self.v.entered = f64::NEG_INFINITY;
        }
        let mut old_h = 0.;
        if old_alpha > 0.001 {
            if let Some(prev) = self.v.home_prev.clone() {
                old_h = self.home_layer(ui, &prev, vec2(old_dx, 0.), old_alpha, top, w, 0);
            }
        }
        let new_h = self.home_layer(ui, h, vec2(new_dx, 0.), new_alpha, top, w, 1);
        self.v.entered = entered;
        ui.allocate(vec2(w, new_h.max(old_h)));
        if inn >= 1. {
            self.v.home_prev = None;
        }
    }
    fn home_body(&mut self, ui: &mut Ui, h: &HomeData) {
        let Some(first) = h.sections.first() else {
            return;
        };
        let cols = columns(ui);
        for (i, b) in cells(ui, first.cards.len(), cols, vec2(12., 8.), ENTRY) {
            let c = &first.cards[i];
            self.entry(ui, i, b, c, self.audio.is_context_active(&c.uri))
        }
        for s in &h.sections[1..] {
            self.home_strip(ui, &s.title, &s.cards, Route::whole(s).map(|r| (r, s.total)));
        }
    }
    /// A Home facet's cards below the fixed line of buttons, moved and faded while switching.
    fn home_layer(
        &mut self,
        ui: &mut Ui,
        h: &HomeData,
        off: Vec2,
        alpha: f32,
        top: f32,
        w: f32,
        tag: u8,
    ) -> f32 {
        let (layer, id, clip, mask, opacity, surface) =
            (ui.layer, ui.id, ui.clip, ui.mask, ui.opacity, ui.surface);
        let mut dui = Ui::new(
            ui.ctx,
            layer,
            id.with(("home-layer", tag)),
            rect(ui.max_rect.min.x + off.x, top + off.y, w, 6000.),
        );
        dui.clip = clip;
        dui.mask = mask;
        dui.surface = surface;
        dui.spacing = 0.;
        dui.enabled = ui.enabled && tag == 1;
        // A page that goes is switched off as a whole, and its opacity makes up for that already.
        dui.opacity = opacity * alpha / if dui.enabled || !ui.enabled { 1. } else { OFF };
        self.home_body(&mut dui, h);
        dui.used().height()
    }
    /// Asks for the chips above the liked songs, on a visit when those that are there are old, and for the
    /// tags of songs that have none yet.
    pub fn want_moods(&mut self, songs: &[Track]) {
        if songs.is_empty() || self.v.moods.asked.replace(songs.len()) == Some(songs.len()) {
            return;
        }
        let missing = songs.iter().filter(|t| t.uri.starts_with("spotify:track:") && !self.v.moods.tags.contains_key(&t.uri));
        let missing: Vec<String> = missing.map(|t| t.uri.clone()).collect();
        let old = self.v.moods.since.is_none_or(|t| t.elapsed() > MOODS_LAST);
        if old || !missing.is_empty() {
            self.jobs.moods(old, missing)
        }
    }
    /// Those songs of `order` that the pressed chip looks for, or all of them.
    pub fn in_mood(&self, songs: &[Track], order: Vec<usize>) -> Vec<usize> {
        self.of_mood(songs, order, self.v.moods.on.as_ref())
    }
    fn of_mood(&self, songs: &[Track], mut order: Vec<usize>, on: Option<&String>) -> Vec<usize> {
        let m = &self.v.moods;
        if let Some(mood) = m.chips.iter().find(|c| on == Some(&c.query)) {
            let wanted = mood.wanted();
            order.retain(|i| songs.get(*i).and_then(|t| m.tags.get(&t.uri)).is_some_and(|tags| wanted.fits(tags)))
        }
        order
    }
    /// The moods and genres of the liked songs in one line, which is scrolled to the side. A chip shows
    /// only its songs, and pressed again all of them.
    pub fn mood_chips(&mut self, ui: &mut Ui) {
        const HIGH: f32 = 32.;
        const GAP: f32 = 8.;
        const BUTTON: f32 = 30.;
        // They arrive after the songs, which go down for them.
        let id = ui.make_id("moods-here");
        let here = ui.ctx.animate_bool(id, !self.v.moods.chips.is_empty(), motion::tune(Move::Panel, Tuning::SNAP)).clamp(0., 1.);
        if here < 0.01 {
            return;
        }
        // In Liquid Glass they are glass as the order above them, and stand apart from it.
        let glass = !css::apple() && !css::spotify();
        let (above, below) = if glass { (12., 8.) } else { (0., 14.) };
        let line = row(ui, (above + HIGH + below) * here);
        let a = sub(line, 0., above * here, line.width(), HIGH);
        if !a.intersects(&ui.clip) {
            return;
        }
        let widths: Vec<f32> = self.v.moods.chips.iter().map(|c| ui.ctx.measure(&c.title, 13.5, Weight::Semibold).x + 28.).collect();
        let max = (widths.iter().sum::<f32>() + GAP * widths.len().saturating_sub(1) as f32 - a.width()).max(0.);
        let old = ui.opacity;
        ui.opacity = old * here;
        ui.in_rect("moods", a, |ui| {
            let x = scroll_offset(ui, "strip").x;
            let (left, right) = (x > 1., x < max - 1.);
            // Below the buttons they are not to be seen.
            let fade = |there: bool| if there && !glass { BUTTON + 26. } else { 0. };
            let (near, mask) = ([x, max - x].map(|o| (o / 24.).clamp(0., 1.)), ui.mask);
            if glass {
                let free = near.map(|k| (BUTTON + 3.) * k);
                let seen = rect(a.left() + free[0], a.top() - 30., a.width() - free[0] - free[1], HIGH + 60.);
                ui.mask = ui.painter().add_mask(seen, 0., false, rust_glass::paint::Feather { left: 24. * near[0], right: 24. * near[1], ..Default::default() })
            }
            let mut pressed = None;
            ScrollArea::horizontal().id("strip").speed(motion::speed(Move::Shelves)).height(HIGH).fade_sides(fade(left), fade(right)).show(ui, |ui| {
                ui.spacing = 0.;
                let area = ui.allocate(vec2(max + a.width(), HIGH));
                let mut at = 0.;
                if glass {
                    let chips = &self.v.moods.chips;
                    let mut items = Vec::with_capacity(chips.len());
                    for (c, w) in chips.iter().zip(&widths) {
                        items.push((sub(area, at, 0., *w, HIGH), c.title.as_str()));
                        at += w + GAP
                    }
                    let on = chips.iter().position(|c| self.v.moods.on.as_ref() == Some(&c.query));
                    pressed = choose(ui, Choices::Buttons, &items, 13.5, on).map(|n| chips[n].query.clone());
                    return;
                }
                for (n, (c, w)) in self.v.moods.chips.iter().zip(&widths).enumerate() {
                    let b = sub(area, at, 0., *w, HIGH);
                    if b.intersects(&ui.clip) && chip_on(ui, ("mood", n), b, &c.title, 13.5, self.v.moods.on.as_ref() == Some(&c.query), css::active().tag_bg) {
                        pressed = Some(c.query.clone())
                    }
                    at += w + GAP
                }
            });
            ui.mask = mask;
            if let Some(query) = pressed {
                self.v.moods.on = Some(query).filter(|q| self.v.moods.on.as_ref() != Some(q));
                self.v.apple.line = None
            }
            let page = (a.width() - 2. * (BUTTON + 26.)).max(120.);
            for (_, key, label, i, mid, to) in [
                (left, "moods-prev", "Scroll left", Icon::ChevronLeft, a.left() + BUTTON * 0.5, x - page),
                (right, "moods-next", "Scroll right", Icon::ChevronRight, a.right() - BUTTON * 0.5, x + page),
            ]
            .into_iter()
            .filter(|b| b.0)
            {
                let b = Rect::from_center_size(vec2(mid, a.center().y), Vec2::splat(BUTTON));
                let (r, h) = hit(ui, key, b, tr(label));
                if glass {
                    let full = ui.opacity;
                    ui.opacity *= near[(key == "moods-next") as usize];
                    let (gel, c) = bezel(ui, &r, Tone::Main, 0.);
                    ui.painter().icon(gel.rect.center(), 15. * gel.scale, i, c);
                    ui.opacity = full;
                    if r.clicked() {
                        scroll_to(ui, "strip", vec2(to.clamp(0., max), 0.))
                    }
                    continue;
                }
                let d = press(ui, &r);
                ui.painter().fill(b.shrink(d * 1.2), Corner::Capsule, Color::white(1. - 0.12 * h));
                ui.painter().icon(b.center(), 15., i, Color::BLACK);
                if r.clicked() {
                    scroll_to(ui, "strip", vec2(to.clamp(0., max), 0.))
                }
            }
        });
        ui.opacity = old
    }
    /// A line of choices, one of them taken. Returns another one when it is pressed.
    pub fn choices(&self, ui: &mut Ui, key: &'static str, labels: &[&str], on: usize) -> Option<usize> {
        let widths: Vec<f32> = labels.iter().map(|l| ui.ctx.measure(l, 13.5, Weight::Semibold).x + 28.).collect();
        let at = flow(&widths, 8., ui.available_width());
        let a = row(ui, 32. + 40. * at.last().map_or(0, |p| p.1) as f32);
        let items: Vec<_> = labels.iter().enumerate().map(|(n, l)| (sub(a, at[n].0, at[n].1 as f32 * 40., widths[n], 32.), *l)).collect();
        let twin = self.v.rendering_old && matches!(self.route, Route::Home(_));
        choose(&mut steady(ui, Id::new((key, twin)), a), Choices::Chips, &items, 13.5, Some(on)).filter(|n| *n != on)
    }
    /// What was played, day by day.
    fn recents(&mut self, ui: &mut Ui, from: u64, r: &RecentsPage) {
        ui.spacing = 0.;
        page_title(ui, tr("Recents"));
        if r.items.is_empty() && from == 0 {
            state(ui, Icon::Clock, tr("Nothing played yet"), tr("What you play shows up here"), None);
            return;
        }
        let cols = columns(ui);
        let song = self.audio.now_playing.as_ref().map_or("", |t| &t.uri);
        let now = playing_now(&r.items, song, &self.audio.context_uri);
        let mut before = 0;
        for group in r.items.chunk_by(|a, b| day(&a.added_at, false) == day(&b.added_at, false)) {
            let title = day(&group[0].added_at, false);
            ui.space(20.);
            section_title(ui, if title.is_empty() { tr("Earlier") } else { &title });
            ui.space(8.);
            let w = self.grid_width(ui);
            for (n, b) in self.grid_cells(ui, group.len(), w, cols, vec2(12., 8.), |_| ENTRY) {
                let i = &group[n];
                let round = i.kind == EntityKind::Artist;
                let c = Card { uri: i.uri.clone(), kind: i.kind, title: i.title.clone(), subtitle: i.subtitle.clone(), release_date: String::new(), art: i.art.clone(), color: i.color, round, track: None };
                self.entry(ui, before + n, b, &c, now == Some(before + n))
            }
            before += group.len();
        }
        self.paging(ui, r.next_offset, 50)
    }
    fn user(&mut self, ui: &mut Ui, route: &Route, p: &UserProfileView) {
        if css::spotify() {
            return self.spotify_user(ui, route, p);
        }
        ui.spacing = 0.;
        let name = [&p.display_name, &p.username].into_iter().find(|n| !n.is_empty()).map_or(tr("Listener"), String::as_str);
        let (b, z, line) = self.small_head(ui, (&p.image, true, Icon::User), tr("Profile"), name, (30., 22.));
        let w = b.width();
        let lists = p.total_public_playlists.max(p.public_playlists.len() as u64);
        let people = [i18n::tn("{count} Follower", "{count} Followers", p.followers), i18n::tn("{count} Following|one", "{count} Following", p.following)].join(", ");
        let lists = i18n::tn("{count} Public Playlist", "{count} Public Playlists", lists);
        let facts = format!("{people}, {lists}");
        let mut about: Vec<&str> = [&p.pronouns, &p.location].into_iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
        // What does not fit on the first line goes to the second one.
        let fits = ui.ctx.measure(&facts, 14., Weight::Regular).x <= w;
        if !fits {
            about.insert(0, &lists)
        }
        text_snug(ui, sub(b, 0., line, w, 20.), if fits { &facts } else { &people }, 14., Weight::Regular, MUTED);
        text(ui, sub(b, 0., line + 20., w, 20.), &about.join(", "), 14., Weight::Regular, MUTED);
        let uname = if !p.username.is_empty() {
            p.username.clone()
        } else {
            route.uri().strip_prefix("spotify:user:").unwrap_or(route.uri()).to_string()
        };
        let mut x = 0.;
        if !p.is_current_user {
            x = 138.;
            self.know_person(&uname);
            let on = p.is_following;
            let label = if on { tr("Following|done") } else { tr("Follow") };
            let size = button_width(ui, label, 14., 51., 126.);
            if pill(ui, "follow", sub(b, 0., z - 40., size, 36.), label, Some(if on { Icon::Check } else { Icon::Plus }), false) {
                let uri = match route {
                    Route::User(u) if p.uri.is_empty() => u.clone(),
                    _ => p.uri.clone(),
                };
                self.change(ui.ctx, Change::Follow(uri, !on))
            }
        }
        let more = sub(b, x, z - 40., 36., 36.);
        let open = if css::apple() {
            apple::round(ui, "profile-more", more.center(), 36., Icon::Ellipsis, tr("More options"), false)
        } else {
            icon(ui, "profile-more", more, Icon::Ellipsis, tr("More options"), false)
        };
        if open {
            self.popup(ui.ctx, Menu::Profile { username: uname, own: p.is_current_user })
        }
        let bio = strip_html(&p.bio);
        if !bio.is_empty() {
            ui.space(12.);
            self.blurb(ui, "bio", &bio, 3)
        }
        if !p.top_artists.is_empty() {
            self.shelf_strip_with(
                ui,
                tr("Top artists this month"),
                Some(tr("Only visible to you")),
                &p.top_artists,
            );
        }
        for (label, cards) in [("Public Playlists", &p.public_playlists), ("Recently played artists", &p.recent_artists), ("Followers", &p.followers_list), ("Following", &p.following_list)] {
            if !cards.is_empty() {
                self.shelf_strip_with(ui, tr(label), None, cards);
            }
        }
        if [&p.top_artists, &p.public_playlists, &p.recent_artists, &p.followers_list, &p.following_list].iter().all(|l| l.is_empty()) {
            state(ui, Icon::User, tr("Nothing shared"), tr("This listener has no public playlists"), None);
        }
    }

    fn spotify_user(&mut self, ui: &mut Ui, route: &Route, p: &UserProfileView) {
        ui.spacing = 0.;
        ui.space(6.);
        let name = [&p.display_name, &p.username].into_iter().find(|n| !n.is_empty()).map_or(tr("Listener"), String::as_str);
        // Name bottom sits a little above the avatar bottom, the facts line over its lower edge.
        let about = [&p.pronouns, &p.location].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
        let seal = p.is_verified.then_some(profile_badge as spotify::Badge);
        let b = self.poster(ui, (&p.image, true, Icon::User), tr("Profile"), name, seal, if about.is_empty() { 30. } else { 46. });
        let (w, bottom) = (b.width(), b.bottom());
        let lists = p.total_public_playlists.max(p.public_playlists.len() as u64);
        let uname = if !p.username.is_empty() {
            p.username.clone()
        } else {
            route.uri().strip_prefix("spotify:user:").unwrap_or(route.uri()).to_string()
        };
        enum StatLink {
            Followers,
            Following,
        }
        let mut segs: Vec<(String, Option<StatLink>)> = Vec::new();
        if lists > 0 {
            segs.push((i18n::tn("{count} Public Playlist", "{count} Public Playlists", lists), None));
        }
        if p.followers > 0 {
            let link = (!p.followers_list.is_empty()).then_some(StatLink::Followers);
            segs.push((i18n::tn("{count} Follower", "{count} Followers", p.followers), link));
        }
        if p.following > 0 {
            let link = (!p.following_list.is_empty()).then_some(StatLink::Following);
            segs.push((i18n::tn("{count} Following|one", "{count} Following", p.following), link));
        }
        let sy = bottom - 20.;
        let mut x = b.left();
        let mut open_people: Option<(String, Vec<Card>)> = None;
        for (i, (label, link)) in segs.iter().enumerate() {
            let tw = ui.ctx.measure(label, 12.5, Weight::Regular).x.min((b.right() - x).max(0.));
            let a = rect(x, sy, tw, 20.);
            if let Some(kind) = link {
                let (r, h) = hit(ui, ("profile-stat", i), a, label);
                text(ui, a, label, 12.5, Weight::Regular, muted_color().lerp(text_color(), h));
                if h > 0.01 {
                    let ly = a.center().y + 12.5 * 0.52 + 1.;
                    ui.painter().line(vec2(x, ly), vec2(x + tw, ly), 1.2, WHITE.fade(h));
                }
                if r.clicked() {
                    open_people = Some(match kind {
                        StatLink::Followers => (tr("Followers").to_string(), p.followers_list.clone()),
                        StatLink::Following => (tr("Following").to_string(), p.following_list.clone()),
                    });
                }
            } else {
                text(ui, a, label, 12.5, Weight::Regular, MUTED);
            }
            x += tw;
            if i + 1 < segs.len() {
                let bw = ui.ctx.measure("•", 12.5, Weight::Regular).x;
                x += 6.;
                text(ui, rect(x, sy, bw, 20.), "•", 12.5, Weight::Regular, MUTED);
                x += bw + 6.;
            }
        }
        if let Some((title, cards)) = open_people {
            self.open_cards_page(ui.ctx, &title, None, &cards, None, None);
        }
        if !about.is_empty() {
            text(ui, rect(b.left(), sy - 20., w, 20.), &about, 12.5, Weight::Regular, MUTED);
        }
        // Below the header's sharp edge, the action row sits in the dark page area.
        ui.space(46.);
        let bar = row(ui, 44.);
        if p.is_current_user {
            if icon(
                ui,
                "profile-settings",
                // The drawing, not the space around it, is in line with the picture above.
                sub(bar, -9., 1., 42., 42.),
                Icon::Gear,
                tr("Settings"),
                false,
            ) {
                self.go(Route::Settings)
            }
            if icon(
                ui,
                "profile-more",
                sub(bar, 38., 6., 32., 32.),
                Icon::Ellipsis,
                tr("More options"),
                false,
            ) {
                self.popup(ui.ctx, Menu::Profile { username: uname.clone(), own: true })
            }
        } else {
            self.know_person(&uname);
            let on = p.is_following;
            let (size, pressed) = follow_button(ui, "follow", vec2(bar.left(), bar.center().y), false, on);
            if pressed {
                let uri = match route {
                    Route::User(u) if p.uri.is_empty() => u.clone(),
                    _ => p.uri.clone(),
                };
                self.change(ui.ctx, Change::Follow(uri, !on))
            }
            if icon(
                ui,
                "profile-more",
                sub(bar, size + 18., 6., 32., 32.),
                Icon::Ellipsis,
                tr("More options"),
                false,
            ) {
                self.popup(ui.ctx, Menu::Profile { username: uname, own: false })
            }
        }
        let bio = strip_html(&p.bio);
        if !bio.is_empty() {
            ui.space(12.);
            self.blurb(ui, "bio", &bio, 3)
        }
        if !p.top_artists.is_empty() {
            self.shelf_strip_with(
                ui,
                tr("Top artists this month"),
                Some(tr("Only visible to you")),
                &p.top_artists,
            );
        }
        for (label, cards) in [("Public Playlists", &p.public_playlists), ("Recently played artists", &p.recent_artists), ("Followers", &p.followers_list), ("Following", &p.following_list)] {
            if !cards.is_empty() {
                self.shelf_strip_with(ui, tr(label), None, cards);
            }
        }
        if [&p.top_artists, &p.public_playlists, &p.recent_artists, &p.followers_list, &p.following_list].iter().all(|l| l.is_empty()) {
            state(ui, Icon::User, tr("Nothing shared"), tr("This listener has no public playlists"), None);
        }
    }

    // ----- search -----

    fn browse(&mut self, ui: &mut Ui, cards: &[BrowseCard]) {
        ui.spacing = 0.;
        page_title(ui, tr("Browse"));
        ui.space(12.);
        self.genre_tiles(ui, cards)
    }
    /// The page of a genre, with its sections in the order of Spotify.
    fn genre_page(&mut self, ui: &mut Ui, g: &GenrePage) {
        ui.spacing = 0.;
        page_title(ui, if g.title.is_empty() { tr("Browse") } else { i18n::label(&g.title) });
        if !g.subtitle.is_empty() {
            let a = row(ui, 22.);
            text(ui, a, &g.subtitle, 13., Weight::Regular, MUTED)
        }
        if !g.about.is_empty() {
            ui.space(4.);
            self.blurb(ui, "about", &g.about, 3)
        }
        if g.sections.is_empty() {
            state(ui, Icon::Music, tr("Nothing in this category yet"), "", None);
            return;
        }
        for (n, s) in g.sections.iter().enumerate() {
            if s.related {
                let widths: Vec<f32> = s.tiles.iter().map(|t| ui.ctx.measure(i18n::label(&t.title), 13.5, Weight::Semibold).x + 28.).collect();
                let at = flow(&widths, 8., ui.available_width());
                ui.space(12.);
                let a = row(ui, 32. + 40. * at.last().map_or(0, |p| p.1) as f32);
                for (i, t) in s.tiles.iter().enumerate() {
                    if chip(ui, ("related", n, i), sub(a, at[i].0, at[i].1 as f32 * 40., widths[i], 32.), i18n::label(&t.title), 13.5, false) {
                        self.open_genre(&t.uri, &t.title)
                    }
                }
                continue;
            }
            let shelf = &s.shelf;
            // The page of a single section has its name already.
            let titled = !shelf.title.is_empty() && shelf.title != g.title;
            if !s.tiles.is_empty() || s.whole {
                ui.space(if titled { 22. } else { 12. });
                if titled {
                    let rest = Route::link(&shelf.uri).map(|r| match r {
                        Route::Section(u) => Route::Genre(u),
                        r => r,
                    });
                    match rest.filter(|_| shelf.total > s.tiles.len() + shelf.cards.len()) {
                        Some(rest) => {
                            let a = row(ui, 32.);
                            if self.section_link(ui, ("rest", n), a, &shelf.title, true) {
                                self.go(rest)
                            }
                        }
                        None => section_title(ui, &shelf.title),
                    }
                    ui.space(8.)
                }
            }
            if !s.tiles.is_empty() {
                self.genre_tiles(ui, &s.tiles);
                ui.space(12.)
            }
            if s.whole {
                self.card_grid(ui, &shelf.cards)
            } else {
                let note = Some(shelf.subtitle.as_str()).filter(|s| !s.is_empty());
                let all = shelf.uri.starts_with("spotify:section:").then(|| (Route::Genre(shelf.uri.clone()), shelf.total));
                self.shelf_strip_to(ui, &shelf.title, note, &shelf.cards, self.look.card, all);
            }
        }
        ui.space(28.)
    }
    /// Opens the page of a genre or a topic. What has none is searched for.
    pub fn open_genre(&mut self, uri: &str, name: &str) {
        self.go(Route::link(uri).unwrap_or_else(|| Route::Search(name.into())))
    }
    fn genre_tiles(&mut self, ui: &mut Ui, cards: &[BrowseCard]) {
        if css::apple() {
            return self.genre_tiles_apple(ui, cards);
        }
        let cols = (ui.available_width() / 236.).floor().max(2.) as usize;
        for (i, b) in cells(ui, cards.len(), cols, vec2(12., 12.), 96.) {
            let c = &cards[i];
            let title = i18n::label(&c.title);
            let (r, h) = hit(ui, (&c.uri, &c.title), b, title);
            let col = Color::hex(c.color);
            let flat = css::spotify();
            let to = if flat { col } else { col.lerp(INK, 0.6) };
            ui.painter().gradient(b, if flat { 8. } else { 18. }, col.lerp(WHITE, 0.10 * h), to, vec2(0.6, 1.));
            self.cover(ui, sub(b, b.width() - 80., 16., 64., 64.), &c.art, false, Icon::Music);
            text(ui, sub(b, 16., 12., b.width() - 108., 28.), title, 17., Weight::Bold, WHITE);
            if r.clicked() {
                self.open_genre(&c.uri, &c.title)
            }
        }
    }
    /// The title at the top and the cover in the lower right corner, as in Spotify. The cover is in the same
    /// place on every tile, and the title goes around it.
    fn genre_tiles_apple(&mut self, ui: &mut Ui, cards: &[BrowseCard]) {
        let (cells, end) = self.genre_cells(ui, cards.len());
        let end = GenreTile::new(end);
        for (i, b) in cells {
            let c = &cards[i];
            let title = i18n::label(&c.title);
            let (r, h) = hit(ui, (&c.uri, &c.title), b, title);
            let mut col = Color::hex(c.color);
            if !self.v.apple.bright && col.luma() < 0.2 {
                // Black tiles would not be seen on the page.
                col = col.lerp(Color::WHITE, 0.07)
            }
            let tile = GenreTile::new(b.size());
            on_color(ui, |ui| {
                ui.painter().fill(b, 10., col.lerp(Color::WHITE, 0.10 * h));
                self.cover_turned(ui, tile.cover().translate(b.min), (b, 10.), &c.art, GenreTile::TURN.to_radians());
                // Broken as it stays when the sheet has arrived, so that its words move only once.
                let (mut size, least) = GenreTile::TITLE;
                let lines = loop {
                    match fold(ui, title, size * end.k, |low| end.room(low)) {
                        None if size > least => size -= 1.,
                        lines => break lines,
                    }
                };
                let at = b.min + tile.title();
                match lines {
                    Some(lines) => folding_text(ui, r.id.with("title"), at, title, size * tile.k, &lines),
                    None => {
                        let l = clamp(ui, title, size * tile.k, Weight::Bold, tile.room(45. * tile.k), 3);
                        ui.painter().text(at, &l, Color::WHITE)
                    }
                }
            });
            if r.clicked() {
                self.open_genre(&c.uri, &c.title)
            }
        }
    }
    fn empty_filter(&mut self, ui: &mut Ui, filter: usize) {
        let label = tr(SEARCH_FILTERS[filter]);
        let title = tf("No results in {label}", &[("label", label)]);
        state(
            ui,
            Icon::Search,
            &title,
            tr("Try another filter or query."),
            None,
        );
    }
    pub fn tile_grid(&mut self, ui: &mut Ui, key: &'static str, cards: &[Card], label: Option<&str>) {
        if let Some(label) = label {
            section_title(ui, tr(label));
            ui.space(8.);
        }
        let (wish, gap) = (self.look.card, self.look.space);
        self.v.search_list = Some((ListKind::Cards { wish, gap }, ui.next_pos().y));
        let w = self.grid_width(ui);
        let cols = model::tiles(w, wish, gap).0;
        for (i, b) in self.grid_cells(ui, cards.len(), w, cols, vec2(gap, gap + 2.), |z| z + 46.) {
            self.tile(
                ui,
                (key, "tile", i),
                b,
                &cards[i],
                self.card_target(&cards[i]),
            )
        }
    }
    fn results(&mut self, ui: &mut Ui, s: &SearchData) {
        ui.spacing = 0.;
        let filter = self.v.search_filter.min(SEARCH_FILTERS.len() - 1);
        let route = self.route.clone();
        match filter {
            0 => {
                let kinds: Vec<(&'static str, &Vec<Card>)> = [
                    ("Podcasts & shows", &s.podcasts),
                    ("Episodes", &s.episodes),
                    ("Audiobooks", &s.audiobooks),
                    ("Artists", &s.artists),
                    ("Albums", &s.albums),
                    ("Playlists", &s.playlists),
                    ("Profiles", &s.profiles),
                    ("Authors", &s.authors),
                ]
                .into_iter()
                .filter(|k| !k.1.is_empty())
                .collect();
                if s.top.is_none() && tracks_exhausted(s) && kinds.is_empty() {
                    return self.no_results(ui);
                }
                let shown = if self.best_beside(ui.available_width()) && s.top.is_some() {
                    4
                } else {
                    5
                };
                self.best_results(ui, s, &kinds);
                if s.tracks.len() > shown {
                    ui.space(24.);
                    section_title(ui, tr("All songs"));
                    ui.space(8.);
                    self.v.search_list = Some((ListKind::Tracks, ui.next_pos().y));
                    let art = ui.available_width() >= TIGHT;
                    self.rows(
                        ui,
                        Rows {
                            name: tr("Search"),
                            uri: "",
                            tracks: &s.tracks,
                            order: None,
                            own: None,
                            added_by: None,
                            limit: usize::MAX,
                            art,
                        },
                    );
                }
                self.search_more(ui, &route, s, SearchGroup::Tracks);
            }
            1 => {
                if tracks_exhausted(s) {
                    return self.empty_filter(ui, filter);
                }
                if s.tracks.is_empty() {
                    return self.search_more(ui, &route, s, SearchGroup::Tracks);
                }
                section_title(ui, tr("Tracks"));
                ui.space(8.);
                self.v.search_list = Some((ListKind::Tracks, ui.next_pos().y));
                let art = ui.available_width() >= TIGHT;
                self.rows(
                    ui,
                    Rows {
                        name: tr("Search"),
                        uri: "",
                        tracks: &s.tracks,
                        order: None,
                        own: None,
                        added_by: None,
                        limit: usize::MAX,
                        art,
                    },
                );
                self.search_more(ui, &route, s, SearchGroup::Tracks);
            }
            6 => {
                if s.episodes.is_empty() {
                    if s.podcasts.is_empty() {
                        return self.empty_filter(ui, filter);
                    }
                    self.tile_grid(ui, "podcasts", &s.podcasts, Some("Podcasts & shows"));
                    self.search_more(ui, &route, s, SearchGroup::Podcasts);
                } else {
                    if !s.podcasts.is_empty() {
                        let near = self.shelf_strip(ui, "Podcasts & shows", &s.podcasts);
                        let group = SearchGroup::Podcasts;
                        if self.v.search_errors.contains_key(&(route.clone(), group)) {
                            self.search_more(ui, &route, s, group);
                        } else if near {
                            self.load_more(&route, s, group);
                        }
                    }
                    ui.space(20.);
                    self.tile_grid(ui, "episodes", &s.episodes, Some("Episodes"));
                    self.search_more(ui, &route, s, SearchGroup::Episodes);
                }
            }
            _ => {
                let (label, key, cards, group) = match filter {
                    2 => ("Albums", "albums", &s.albums, SearchGroup::Albums),
                    3 => ("Playlists", "playlists", &s.playlists, SearchGroup::Playlists),
                    4 => ("Profiles", "profiles", &s.profiles, SearchGroup::Profiles),
                    5 => ("Artists", "artists", &s.artists, SearchGroup::Artists),
                    7 => ("Audiobooks", "audiobooks", &s.audiobooks, SearchGroup::Audiobooks),
                    _ => ("Authors", "authors", &s.authors, SearchGroup::Authors),
                };
                if cards.is_empty() {
                    return self.empty_filter(ui, filter);
                }
                self.tile_grid(ui, key, cards, Some(label));
                self.search_more(ui, &route, s, group);
            }
        }
    }
    /// The end of an endless list: loads the next page before the reader gets
    /// here, and shows progress or a way to try again.
    fn search_more(&mut self, ui: &mut Ui, route: &Route, s: &SearchData, group: SearchGroup) {
        if !s.next.contains_key(&group) {
            return;
        }
        let a = row(ui, 64.);
        let key = (route.clone(), group);
        if let Some(e) = self.v.search_errors.get(&key).copied() {
            text(
                ui,
                sub(a, 0., 12., a.width() - 140., 40.),
                e,
                14.,
                Weight::Medium,
                MUTED,
            );
            let b = sub(a, a.width() - 122., 13., 122., 38.);
            if pill(
                ui,
                ("search-retry", group),
                b,
                tr("Try again"),
                Some(Icon::Refresh),
                false,
            ) {
                self.v.search_errors.remove(&key);
                self.load_more(route, s, group)
            }
            return;
        }
        if a.top() - ui.clip.bottom() < ui.clip.height() * 2. {
            self.load_more(route, s, group)
        }
        if a.intersects(&ui.clip) {
            spinner(ui, a.center(), 0.8)
        }
    }
    fn load_more(&mut self, route: &Route, s: &SearchData, group: SearchGroup) {
        let (Route::Search(q), Some(&offset)) = (route, s.next.get(&group)) else {
            return;
        };
        let key = (route.clone(), group);
        if self.v.rendering_old
            || self.v.search_errors.contains_key(&key)
            || !self.v.search_loading.insert(key)
        {
            return;
        }
        self.jobs
            .search_more(route.clone(), q.clone(), group, offset)
    }
    /// Whether the best match of a search stands next to the songs.
    fn best_beside(&self, w: f32) -> bool {
        if css::apple() { self.search_is_wide(w) } else { w >= 760. }
    }
    fn best_results(&mut self, ui: &mut Ui, s: &SearchData, kinds: &[(&'static str, &Vec<Card>)]) {
        let best = s.top.as_ref().map(|t| match t {
            TopResult::Card(c) => c.clone(),
            TopResult::Track(t) => as_card(t),
        });
        let songs = |limit| Rows { name: tr("Search"), uri: "", tracks: &s.tracks, order: None, own: None, added_by: None, limit, art: true };
        let row_h = if css::apple() { 52. } else { self.look.row };
        if let (true, Some(c), false) = (self.best_beside(ui.available_width()), &best, s.tracks.is_empty()) {
            let n = s.tracks.len().min(4);
            let whole = ui.available_width();
            let (left, gap) = if css::apple() { self.search_columns(whole) } else { (296., 24.) };
            // `rows` shows its column names above this width. The card ends where four rows end.
            let names = if css::spotify() { 36. } else if css::apple() { 28. } else if ui.available_width() - left - 24. > 640. { 26. } else { 0. };
            let tall = names + 4. * row_h - 2.;
            let a = row(ui, 40. + (names + n as f32 * row_h).max(tall));
            text(ui, sub(a, 0., 0., left, 32.), tr("Best match"), section_size(), Weight::Bold, WHITE);
            self.best(ui, sub(a, 0., 40., left, tall), c);
            ui.in_rect("songs", sub(a, left + gap, 0., a.width() - left - gap, a.height()), |ui| {
                ui.spacing = 0.;
                section_title(ui, tr("Songs"));
                ui.space(8.);
                self.beside_best(whole, |d| d.rows(ui, songs(4)))
            });
        } else {
            if let Some(c) = &best {
                section_title(ui, tr("Best match"));
                ui.space(8.);
                let a = row(ui, 128.);
                self.best(ui, a, c);
                ui.space(20.);
            }
            if !s.tracks.is_empty() {
                section_title(ui, tr("Songs"));
                ui.space(8.);
                self.rows(ui, songs(5))
            }
        }
        for (label, cards) in kinds {
            // The best match is on the page already.
            let only = cards.len() == 1 && best.as_ref().is_some_and(|b| b.uri == cards[0].uri);
            if !only {
                self.shelf_strip(ui, label, cards);
            }
        }
    }
    fn no_results(&mut self, ui: &mut Ui) {
        lower(ui);
        let title = tf(
            "Nothing found for “{query}”",
            &[("query", &ellipsize(self.v.query.trim(), 40))],
        );
        if state(ui, Icon::Search, &title, tr("Check the spelling, or paste a Spotify link"), Some((tr("Clear search"), Icon::Close))) {
            self.v.query.clear();
            self.v.focus_search = true;
            self.route = Route::Search(String::new());
            let r = self.route.clone();
            self.ensure(&r)
        }
    }
    fn best(&mut self, ui: &mut Ui, b: Rect, c: &Card) {
        let tall = b.height() > 160.;
        let z = if tall { b.height() - 96. } else { 96. };
        // Next to the sheet the card gets narrow, and then its picture and its title do too.
        let z = z.min(b.width() - 32.);
        let art = sub(b, 16., 16., z, z);
        let size = if tall { (b.width() * 0.105).clamp(17., 22.) } else { 22. };
        self.card(ui, "best", b, c, self.card_target(c), (art, c.round), |d, ui, r, h| {
            let (b, art) = (b.translate(raised(ui, h)), art.translate(raised(ui, h)));
            ui.painter().fill(b, 20., Color::white(0.07 + 0.05 * h));
            d.cover(ui, art, &c.art, c.round, fallback(c));
            let (x, y, w) = if tall { (16., z + 24., b.width() - 32. - 52. * h) } else { (132., 34., b.width() - 148. - 60. * h) };
            text(ui, sub(b, x, y, w, 30.), item_title(&c.uri, &c.title), size, Weight::Bold, WHITE);
            text(ui, sub(b, x, y + 30., w, 20.), &i18n::subtitle(&strip_html(&c.subtitle)), 14., Weight::Regular, MUTED);
            d.card_play(ui, r.id, sub(b, b.width() - 60., if tall { b.height() - 60. } else { 42. }, 44., 44.), c, h.max(d.plays(c)))
        })
    }

    // ----- cards -----

    /// What every card does: opens, plays, shows its menu. `draw` paints it and returns whether
    /// its play button was pressed. `art` is where the cover starts when the page opens.
    pub fn card(&mut self, ui: &mut Ui, key: impl Hash, b: Rect, c: &Card, menu: Menu, art: (Rect, bool), draw: impl FnOnce(&mut Self, &mut Ui, &Response, f32) -> bool) {
        self.v.right_targets.push((b, menu.clone()));
        let (r, _) = hit(ui, key, b, item_title(&c.uri, &c.title));
        if r.held && ui.ctx.dragged_id().is_none() && !matches!(self.route, Route::Library(_)) {
            if let Some(p) = r.pointer.filter(|p| (*p - ui.ctx.input.press_origin).length() > 6.0) {
                if let Some(item) = card_library_item(c) {
                    ui.ctx.start_drag(r.id, Box::new(item), p - b.min, b.size());
                }
            }
        }
        let dragging = ui.ctx.dragged_id() == Some(r.id);
        let inside = !dragging && (r.held || r.hovered || self.over(ui, b));
        let h = ui.ctx.animate_bool(r.id.with("inside"), inside, Tuning::SNAP).clamp(0., 1.);
        let old = ui.opacity;
        if dragging {
            ui.opacity *= 0.5;
        }
        let played = draw(self, ui, &r, h);
        ui.opacity = old;
        if played {
            self.choose(ui.ctx, c, true)
        } else if r.clicked() && !dragging {
            if !self.morph_card(c, (art.0.translate(raised(ui, h)), art.1), fallback(c)) {
                self.choose(ui.ctx, c, false)
            }
        } else if r.secondary_clicked && !dragging {
            self.popup(ui.ctx, menu)
        }
    }
    /// Cover, title and subtitle. `b` is as wide as the cover and 46 taller.
    pub fn tile(&mut self, ui: &mut Ui, key: impl Hash, b: Rect, c: &Card, menu: Menu) {
        let w = b.width();
        let art = sub(b, 0., 0., w, w);
        self.card(ui, key, b, c, menu, (art, c.round), |d, ui, r, h| {
            let (down, flat) = (press(ui, r), css::spotify());
            if css::apple() {
                d.cover(ui, art, &c.art, c.round, fallback(c));
                let corner = if c.round { Corner::Capsule } else { Corner::Radius(cover_radius(w)) };
                on_color(ui, |ui| ui.painter().fill(art, corner, Color::black(0.22 * h + 0.16 * down)));
                let on = d.audio.is_context_active(&c.uri);
                let line = |y: f32| sub(b, 0., w + y, w, 17.);
                if c.round {
                    center(ui, line(8.), item_title(&c.uri, &c.title), 12.5, Weight::Medium, if on { accent_color() } else { WHITE })
                } else {
                    text(ui, line(7.), item_title(&c.uri, &c.title), 12.5, Weight::Medium, if on { accent_color() } else { WHITE });
                    let kept = d.kept_mark(ui, &c.uri, b.left(), line(23.).center().y);
                    let below = line(23.);
                    text(ui, sub(below, kept, 0., w - kept, 17.), &i18n::subtitle(&strip_html(&c.subtitle)), 12., Weight::Regular, MUTED)
                }
                let at = if c.round { w * 0.5 - 16. } else { 9. };
                return on_color(ui, |ui| d.card_play(ui, r.id, sub(b, at, w - 41., 32., 32.), c, h.max(d.plays(c))));
            }
            if flat {
                ui.painter().fill(b.expand(12.), 6., Color::white(0.08 * h))
            }
            let (size, weight, small) = if flat { (14.5, Weight::Regular, 12.5) } else { (14.5, Weight::Semibold, 13.) };
            let up = raised(ui, h);
            d.cover(ui, art.translate(up).shrink(down * 2.), &c.art, c.round, fallback(c));
            let on = d.audio.is_context_active(&c.uri);
            text(ui, sub(b, 1., w + 7., w - 2., 21.), item_title(&c.uri, &c.title), size, weight, if on { accent_color() } else { WHITE });
            text(ui, sub(b, 1., w + 27., w - 2., 19.), &i18n::subtitle(&strip_html(&c.subtitle)), small, Weight::Regular, MUTED);
            let z = (w * 0.26).clamp(36., 48.);
            let shown = h.max(d.plays(c));
            // It rises into its place there.
            let rise = if flat { 8. * (1. - shown) } else { 0. };
            d.card_play(ui, r.id, sub(b, w - z - 9., w - z - 9. + rise, z, z).translate(up), c, shown)
        })
    }
    /// Cards one per line, with their cover, name and one grey line.
    pub fn card_list(&mut self, ui: &mut Ui, cards: &[Card]) {
        if cards.is_empty() {
            return;
        }
        let w = self.grid_width(ui);
        let apple = css::apple();
        let gap = vec2(0., if apple { 0. } else { 4. });
        for (i, b) in self.grid_cells(ui, cards.len(), w, 1, gap, |_| LIST_ROW) {
            let c = &cards[i];
            let on = self.audio.is_context_active(&c.uri);
            self.list_row(ui, i, b, c, on, i + 1 == cards.len());
        }
        ui.space(if apple { 24. } else { 20. });
    }
    /// A card as one line of a list. `last` leaves out the line under the last one in Music.
    fn list_row(&mut self, ui: &mut Ui, n: usize, b: Rect, c: &Card, on: bool, last: bool) {
        let flat = css::spotify();
        let apple = css::apple();
        let art = sub(b, 8., (b.height() - 52.) * 0.5, 52., 52.);
        let text_x = 74.;
        let button = 36.;
        self.card(ui, ("list", n, &c.uri), b, c, self.card_target(c), (art, c.round), |d, ui, r, h| {
            let down = press(ui, r);
            if flat {
                ui.painter().fill(b, 4., Color::white(0.1 * h + 0.05 * down));
            } else if apple {
                ui.painter().fill(b.shrink2(vec2(0., 1.)), 6., Color::white(0.07 * h + 0.04 * down));
                if !last {
                    ui.painter().fill(sub(b, text_x - 10., b.height() - 0.5, b.width() - text_x + 4., 1.), 0., Color::white(0.1))
                }
            } else {
                ui.painter().fill(b, 12., Color::white(0.06 + 0.06 * h + 0.05 * down));
            }
            d.cover(ui, art, &c.art, c.round, fallback(c));
            let y = b.height() * 0.5;
            let a = sub(b, b.width() - button - 10., y - button * 0.5, button, button);
            let text_w = (a.left() - text_x - 12.).max(40.);
            let (size, weight) = match (flat, apple) {
                (true, _) => (15., Weight::Regular),
                (_, true) => (14.5, Weight::Medium),
                _ => (14.5, Weight::Semibold),
            };
            text(ui, sub(b, text_x, y - 19., text_w, 22.), item_title(&c.uri, &c.title), size, weight, if on { accent_color() } else { WHITE });
            text(ui, sub(b, text_x, y + 2., text_w, 18.), &i18n::subtitle(&strip_html(&c.subtitle)), 12.5, Weight::Regular, MUTED);
            if on && h < 0.99 {
                let old = ui.opacity;
                ui.opacity *= 1. - h;
                bars(ui, a.center(), 15., d.audio.is_on());
                ui.opacity = old;
            }
            d.card_play(ui, r.id, a, c, h)
        })
    }
    /// A compact card: cover, name, one grey line. It is the `n`-th on its page, where the same
    /// one may come again, and `on` marks what is playing.
    fn entry(&mut self, ui: &mut Ui, n: usize, b: Rect, c: &Card, on: bool) {
        let flat = css::spotify();
        let art = if flat { sub(b, 0., 0., b.height(), b.height()) } else { sub(b, 4., 4., ENTRY - 8., ENTRY - 8.) };
        self.card(ui, ("entry", n, &c.uri), b, c, self.card_target(c), (art, false), |d, ui, r, h| {
            let (b, art) = (b.translate(raised(ui, h)), art.translate(raised(ui, h)));
            ui.painter().fill(b, if flat { 4. } else { 10. }, Color::white(if flat { 0.1 + 0.1 * h } else { 0.07 + 0.06 * h }));
            // Square for artists too, so a grid of these keeps one left edge.
            d.cover(ui, art, &c.art, false, fallback(c));
            let w = b.width() - 82. - 44. * h.max(on as u8 as f32);
            // In the history a song and its album may lie side by side.
            let line = !flat || matches!(d.route, Route::Recents(_));
            let (x, y, weight) = match flat {
                true => (76., if line { 10. } else { 21. }, Weight::Bold),
                false => (66., 8., Weight::Semibold),
            };
            let w = w + 72. - x;
            text(ui, sub(b, x, y, w, 22.), item_title(&c.uri, &c.title), if flat { 12.5 } else { 14. }, weight, if on { accent_color() } else { WHITE });
            if line {
                text(ui, sub(b, x, if flat { 33. } else { 30. }, w, 19.), &i18n::subtitle(&strip_html(&c.subtitle)), if flat { 11.5 } else { 12.5 }, Weight::Regular, MUTED)
            }
            let a = sub(b, b.width() - 48., (b.height() - 36.) * 0.5, 36., 36.);
            if on && h < 0.99 {
                let old = ui.opacity;
                ui.opacity *= 1. - h;
                bars(ui, a.center(), 15., d.audio.is_on());
                ui.opacity = old;
            }
            d.card_play(ui, r.id, a, c, h)
        })
    }
    pub fn shelf_strip(&mut self, ui: &mut Ui, title: &str, cards: &[Card]) -> bool {
        self.shelf_strip_with(ui, title, None, cards)
    }
    fn shelf_strip_with(&mut self, ui: &mut Ui, title: &str, subtitle: Option<&str>, cards: &[Card]) -> bool {
        self.shelf_strip_sized(ui, title, subtitle, cards, self.look.card)
    }
    /// A shelf with covers of the size `w`.
    pub fn shelf_strip_sized(&mut self, ui: &mut Ui, title: &str, subtitle: Option<&str>, cards: &[Card], w: f32) -> bool {
        self.shelf_strip_to(ui, title, subtitle, cards, w, None)
    }
    /// A shelf of the usual size whose title leads to `all` of it, see [`Self::shelf_strip_to`].
    pub fn home_strip(&mut self, ui: &mut Ui, title: &str, cards: &[Card], all: Option<(Route, usize)>) -> bool {
        self.shelf_strip_to(ui, title, None, cards, self.look.card, all)
    }
    /// A shelf with covers of the size `w`. Its title leads to `all` of it, where so many cards are, or 0
    /// if nobody knows. Without that place it leads to a page with these cards.
    pub fn shelf_strip_to(&mut self, ui: &mut Ui, title: &str, subtitle: Option<&str>, cards: &[Card], w: f32, all: Option<(Route, usize)>) -> bool {
        if cards.is_empty() {
            return false;
        }
        ui.space(if css::apple() { 22. } else { 17. });
        let bleed = shelf_bleed(ui, self.extra.skin.unwrap_or_default());
        ui.spacing = 8.;
        let near = self.strip(ui, title, subtitle, cards, w, bleed, all);
        ui.spacing = 0.;
        near
    }
    /// Opens all cards of a shelf on their own page, and those in view fly there from their places in
    /// `shelf`. Where Spotify has more of them than these, these are there until its answer comes.
    fn open_cards_page(&mut self, ctx: &mut Context, title: &str, subtitle: Option<&str>, cards: &[Card], all: Option<Route>, shelf: Option<Shelf>) {
        // Pages of the Music version all change in the same way.
        let shelf = shelf.filter(|_| !css::apple());
        let from = shelf.clone().map(|s| (self.route.clone(), s));
        if let Some(route) = all {
            if matches!(route, Route::Section(_) | Route::Shelf(..)) {
                if !self.pages.contains_key(&route) {
                    self.pages.insert(route.clone(), Arc::new(Page::Cards(CardPage { title: tr(title).into(), subtitle: subtitle.unwrap_or("").into(), cards: cards.to_vec(), cut: false, from })));
                    self.reload(route.clone())
                }
                self.fly_to(&route, title, shelf)
            }
            return self.go(route);
        }
        self.v.card_seq = self.v.card_seq.wrapping_add(1);
        let route = Route::Cards(format!("cards-{}", self.v.card_seq));
        self.pages.insert(
            route.clone(),
            Arc::new(Page::Cards(CardPage {
                title: title.to_string(),
                subtitle: subtitle.unwrap_or("").to_string(),
                cards: cards.to_vec(),
                cut: false,
                from,
            })),
        );
        self.fly_to(&route, title, shelf);
        self.go(route);
        ctx.request_repaint();
    }
    /// The next page is `route`, and what is in view of a shelf flies there.
    fn fly_to(&mut self, route: &Route, title: &str, shelf: Option<Shelf>) {
        if !css::apple() {
            self.v.flight = Some(Flight { page: route.clone(), title: title.to_string(), shelf: shelf.unwrap_or_default(), back: false });
            self.v.next_transition = Some(Transition::Unfold)
        }
    }
    /// The covers of this shelf are on their way to the page with all of them, or back.
    fn flies(&self, title: &str) -> bool {
        self.v.flight.as_ref().is_some_and(|f| f.title == title)
    }
    fn cards_page(&mut self, ui: &mut Ui, route: &Route, p: &CardPage) {
        let flight = self.v.flight.clone().filter(|f| f.page == *route);
        let opacity = ui.opacity;
        let age = ui.ctx.time - self.v.transition_at.max(0.);
        // How far something is that sets out a little later: 0 on the shelf, 1 on this page.
        let way = |wait: f64, long: f64| {
            let x = 1. - (1. - ((age - wait) / long).clamp(0., 1.) as f32).powi(3);
            if flight.as_ref().is_some_and(|f| f.back) { 1. - x } else { x }
        };
        let come = if flight.is_some() { way(0., FLIGHT) } else { 1. };
        ui.spacing = 0.;
        let title = row(ui, 36.);
        mark_heading(ui, title, tr(&p.title));
        match flight.as_ref().map(|f| f.shelf.title).filter(|a| a.width() > 0.) {
            Some(a) => text(ui, a.lerp(&title, come), tr(&p.title), section_size(), Weight::Bold, WHITE),
            None => {
                ui.opacity = opacity * come;
                text(ui, title, tr(&p.title), section_size(), Weight::Bold, WHITE)
            }
        }
        if !p.subtitle.is_empty() {
            let sub = row(ui, 22.);
            ui.opacity = opacity * come;
            text(ui, sub, &p.subtitle, 12.5, Weight::Regular, MUTED);
        }
        ui.opacity = opacity;
        ui.space(20.);
        let Some(f) = &flight else {
            return self.card_grid(ui, &p.cards);
        };
        let gap = self.look.space.max(16.);
        let w = ui.available_width();
        let cols = self.card_columns(w, gap);
        let cell_w = ((w - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(80.);
        let tile_h = cell_w + 46.;
        let first = ui.next_pos();
        let mut tiles = cells(ui, p.cards.len(), cols, vec2(gap, gap + 10.), tile_h);
        // Those the shelf does not show come up from below, and they are below the others.
        let shelf = &f.shelf.tiles;
        tiles.retain(|(i, _)| shelf.iter().all(|s| s.0 != *i));
        for (n, (i, b)) in tiles.into_iter().enumerate() {
            let t = if f.back { way(0., 0.2) } else { way((0.07 + n as f64 * 0.014).min(UNFOLD - FLIGHT), FLIGHT) };
            ui.opacity = opacity * t;
            let c = &p.cards[i];
            self.tile(ui, ("cards-page", i, &c.uri), b.translate(vec2(0., 56. * (1. - t))), c, self.card_target(c))
        }
        ui.opacity = opacity;
        for (n, &(i, a)) in shelf.iter().enumerate() {
            let Some(c) = p.cards.get(i) else { continue };
            let place = rect(first.x + (i % cols) as f32 * (cell_w + gap), first.y + (i / cols) as f32 * (tile_h + gap + 10.), cell_w, tile_h);
            let t = way((n as f64 * 0.02).min(UNFOLD - FLIGHT), FLIGHT);
            self.tile(ui, ("cards-page", i, &c.uri), a.lerp(&place, t), c, self.card_target(c))
        }
        ui.space(28.);
    }
    /// How many covers are in a row of a page with them. As close to their size on the shelf as whole
    /// columns allow, and in the Music version never smaller.
    fn card_columns(&self, w: f32, gap: f32) -> usize {
        let fit = (w + gap) / (self.look.card + gap);
        if css::apple() { fit.floor() } else { fit.round() }.max(2.) as usize
    }
    /// Cards in as many columns as fit.
    pub fn card_grid(&mut self, ui: &mut Ui, cards: &[Card]) {
        if cards.is_empty() {
            return;
        }
        let gap = self.look.space.max(16.);
        let w = self.grid_width(ui);
        let cols = self.card_columns(w, gap);
        for (i, b) in self.grid_cells(ui, cards.len(), w, cols, vec2(gap, gap + 10.), |z| z + 46.) {
            let c = &cards[i];
            self.tile(ui, ("cards-page", i, &c.uri), b, c, self.card_target(c));
        }
        ui.space(28.);
    }
    /// Keeps the same card at the start of a shelf when the cards, which are `pitch` apart, change their
    /// size. One that was scrolled to its end stays there. `max` is as far as it can be scrolled.
    pub fn strip_keeps(&self, ui: &mut Ui, pitch: f32, max: f32) {
        let id = ui.make_id("strip-pitch");
        let was: Option<(f32, f32)> = ui.ctx.try_get(id);
        ui.ctx.set(id, (pitch, max));
        let Some((old, end)) = was.filter(|w| w.0 > 0. && w.0 != pitch) else { return };
        let x = scroll_offset(ui, "strip").x;
        if x > 0. {
            let x = if x >= end - 1. { max } else { (x * pitch / old).min(max) };
            restore_scroll_offset(ui, "strip", vec2(x, 0.))
        }
    }
    /// Lets a row whose columns are `pitch` apart come to rest at the start of one of them after a swipe.
    pub fn strip_settles(&self, ui: &mut Ui, pitch: f32, max: f32) {
        let id = ui.make_id("strip-swipe");
        let (was, way, at): (f32, f32, f64) = ui.ctx.get(id);
        let (x, now) = (scroll_offset(ui, "strip").x, ui.ctx.time);
        let moved = ui.ctx.input.scroll.x != 0. && (x - was).abs() > 0.01;
        if moved {
            ui.ctx.set(id, (x, x - was, now));
            ui.ctx.request_repaint_after(Duration::from_millis(100))
        } else if way != 0. && now - at < 0.09 {
            ui.ctx.request_repaint_after(Duration::from_millis(100))
        } else if way != 0. {
            // It goes on to the next one unless it was only touched.
            let n = x / pitch.max(1.);
            let n = if way > 0. { (n + 0.8).floor() } else { (n - 0.8).ceil() };
            let to = (n * pitch).clamp(0., max);
            scroll_to(ui, "strip", vec2(to, 0.));
            ui.ctx.set(id, (to, 0f32, now))
        } else {
            ui.ctx.set(id, (x, 0f32, now))
        }
    }
    /// A titled row of tiles that scrolls sideways. `bleed` lets it run past the column on both sides.
    /// Returns whether the row is scrolled all the way to its end.
    #[allow(clippy::too_many_arguments)]
    fn strip(&mut self, ui: &mut Ui, title: &str, subtitle: Option<&str>, cards: &[Card], w: f32, bleed: (f32, f32), all: Option<(Route, usize)>) -> bool {
        let gap = self.look.space;
        let pad = if css::spotify() { 9. } else { 0. };
        let head_h = if subtitle.is_some() { 48. } else { 34. };
        let head = row(ui, head_h);
        let a = row(ui, w + 50. + pad * 2.);
        // Below the sidebar of the Apple Music version a cover is seen a bit longer than on the page.
        let more = if css::apple() { apple::COVERS_BLUR * 0.5 } else { 0. };
        if !head.union(a).expand(more).intersects(&ui.clip) {
            return false;
        }
        let content = cards.len() as f32 * (w + gap) - gap;
        // An arrow only where there is more than fits, as in Music.
        let more = content > a.width() + 1. || all.as_ref().is_some_and(|(_, n)| *n > cards.len());
        let linked = css::apple() && self.section_link(ui, ("strip-link", title), sub(head, 0., 0., head.width(), 30.), tr(title), more);
        // While its covers fly they are drawn by the page with all of them.
        let mut shelf = Shelf { title: sub(head, 0., 0., head.width() - 96., 32.), tiles: Vec::new() };
        let away = self.flies(title);
        if !css::apple() && !away {
            text(ui, shelf.title, tr(title), section_size(), Weight::Bold, WHITE)
        }
        if let Some(note) = subtitle {
            text(ui, sub(head, 0., 28., head.width() - 96., 20.), note, 11.5, Weight::Regular, MUTED);
        }
        let all_label = tr("Show all");
        let all_w = ui.ctx.measure(all_label, 12.5, Weight::Semibold).x + 12.;
        let all_rect = sub(head, head.width() - all_w, if subtitle.is_some() { 12. } else { 4. }, all_w, 28.);
        let mut open_all = linked;
        if !css::apple() {
            let (all_hit, all_hover) = hit(ui, ("strip-all", title), all_rect, all_label);
            text(ui, all_rect, all_label, 12.5, Weight::Semibold, MUTED.lerp(WHITE, all_hover));
            open_all = all_hit.clicked()
        }
        let near = self.strip_row(ui, title, a, cards, w, bleed, &mut shelf.tiles);
        if let Some(f) = self.v.flight.as_mut().filter(|_| away) {
            f.shelf = shelf
        } else if open_all {
            self.open_cards_page(ui.ctx, title, subtitle, cards, all.map(|a| a.0), Some(shelf));
        }
        near
    }
    /// The covers of a shelf in the line `a`, for which there is `bleed` more on both sides. Returns whether
    /// it is scrolled all the way to its end. `seen` gets the covers in view.
    #[allow(clippy::too_many_arguments)]
    pub fn strip_row(&mut self, ui: &mut Ui, title: &str, a: Rect, cards: &[Card], w: f32, bleed: (f32, f32), seen: &mut Vec<(usize, Rect)>) -> bool {
        let gap = self.look.space;
        let away = self.flies(title);
        // Tiles there light up a little past their edge.
        let pad = if css::spotify() { 9. } else { 0. };
        let content = cards.len() as f32 * (w + gap) - gap;
        let mut near = false;
        let view = rect(a.left() - bleed.0, a.top(), a.width() + bleed.0 + bleed.1, a.height());
        // The last cover can be pulled out from below the sheet.
        let under = self.below_sheet(a.right());
        let max = (content - a.width() + under).max(0.);
        ui.in_rect(("strip", title), view, |ui| {
            self.strip_keeps(ui, w + gap, max);
            ScrollArea::horizontal().id("strip").speed(motion::speed(Move::Shelves)).height(view.height()).show(ui, |ui| {
                ui.spacing = 0.;
                let area = ui.allocate(vec2(max + view.width(), view.height()));
                for (i, c) in cards.iter().enumerate() {
                    let b = sub(area, bleed.0 + i as f32 * (w + gap), pad, w, w + 46.);
                    if css::apple() && view.left() < apple::SIDE + 1. && b.left() < apple::SIDE {
                        self.below_side(ui, sub(b, 0., 0., w, w), c, None)
                    }
                    if b.intersects(&ui.clip) {
                        seen.push((i, b));
                        if !away {
                            self.tile(ui, i, b, c, self.card_target(c))
                        }
                    }
                }
            });
            let x = scroll_offset(ui, "strip").x;
            near = x > 1.
                && content > a.width()
                && x + a.width() >= content - 4. * (w + gap);
            let page = ((a.width() - under + gap) / (w + gap)).floor().max(1.) * (w + gap);
            let ends = (view.left() + PADDLE_EDGE, view.right().min(self.v.apple.free) - PADDLE_EDGE - PADDLE.x);
            self.strip_arrows(ui, title, view, ends, view.top() + pad + w * 0.5, page, max)
        });
        near
    }
    /// The buttons that scroll a shelf by a `page`, at the height `cy` of its edges. They are there while
    /// the pointer is on it. In the Apple Music version they begin at `ends`.
    #[allow(clippy::too_many_arguments)]
    pub fn strip_arrows(&mut self, ui: &mut Ui, title: &str, view: Rect, ends: (f32, f32), cy: f32, page: f32, max: f32) {
        // Nothing is dragged in Music, and a press that goes away from where it began is no click either. The
        // player and the queue lie above a shelf, and there one does drag.
        let i = &ui.ctx.input;
        if css::apple() && i.down && view.contains(i.press_origin) && i.pointer.is_some_and(|p| (p - i.press_origin).length() > 10.) && ui.ctx.dragged_id().is_none() {
            ui.ctx.cancel_press_on(ui.layer)
        }
        if max <= 1. {
            return;
        }
        let x = scroll_offset(ui, "strip").x;
        let hovered = self.over(ui, view);
        let arrows_id = ui.make_id(("strip-arrows", title));
        let shown = ui.ctx.animate_bool(arrows_id, hovered, Tuning::SNAP);
        if shown <= 0.01 {
            return;
        }
        if shown < 0.999 && hovered {
            ui.ctx.request_repaint();
        }
        if css::apple() {
            let ends = [
                (x > 1., "strip-prev", "Scroll left", -1., ends.0, x - page),
                (x < max - 1., "strip-next", "Scroll right", 1., ends.1, x + page),
            ];
            for (_, key, label, side, left, to) in ends.into_iter().filter(|e| e.0) {
                let b = rect(left, cy - PADDLE.y * 0.5, PADDLE.x, PADDLE.y);
                let (r, h) = hit(ui, (key, title), b, tr(label));
                let b = b.shrink(press(ui, &r) * 1.2);
                // It is matt there, without the edge and the light of the other buttons.
                let matt = Material::blur(ui.ctx.theme.regular.blur);
                ui.painter().glass(&Glass::new(b, Corner::Capsule, matt).presence(shown));
                ui.painter().fill(b, Corner::Capsule, Color::black(0.55 + 0.12 * h).fade(shown));
                // The chevron is taller and thinner than the one of the icons.
                let (c, ink) = (b.center(), Color::white(shown));
                let tip = c + vec2(3. * side, 0.);
                for y in [-12., 12.] {
                    ui.painter().line(c + vec2(-3. * side, y), tip, 2.4, ink)
                }
                if r.clicked() {
                    scroll_to(ui, "strip", vec2(to.clamp(0., max), 0.))
                }
            }
            return;
        }
        if x > 1. {
            let b = rect(view.left() + 8., cy - 18., 36., 36.);
            let (r, hv) = hit(ui, ("strip-prev", title), b, tr("Scroll left"));
            ui.painter().fill(b, Corner::Capsule, Color::black(0.6 + 0.2 * hv).fade(shown));
            ui.painter().icon(b.center(), 18., Icon::ChevronLeft, Color::white(0.72 + 0.28 * hv).fade(shown));
            if r.clicked() {
                scroll_to(ui, "strip", vec2((x - page).clamp(0., max), 0.))
            }
        }
        if x < max - 1. {
            let b = rect(view.right() - 44., cy - 18., 36., 36.);
            let (r, hv) = hit(ui, ("strip-next", title), b, tr("Scroll right"));
            ui.painter().fill(b, Corner::Capsule, Color::black(0.6 + 0.2 * hv).fade(shown));
            ui.painter().icon(b.center(), 18., Icon::ChevronRight, Color::white(0.72 + 0.28 * hv).fade(shown));
            if r.clicked() {
                scroll_to(ui, "strip", vec2((x + page).clamp(0., max), 0.))
            }
        }
    }
    /// The pointer is over `a` and nothing floats in between, whichever widget inside takes the press.
    pub fn over(&self, ui: &Ui, a: Rect) -> bool {
        let above = |p| {
            self.v.menu.is_some() && !self.menu_leaves()
                || Self::song_menu_open(ui.ctx)
                || [Self::sort_id(), Self::more_id()].iter().any(|id| ui.ctx.popup_open(*id))
                || self.v.search_history_open
                || self.v.suggest_open
                || self.v.floating.iter().any(|r| r.contains(p))
                || self.dj.open && self.dj.bounds.contains(p)
        };
        inside(ui, a) && !ui.ctx.input.pointer.is_some_and(above)
    }
    /// Spotify has a plus there instead.
    pub fn heart_spotify(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, t: &Track, shown: f32, on_canvas: bool) {
        if local_files::is_local_uri(&t.uri) || t.narration.is_some() {
            return;
        }
        let on = self.saved(&t.uri);
        let (r, h) = hit(ui, key, a, if on { tr("Remove from Liked Songs") } else { tr("Add to Liked Songs") });
        let c = if on { accent_color() } else if on_canvas { Color::WHITE } else { muted_color().lerp(text_color(), h).fade(shown.max(h)) };
        let i = if on { Icon::CheckCircle } else { Icon::PlusCircle };
        let size = if on_canvas { 21.6 } else { 18. };
        if !sparks::draw(ui, r.id, a.center(), size, i, c, accent_color()) {
            ui.painter().icon(a.center(), size, i, c)
        }
        if r.clicked() {
            // The player at the bottom stays quiet. This one is in the panel.
            if css::apple() {
                sparks::start(ui.ctx, r.id, i)
            }
            self.like(ui.ctx, t)
        }
    }
    /// Every theme marks a liked song with a plus or a check inside a circle, as Spotify does.
    pub fn heart(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, t: &Track, shown: f32) {
        if local_files::is_local_uri(&t.uri) || t.narration.is_some() {
            return;
        }
        if css::apple() {
            return self.heart_apple(ui, key, a, t, shown, 15., None, true);
        }
        self.heart_spotify(ui, key, a, t, shown, false);
    }
    /// Artist names as links. Returns whether one of them took a right click.
    pub fn artist_line(&mut self, ui: &mut Ui, id: Id, a: Rect, t: &Track, size: f32) -> bool {
        self.artist_line_in(ui, id, a, t, size, Weight::Regular, MUTED)
    }
    pub fn artist_line_in(&mut self, ui: &mut Ui, id: Id, a: Rect, t: &Track, size: f32, weight: Weight, color: Color) -> bool {
        let mut targets = Vec::new();
        let hit = artist_links(ui, id, a, &t.artists, &t.artist_names, size, weight, color, &mut targets);
        for (r, artist) in targets {
            self.v.right_targets.push((r, Menu::artist(artist)));
        }
        match hit {
            Some(h) if h.secondary => {
                self.popup(ui.ctx, Menu::artist(h.artist));
                true
            }
            Some(h) => {
                self.v.expanded = false;
                self.open(ui.ctx, &h.artist.uri);
                false
            }
            None => false,
        }
    }

    // ----- the cover that flies from a card to the page it opens -----

    fn morph_hides_hero(&self, now: f64) -> bool {
        self.v.cover_morph.as_ref().is_some_and(|m| {
            if m.reverse {
                self.v.rendering_old
            } else if !self.v.rendering_old && m.dest_route == self.route {
                let x = if m.at >= 0. {
                    ((now - m.at).max(0.) / motion::secs(Move::Page, MORPH_DURATION)).clamp(0., 1.) as f32
                } else {
                    0.
                };
                let fade = if self.v.page_in_at > 0. {
                    ((now - self.v.page_in_at) / motion::secs(Move::Page, MORPH_DURATION)).clamp(0., 1.) as f32
                } else {
                    x
                };
                fade < 0.999
            } else {
                false
            }
        })
    }
    pub(crate) fn morph_open_overlay(
        &mut self,
        route: Route,
        art: ImageSet,
        round: bool,
        fallback: Icon,
        from: Rect,
    ) -> bool {
        self.morph_open(route, art, round, fallback, from, false)
    }
    fn morph_open(
        &mut self,
        route: Route,
        art: ImageSet,
        round: bool,
        fallback: Icon,
        from: Rect,
        remember: bool,
    ) -> bool {
        if route.uri() == rustify_core::dj::URI {
            return false;
        }
        if !matches!(route, Route::Item(_, _) | Route::User(_)) || route == self.route {
            return false;
        }
        if css::apple() {
            // Apple Music blurs and cross-dissolves pages instead of flying covers.
            return false;
        }
        let origin = self.route.clone();
        let round = [round, matches!(route, Route::User(_)) || route.uri().starts_with("spotify:artist:")];
        self.v.cover_morph = Some(CoverMorph {
            art: art.clone(),
            round,
            fallback,
            from,
            to: Rect::default(),
            dest_route: route.clone(),
            at: -1.,
            reverse: false,
        });
        self.v.morph_back = remember.then(|| MorphBack {
            origin,
            dest: route.clone(),
            art,
            round,
            fallback,
            card: from,
            hero: None,
        });
        self.v.next_transition = Some(Transition::Morph);
        self.go(route);
        true
    }
    fn morph_card(
        &mut self,
        c: &Card,
        (cover, round): (Rect, bool),
        fallback: Icon,
    ) -> bool {
        if c.track.is_some() {
            return false;
        }
        let Some(route) = Route::link(&c.uri) else {
            return false;
        };
        if !matches!(route, Route::Item(_, _) | Route::User(_)) || route == self.route {
            return false;
        }
        if let Route::Search(q) = &self.route {
            let q = q.clone();
            self.extra.remember(&q);
            self.remember_history(recent_item_from_card(c));
        }
        self.morph_open(route, c.art.clone(), round, fallback, cover, true)
    }
    pub(crate) fn draw_cover_morph(
        &mut self,
        ui: &mut Ui,
        body: Option<Rect>,
        hero: Rect,
        page_ready: bool,
        scroll_y: f32,
        moved: Vec2,
    ) {
        if self.extra.reduce {
            self.v.cover_morph = None;
            return;
        }
        if let Some(m) = &mut self.v.cover_morph {
            if m.at < 0. {
                m.at = ui.ctx.time;
            }
            // In the frame of the click `hero` is still that of the page before, which may be wider.
            if !m.reverse {
                m.to = hero;
            }
        } else {
            return;
        }
        let m = self.v.cover_morph.clone().unwrap();
        let x = ((ui.ctx.time - m.at).max(0.) / motion::secs(Move::Page, MORPH_DURATION)).clamp(0., 1.) as f32;
        let late_page = self.v.page_in_at > 0.0;
        let fade_t = if page_ready {
            if late_page {
                ((ui.ctx.time - self.v.page_in_at) / motion::secs(Move::Page, MORPH_DURATION)).clamp(0., 1.) as f32
            } else {
                x
            }
        } else {
            0.
        };
        if page_ready && late_page && fade_t < 1. {
            ui.ctx.request_repaint();
        }
        if x < 1. {
            ui.ctx.request_repaint();
        }
        let ease = |x: f32| 1. - (1. - x).powi(3);
        let target = if m.reverse {
            m.to
        } else {
            let usual = m.to.translate(vec2(0., -scroll_y));
            // Where the page has put it is known once that is there, and it lands exactly there.
            let real = self.v.hero_current.as_ref().filter(|(r, _)| page_ready && *r == self.route);
            real.map_or(usual, |(_, a)| usual.lerp(&a.translate(-moved), ease(fade_t)))
        };
        let e = ease(x);
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        // One file for the whole way, instead of another one for every size.
        let side = m.from.width().max(target.width());
        let a = Rect {
            min: vec2(lerp(m.from.min.x, target.min.x), lerp(m.from.min.y, target.min.y)),
            max: vec2(lerp(m.from.max.x, target.max.x), lerp(m.from.max.y, target.max.y)),
        };
        let [from, to] = m.round.map(|r| r as u8 as f32);
        let shown = if let Some(body) = body {
            let old_clip = ui.clip;
            let old_mask = ui.mask;
            let view = Rect {
                min: vec2(body.min.x - 30., body.min.y),
                max: vec2(body.max.x + 30., body.max.y),
            };
            ui.clip = old_clip.intersect(view);
            ui.mask = ui.painter().add_mask(
                view,
                0.,
                false,
                rust_glass::paint::Feather {
                    top: 14.,
                    ..Default::default()
                },
            );
            let shown = self.morph_cover(ui, a, side, &m.art, lerp(from, to), m.fallback);
            ui.clip = old_clip;
            ui.mask = old_mask;
            shown
        } else {
            self.morph_cover(ui, a, side, &m.art, lerp(from, to), m.fallback)
        };
        if !m.reverse {
            self.v.hero_stand = shown.map(|id| (m.dest_route, id, ui.ctx.time))
        }
    }

    // ----- opening and playing -----

    fn choose(&mut self, ctx: &mut Context, c: &Card, autoplay: bool) {
        if rustify_core::dj::is_uri(&c.uri) {
            if autoplay {
                self.play_route(ctx, Route::item(rustify_core::dj::URI));
            } else {
                self.toggle_dj(ctx);
            }
            return;
        }
        if let Route::Search(q) = &self.route {
            let q = q.clone();
            self.extra.remember(&q);
            self.remember_history(recent_item_from_card(c));
        }
        match Route::link(&c.uri) {
            // Its button starts the first list there.
            Some(Route::Genre(_)) if autoplay && !self.playing(self.source(c)) => (),
            Some(Route::Genre(_)) if autoplay => return self.toggle(),
            // Nothing there plays as a whole.
            Some(r @ (Route::Genre(_) | Route::Section(_) | Route::Author(_))) => return self.go(r),
            _ => (),
        }
        let record = c.track.as_ref().and_then(|t| t.album.as_ref()).and_then(|a| Route::link(&a.uri));
        if let (Some(t), Some(record), false) = (&c.track, record, autoplay) {
            // Only its button plays a song. The card opens the record, with the song picked there.
            let list = record.uri().to_owned();
            self.go(record);
            self.v.apple.mark = Some((list, t.uri.clone()));
            return;
        }
        if let Some(t) = &c.track {
            if self.current(&t.uri) {
                if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == &t.uri && ctx.time - *at < 0.45) {
                    return;
                }
                self.toggle()
            } else if self.track_blocked(t) {
                ctx.toast(Some(Icon::Warning), tr("This artist is blocked."));
            } else {
                let page = self.pages.get(&self.route).cloned();
                let context =
                    page.as_deref()
                        .and_then(Page::playback)
                        .and_then(|(label, uri, tracks)| {
                            let idx = tracks.iter().position(|x| x.uri == t.uri)?;
                            (tracks.len() > 1)
                                .then(|| (label.to_string(), uri.to_string(), tracks.to_vec(), idx))
                        });
                self.v.recent_start = Some((t.uri.clone(), ctx.time));
                if let Some((label, uri, ts, idx)) = context {
                    self.start(&label, &uri, &ts, idx);
                } else {
                    self.single(t);
                }
            }
        } else if autoplay {
            if self.current(&c.uri) {
                // Its button says Pause, also when the song came from a list.
                self.toggle()
            } else if let Some(r) = Route::link(&c.uri) {
                self.play_route(ctx, r)
            } else {
                self.open(ctx, &c.uri)
            }
        } else {
            self.open(ctx, &c.uri)
        }
    }
    /// 1 while the card plays, 0 otherwise.
    pub fn plays(&self, c: &Card) -> f32 {
        self.playing(self.source(c)) as u8 as f32
    }
    /// What the play button of a card starts.
    fn source<'a>(&'a self, c: &'a Card) -> &'a str {
        if is_liked(&c.uri) {
            return LIKED;
        }
        let genre = Route::link(&c.uri).filter(|r| matches!(r, Route::Genre(_)));
        genre.and_then(|r| self.pages.get(&r)?.first_list()).unwrap_or(&c.uri)
    }
    /// The play button of a card, as visible as `shown` says.
    pub fn card_play(&self, ui: &mut Ui, id: Id, b: Rect, c: &Card, shown: f32) -> bool {
        // There is nothing of an author that plays as a whole.
        if c.uri.starts_with("spotify:author:") {
            return false;
        }
        // Register the same target on every frame, even when the overlay is transparent.
        let u = self.source(c);
        // It says at once that it plays, and that it waits only when that takes long.
        let waits = self.v.pending_play.as_ref().filter(|r| r.uri() == u || Route::link(u).as_ref() == Some(r)).and(self.v.recent_start.as_ref()).map(|s| 1. - (ui.ctx.time - s.1));
        let busy = waits.is_some_and(|left| left <= 0.);
        if let Some(left) = waits.filter(|left| *left > 0.) {
            ui.ctx.request_repaint_after(Duration::from_secs_f64(left))
        }
        let old = ui.opacity;
        let key = id.with("play-overlay");
        if !busy {
            ui.opacity *= shown
        }
        let clicked = play(ui, key, b, self.plays(c) > 0., busy);
        ui.opacity = old;
        clicked
    }
    pub fn card_target(&self, c: &Card) -> Menu {
        if let Some(t) = &c.track {
            Menu::track(t.clone(), None)
        } else if c.kind == EntityKind::Artist || c.uri.starts_with("spotify:artist:") {
            Menu::artist(ArtistRef {
                uri: c.uri.clone(),
                name: c.title.clone(),
            })
        } else {
            self.record_target(c).unwrap_or_else(|| Menu::Details(c.uri.clone(), c.title.clone(), false))
        }
    }
}
#[test]
fn play_target_survives_hover_and_press() {
    use rust_glass::input::Event::*;
    let mut ctx = Context::new();
    let mut clicks = 0;
    for n in 0..90 {
        let events = match n {
            1 => vec![PointerMoved(vec2(60., 50.))],
            21 => vec![PointerMoved(vec2(170., 50.))],
            60 => vec![PointerDown],
            70 => vec![PointerUp],
            _ => vec![],
        };
        ctx.begin_frame(vec2(400., 200.), 1., n as f64 / 60., &events);
        let a = rect(20., 20., 180., 60.);
        region(&mut ctx, "page", a, |ui| {
            let (r, _) = hit(ui, "song", a, "Song");
            let over = inside(ui, a);
            let h = ui.ctx.animate_bool(r.id.with("inside"), over, Tuning::SNAP);
            assert!(!r.clicked());
            if n > 22 {
                assert!(h > 0.95)
            }
            if play(
                ui,
                r.id.with("play-overlay"),
                rect(150., 30., 40., 40.),
                false,
                false,
            ) {
                clicks += 1
            }
        });
        ctx.end_frame()
    }
    assert_eq!(clicks, 1)
}

#[test]
fn what_plays_is_marked_once_in_the_history() {
    let items: Vec<_> = ["spotify:track:a", LIKED_SONGS_URI, "spotify:track:b", LIKED_SONGS_URI, "spotify:track:a", "spotify:album:x"]
        .map(|uri| RecentItem { uri: uri.into(), ..Default::default() })
        .into();
    assert_eq!(playing_now(&items, "spotify:track:a", LIKED), Some(0), "the last play of the song");
    assert_eq!(playing_now(&items, "spotify:track:new", LIKED), Some(1), "the list when the song is not there");
    assert_eq!(playing_now(&items, "spotify:track:new", ""), None);
    assert_eq!(playing_now(&items, "", ""), None);
}
#[test]
fn a_page_with_missing_fields_shows_only_what_is_known() {
    let tracks = vec![Track { uri: "spotify:track:x".into(), ..Default::default() }];
    let page = Page::Album(AlbumPage { tracks, ..Default::default() });
    let h = Head::of(&page).unwrap();
    assert_eq!(h.title, "Untitled");
    assert_eq!(h.facts, ["1 song"]);
    let owned = |owner: &str| Page::List(PlaylistPage { title: "Mix".into(), owner: owner.into(), ..Default::default() });
    assert_eq!(Head::of(&owned("Loop Collective")).unwrap().owner, "Loop Collective");
    assert_eq!(Head::of(&owned("31abcdefghijklmnopqrstuvw0xy")).unwrap().owner, "");
    assert!(Head::of(&owned("You")).unwrap().own);
}
#[test]
fn a_day_reads_like_one() {
    assert_eq!(day("2026-12-02T19:00:00Z", false), "December 2");
    assert_eq!(day("2024-01-31", true), "January 31, 2024");
    assert_eq!(day("2026-13-02", false), "");
    assert_eq!(day("", true), "");
}
#[test]
fn page_bars_drag_beside_tracks_and_partial_covers() {
    use rust_glass::input::Event::{PointerDown, PointerMoved, PointerUp};
    for (skin, search, margin, bar) in [
        (Skin::Glass, false, 0., 12.),
        (Skin::Spotify, false, 48., 0.),
        (Skin::Spotify, true, 0., 24.),
        (Skin::Apple, false, 0., 32.),
    ] {
        let mut ctx = Context::new();
        let area = rect(100., 0., 420., 300.);
        let right = area.right() + bar;
        let mut y = 0.;
        let mut first = None;
        let events = [None, Some(PointerMoved(vec2(right - 4., 25.))), Some(PointerDown),
            Some(PointerMoved(vec2(right - 4., 140.))), Some(PointerUp)];
        for (frame, event) in events.iter().enumerate() {
            ctx.theme.scroll_bars = frame != 0;
            ctx.begin_frame(vec2(640., 300.), 1.25, frame as f64 / 60., event.as_slice());
            region(&mut ctx, "content", area, |ui| {
                ui.clip = area.expand2(vec2(bar, 0.));
                let scroll = ScrollArea::new().content_width(area.width() - 2. * margin);
                scroll_page(ui, scroll, skin, search, |ui| {
                    let bleed = shelf_bleed(ui, skin);
                    let track = row(ui, 1200.);
                    assert!(track.right() + bleed.1 <= right - 10., "{skin:?} {search}");
                    assert_eq!(*first.get_or_insert(track.width()), track.width());
                });
                y = scroll_offset(ui, "scroll").y;
            });
            ctx.end_frame();
        }
        assert!(y > 100., "{skin:?} {search}: {y}");
    }
}
#[test]
fn the_flying_cover_lands_where_the_head_draws_it() {
    let body = rect(328., 0., 988., 844.);
    assert_eq!(Desk::hero_slot_in(body, 24., false), rect(328., 24., HEAD, HEAD));
    // The Spotify page centers its column, so the cover sits 48 points in.
    let spotify = Desk::hero_slot_in(body, 24., true);
    assert_eq!(spotify, rect(328. + 48., 24., 208., 208.));
    // A very wide page keeps its left edge.
    let wide = rect(0., 0., PAGE + 200., 900.);
    assert_eq!(Desk::hero_slot_in(wide, 0., false).left(), 0.);
    assert_eq!(Desk::hero_slot_in(rect(0., 0., TIGHT - 1., 500.), 0., false).width(), TIGHT_HEAD);
}
#[test]
fn card_library_item_accepts_only_saveable_kinds() {
    let card = |uri: &str, subtitle: &str| Card {
        uri: uri.into(),
        kind: EntityKind::Other,
        title: "Title".into(),
        subtitle: subtitle.into(),
        release_date: String::new(),
        art: ImageSet::default(),
        color: None,
        round: false,
        track: None,
    };
    let playlist = card_library_item(&card("spotify:playlist:abc", "<b>Spotify</b>")).unwrap();
    assert_eq!(playlist.kind, LibraryKind::Playlist);
    assert_eq!(playlist.subtitle, "Spotify");
    assert_eq!(card_library_item(&card("spotify:album:1", "")).unwrap().kind, LibraryKind::Album);
    assert_eq!(card_library_item(&card("spotify:artist:1", "")).unwrap().kind, LibraryKind::Artist);
    assert_eq!(card_library_item(&card("spotify:show:1", "")).unwrap().kind, LibraryKind::Show);
    assert_eq!(card_library_item(&card("spotify:audiobook:1", "")).unwrap().kind, LibraryKind::Audiobook);
    assert_eq!(card_library_item(&card("spotify:episode:1", "")).unwrap().kind, LibraryKind::Episode);
    assert!(card_library_item(&card("spotify:track:1", "")).is_none());
    assert!(card_library_item(&card("spotify:user:1", "")).is_none());
    assert!(card_library_item(&card(LIKED_SONGS_URI, "")).is_none());
    assert!(card_library_item(&card("", "")).is_none());
}
