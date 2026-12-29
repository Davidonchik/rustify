//! The Apple Music version of the window: a sidebar along the left edge, the page next to it in the
//! color of its cover, and the player as a capsule of glass that floats over the page. Sizes are
//! those of Music on macOS, in points. Menus and dialogs are shared with the other versions and
//! look at [`css::apple`] where they differ.
use super::*;
use changes::Change;
use library::Rows;
use menus::Menu;
use pages::{is_liked, Head};
use rust_glass::widgets::scroll::{restore_scroll_offset, scroll_offset, scroll_position};
use rust_glass::{accessibility::Role, geometry::lerp, paint::Feather};
use std::{borrow::Cow, hash::Hash, rc::Rc};

/// What this theme lets people change.
pub const SETTINGS: &[appearance::Setting] = &[
    appearance::Setting::own("appearance", "Light or dark", Desk::light_or_dark),
    appearance::Setting::own("glass", "Glass", Desk::glass_settings),
    appearance::Setting::switch("spotify-player", "Bring back the Spotify player", false)
        .note("The panel on the right also shows the song that plays with its lyrics, artist and credits. The lyrics button opens the big player."),
];
/// The blue of the system, which Music has for its symbols, in dark windows and in light ones.
pub const BLUE: Color = Color::hex(0x0091ff);
pub const BLUE_LIGHT: Color = Color::hex(0x0088ff);
/// Behind the entry that is picked in a list, in the same order.
const PICKED: [Color; 2] = [Color::hex(0x0059d1), Color::hex(0x0064e1)];
pub fn picked_color(bright: bool) -> Color {
    PICKED[bright as usize]
}
/// The page where no cover lends it a color.
pub const PAGE: Color = Color::hex(0x1f1f1f);
/// From the edge of the page to what is on it.
pub const PAD: f32 = 35.;
pub const SIDE: f32 = 200.;
/// Height of an entry in the sidebar.
const LINE: f32 = 32.;
/// Middle of the line with the traffic lights and the buttons of the page.
const TOOLS: f32 = 26.;
/// Where a page begins. The tools float over what scrolls below them.
pub const TOP: f32 = 53.;
const BAR: (f32, f32) = (738., 53.);
const BAR_LIFT: f32 = 20.;
/// Width of the volume in the player when it is open, and its height.
const LOUD: (f32, f32) = (150., 40.);
/// How much of the song in the player is seen behind the time.
const TRACE: f32 = 0.36;
/// The player keeps this much next to the sheet on the right, which ends above it otherwise.
const PLAYER_MIN: f32 = 460.;
/// How that sheet slides over the page.
const SHEET: Tuning = Tuning::new(0.35, 1.);
/// How much the picture of an artist is blurred at its lower end, and all of it before it is gone.
pub const PHOTO_BLUR: f32 = 72.;
/// Of a cover that goes on below the sidebar.
pub const COVERS_BLUR: f32 = 53.5;
/// Of what is seen through the sidebar and the sheet on the right.
const VEIL_BLUR: f32 = 108.;
/// The narrowest tile of a genre before a row has fewer of them.
const GENRE_WISH: f32 = 190.;
/// How tall these tiles are, and the width below which three in a row get smaller as a whole.
pub const GENRE_TILE: Vec2 = vec2(160., 96.);
const GENRE_GAP: f32 = 12.;
/// Between two buttons in the head of a page.
const STEP: f32 = 46.;
/// How tall the buttons for AutoPlay and Crossfade are.
pub const PILLS: f32 = 36.;
/// From this width on the songs of a record stand next to its cover on the page of artists.
const RECORD_WIDE: f32 = 540.;
/// Above the songs of a record there: its title and year.
const RECORD_HEAD: f32 = 60.;
/// How high the records of an artist are thought to be until they were seen.
const ARTIST_USUAL: f32 = 420.;
/// Stands for all artists where one can be picked.
const ALL: &str = "all";

#[derive(Default)]
pub struct State {
    /// How tall the two lists of the queue are at the end of a longer page.
    pub lists: [f32; 2],
    /// When the page New was last asked for, in the time of the app.
    pub new_at: f64,
    /// Whether the system has light windows, and when that was looked up.
    system: Option<(bool, f64)>,
    /// Color of the last page that was there, which stays while the next one loads.
    pub tint: Option<Color>,
    /// The artist whose picture is shown, and since when.
    photo: Option<(String, f64)>,
    /// How much of the page that was left is still seen while the next one comes, and how far that
    /// page is scrolled.
    pub held: f32,
    pub held_scroll: f32,
    /// How much of the sidebar has the picture of an artist below it.
    pictured: f32,
    /// Where the page ends on the right: at the sheet, or at the edge of the window.
    pub free: f32,
    /// Whether the field that searches Spotify is above the page, and not only its symbol or nothing.
    pub asks: bool,
    /// Width of the sheet, which the listener can pull.
    wide: f32,
    /// Where the sheet begins, also in a narrow window, where the page does not end there.
    pub sheet: f32,
    /// The page makes room for the sheet. While the next page loads this stays as it was.
    fits: bool,
    room: Room,
    /// Where the page that is left is drawn, and the room it has.
    left: (Rect, Room),
    /// Where the grids of the page are scrolled to, see [`Desk::keep_grids`].
    grids: Grids,
    /// Whether the window is light in this frame.
    pub bright: bool,
    /// What the songs of the page are filtered by, and which page that is.
    pub find: String,
    find_on: Option<Route>,
    /// The field for that was asked for where only its symbol has room.
    find_asked: bool,
    /// The field gets the keyboard in this frame.
    find_focus: bool,
    /// How much of what the page says about itself is in its head, and not below that.
    about_up: f32,
    /// The button for sharing has no room at the top of the page, so the menu next to it has it.
    pub share_folded: bool,
    /// Shuffle and repeat have no room in the player, so its menu has them.
    pub transport_folded: bool,
    /// The page shows only the songs that are liked.
    pub loved: bool,
    /// Which kind of records was picked for an artist, by the page.
    kinds: HashMap<Route, &'static str>,
    /// The artist picked on the page of artists.
    artist: String,
    /// Those that were picked before, to go back to, and those to go forward to. The page itself is as
    /// many times in a row in the history.
    artists: [Vec<String>; 2],
    /// The line picked in a list of songs: the list, the song and its place there.
    pub line: Option<(String, String, usize)>,
    /// The song to pick on the record that opens: the record and the song.
    pub mark: Option<(String, String)>,
    /// How high a record or an artist was there, without what is around it.
    tall: HashMap<String, f32>,
    /// Pages that are shown as parts of this one, in this frame.
    pub wants: Vec<Route>,
    /// When the current audio load began, so the spinner only appears after a 1s stall.
    loading_since: Option<f64>,
}

#[cfg(all(test, feature = "lab"))]
impl State {
    /// Whether the line at `i` is the one that is picked.
    pub fn line_is(&self, i: usize) -> bool {
        self.line.as_ref().is_some_and(|l| l.2 == i)
    }
}

/// An entry of the sidebar, see [`Desk::side_group`].
struct SideEntry {
    /// What it is called in the saved order: the URI, or the English label.
    key: String,
    icon: Icon,
    face: Option<ImageSet>,
    label: String,
    /// What plays while the entry has the mark for that.
    list: Option<String>,
    on: bool,
    route: Route,
    /// The entry of the library that its menu is about, and the list with it.
    item: Option<(Rc<Vec<LibraryItem>>, usize)>,
}
impl SideEntry {
    fn menu(&self) -> Option<Menu> {
        self.item.as_ref().map(|(all, n)| Menu::library_item(&all[*n]))
    }
}
impl Hash for SideEntry {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.key.hash(h)
    }
}
/// Pages that only this version has. They are made of the library and need nothing from the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    New,
    Radio,
    Added,
    Artists,
    Albums,
    Songs,
    Playlists,
}
impl Place {
    const ALL: [(Self, &'static str); 7] = [
        (Self::New, "apple:new"),
        (Self::Radio, "apple:radio"),
        (Self::Added, "apple:added"),
        (Self::Artists, "apple:artists"),
        (Self::Albums, "apple:albums"),
        (Self::Songs, "apple:songs"),
        (Self::Playlists, "apple:playlists"),
    ];
    pub fn of(r: &Route) -> Option<Self> {
        let Route::Cards(id) = r else { return None };
        Self::ALL.iter().find(|p| p.1 == id).map(|p| p.0)
    }
    pub fn route(self) -> Route {
        Route::Cards(Self::ALL.iter().find(|p| p.0 == self).map_or("", |p| p.1).into())
    }
}

/// Size of the cover in the head of a page that is `w` wide.
fn cover_size(w: f32) -> f32 {
    // On the narrowest pages it leaves the buttons next to it the room that they need.
    if w < 640. { (w * 0.35).clamp(120., 170.) } else if w < 800. { 220. } else { 270. }
}
/// How wide the button that plays a page is, and how far it and the round ones next to it are apart, where
/// `rounds` of those share `w` with it. `word` is how wide its label is. First that button gives way, then
/// the space, and where the label has no room at all (the last value) only its symbol is left.
fn action_sizes(w: f32, rounds: usize, word: f32) -> (f32, f32, bool) {
    const ROUND: f32 = 36.;
    const GAP: (f32, f32) = (4., 10.);
    let n = rounds as f32;
    let least = word + 34.;
    let rest = w - n * ROUND;
    if rest >= least + n * GAP.0 {
        let play = (rest - n * GAP.1).clamp(least, (word + 60.).max(130.));
        (play, ((rest - play) / n.max(1.)).clamp(GAP.0, GAP.1), false)
    } else {
        (ROUND, ((rest - ROUND) / n.max(1.)).clamp(GAP.0, GAP.1), true)
    }
}
/// What a page says about itself, on lines of some width: the first line, or all of it with room for the
/// button at the end of the last one.
struct About {
    short: Rc<rust_glass::text::TextLayout>,
    whole: Rc<rust_glass::text::TextLayout>,
    /// Height of a line, and width of the lines next to the button.
    one: f32,
    words: f32,
    /// Width of the button. Nothing where one line is enough.
    link: f32,
}
impl About {
    const SIZE: f32 = 13.;
    fn of(ui: &mut Ui, s: &str, w: f32) -> Self {
        let one = ui.layout_text("A", &TextStyle::new(Self::SIZE)).size.y;
        let line = ui.layout_text(s, &TextStyle::new(Self::SIZE).wrap(w));
        if line.size.y < one * 1.5 {
            return Self { short: line.clone(), whole: line, one, words: w, link: 0. };
        }
        let link = [tr("Show more"), tr("Show less")].map(|l| ui.ctx.measure(l, Self::SIZE, Weight::Semibold).x).into_iter().fold(0., f32::max) + 2.;
        let words = (w - link - 14.).max(80.);
        let whole = ui.layout_text(s, &TextStyle::new(Self::SIZE).wrap(words));
        Self { short: clamp(ui, s, Self::SIZE, Weight::Regular, words, 1), whole, one, words, link }
    }
    /// How high it is while `t` of it is open.
    fn height(&self, t: f32) -> f32 {
        lerp(self.short.size.y, self.whole.size.y, t)
    }
}
/// What of the tools at the top of a page has room, see [`tool_places`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tools {
    /// How wide the field can be, and how far the tools are apart.
    field: f32,
    gap: f32,
    share: bool,
    previews: bool,
}
impl Tools {
    /// The glass with the buttons for the page itself.
    fn wide(self) -> f32 {
        match (self.previews, self.share) {
            (true, true) => 109.,
            (true, false) | (false, true) => 74.,
            _ => 36.,
        }
    }
}
/// Shares `room` between the field to find something, the button that sorts, and those for the page itself:
/// `page` is nothing without them, and otherwise whether there are previews and whether it can be shared.
fn tool_places(room: f32, field: bool, sort: bool, page: Option<(bool, bool)>) -> Tools {
    const GAP: (f32, f32) = (3., 8.);
    let [symbol, sort_w] = [field, sort].map(|there| if there { 36. } else { 0. });
    let count = [field, sort, page.is_some()].into_iter().filter(|there| *there).count().max(1) as f32;
    let least = sort_w + symbol + count * GAP.0;
    let mut t = Tools { field: 0., gap: GAP.1, share: page.is_some_and(|p| p.1), previews: page.is_some_and(|p| p.0) };
    if t.previews && least + t.wide() > room {
        t.previews = false
    }
    if t.share && least + t.wide() > room {
        t.share = false
    }
    let rest = room - sort_w - if page.is_some() { t.wide() } else { 0. };
    t.gap = ((rest - symbol) / count).clamp(GAP.0, GAP.1);
    t.field = if field { rest - count * t.gap } else { 0. };
    t
}
/// Room for the transport in a player that is `w` wide: how much of its usual space there is between the
/// buttons, and whether shuffle and repeat fit at all. The song keeps some room for its name.
fn transport_room(w: f32) -> (f32, bool) {
    (((w - 530.) / 70.).clamp(0., 1.), w >= 530.)
}
/// Where that cover is while the page is not scrolled.
pub fn hero_slot(body: Rect, inset: f32) -> Rect {
    let z = cover_size(body.width());
    rect(body.left() + 7., body.top() + inset, z, z)
}
/// Width of the column with the artists on a page that is `w` wide. `own` is what the listener gave it,
/// or 0.
fn artists_width(own: f32, w: f32) -> f32 {
    if own > 0. { own.min(w * 0.45).clamp(150., 480.).round() } else { (w * 0.3).clamp(190., 300.).round() }
}
/// Where the head of an artist ends, with the name and the buttons on the picture, on a page of this
/// width. Measured in Music at 624, 824, 1020 and 1296 points. The height of the window changes nothing.
fn artist_head(wide: f32) -> f32 {
    (wide * 0.3446 + 224.5).round()
}
/// The columns with the newest release and the top songs: how many there are and how far apart.
fn song_columns(w: f32) -> f32 {
    ((w - 2.) / 310.).floor().max(1.)
}
/// How far those are apart, for a number of them that may be on its way to the next one.
fn song_pitch(w: f32, n: f32) -> f32 {
    (w - 2. * (n - 1.).clamp(0., 1.)) / n
}
/// The covers in the shelves of an artist: as many as fit, and the next one begins to show.
fn record_columns(w: f32) -> f32 {
    ((w - 2.) / 190.).floor().max(1.)
}
fn record_size(w: f32, n: f32, gap: f32) -> f32 {
    (w - 2.) / n - gap
}
/// What the sheet on the right does to the width of the page next to it.
#[derive(Clone, Copy, Debug, Default)]
struct Room {
    /// How wide the page is without the sheet, and how much narrower next to it. That is nothing where the
    /// sheet lies on the page.
    whole: f32,
    gives: f32,
    /// How far the sheet is out, and whether it is on its way there.
    out: f32,
    opens: bool,
}
impl Room {
    /// The width of a page that is `w` wide now without the sheet, and next to it.
    fn ends(self, w: f32) -> [f32; 2] {
        // Not from `w`, which is on whole pixels and would shake what is measured by it.
        if self.gives > 0. { [self.whole, self.whole - self.gives] } else { [w, w] }
    }
    /// Between the two, as far as the sheet is out. What changes in steps with the width goes straight
    /// from one end to the other this way, and not up and down at each step in between.
    fn between(self, [shut, open]: [f32; 2]) -> f32 {
        lerp(shut, open, self.out)
    }
    fn at(self, w: f32, f: impl Fn(f32) -> f32) -> f32 {
        self.between(self.ends(w).map(f))
    }
    /// The end that the sheet goes to.
    fn target<T>(self, [shut, open]: [T; 2]) -> T {
        if self.opens { open } else { shut }
    }
    /// The number of columns `n` at both ends. When the window changes its size they get more or fewer
    /// little by little too.
    fn columns(self, ctx: &mut Context, key: &str, w: f32, n: fn(f32) -> f32) -> [f32; 2] {
        let mut end = 0;
        self.ends(w).map(|w| {
            end += 1;
            ctx.animate(Id::new(("apple-columns", key, end)), n(w), SHEET).max(1.)
        })
    }
}
/// The way of the plays of a song from the end of its line to below its title, `t` of it done: how far
/// they are down, and how far to the left. They are below the title before they come to it.
fn plays_way(t: f32) -> [f32; 2] {
    [t / 0.6, (t - 0.25) / 0.75].map(|t| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    })
}
/// The place of a cell of a grid with `cols` columns: the column and the line.
fn cell(i: usize, cols: usize) -> Vec2 {
    vec2((i % cols) as f32, (i / cols) as f32)
}
/// The columns of a grid that is `whole` wide next to a sheet of `side`, and how wide they are there. They
/// fill what is left of the page, as close as can be to the `z` that `cols` of them have without the sheet.
fn columns_beside(whole: f32, side: f32, cols: usize, z: f32, gap: f32) -> (usize, f32) {
    let open = (whole - side).max(1.);
    let n = (((open + gap) / (z + gap)).round() as usize).clamp(1, cols);
    (n, (open + gap) / n as f32 - gap)
}
/// How many tiles of genres stand in a row on a page of this width, and how wide they are.
fn genre_columns(w: f32, gap: f32) -> (usize, f32) {
    let n = (((w + gap) / (GENRE_WISH + gap)).floor() as usize).clamp(3, 5);
    (n, ((w + gap) / n as f32 - gap).max(1.))
}
/// Whether a page gets narrower next to the sheet. Nothing for one that is not there yet.
fn makes_room(route: &Route, page: Option<&Page>) -> Option<bool> {
    match Place::of(route) {
        Some(place) => Some(place == Place::Songs),
        None if *route == Route::Settings => Some(false),
        None => page.map(|p| matches!(p, Page::Browse(_) | Page::Genre(_) | Page::Search(_) | Page::Artist(_) | Page::Records(_) | Page::Album(_) | Page::List(_) | Page::Track(_) | Page::Show(..) | Page::Episode(_) | Page::Files(_))),
    }
}
/// The best match of a search and the songs next to it on a page of this width: how wide the first one is
/// and how far they are apart. The card gives way first and then the space. Only after that the songs lose
/// a column.
fn search_split(w: f32) -> (f32, f32) {
    // The number and the cover, the heart, the time and the menu, and two columns.
    const SONGS: f32 = 92. + 145. + TITLE_COLUMN + COLUMN;
    let card = (w - 24. - SONGS).clamp(168., 296.);
    (card, (w - card - SONGS).clamp(12., 24.))
}
/// The first cell in view of a grid with `n` of them. It is `n` where all of them are above the view.
#[derive(Clone, Copy, Debug)]
struct Kept {
    first: usize,
    n: usize,
    cols: [usize; 2],
    step: [f32; 2],
}
impl Kept {
    /// How far below the top of the grid that cell is with the sheet as far `out`.
    fn y(self, out: f32) -> f32 {
        let line = |cols: usize| if self.first >= self.n { self.n.div_ceil(cols) } else { self.first / cols } as f32;
        lerp(line(self.cols[0]) * self.step[0], line(self.cols[1]) * self.step[1], out)
    }
}
#[derive(Default)]
struct Grids {
    route: Option<Route>,
    out: f32,
    /// From the top of the page to its end, and how many of them were drawn in this frame.
    all: Vec<Kept>,
    drawn: usize,
}
/// Size of an artist in a shelf of them.
const FACE: f32 = 154.;
/// Height of that part without a picture, where the name stands close to the top.
const BARE_HEAD: f32 = 179.;
/// Above the first song of a disc: its number, the first one closer to what is above.
const DISC: f32 = 46.;
const FIRST_DISC: f32 = 36.;
/// Where the discs of an album begin among its songs. Nothing for an album that has only one.
fn disc_starts(discs: impl Iterator<Item = u32>) -> Vec<usize> {
    let mut last = None;
    let starts: Vec<usize> = discs.enumerate().filter(|(_, d)| last.replace(*d) != Some(*d)).map(|(i, _)| i).collect();
    if starts.len() > 1 { starts } else { Vec::new() }
}
/// Room that the lines of the first `n` discs take.
fn disc_room(n: usize) -> f32 {
    if n == 0 { 0. } else { FIRST_DISC + DISC * (n - 1) as f32 }
}
/// The title of a record. What is not an album says so, as in Music.
fn record_title(title: &str, facts: Option<&ReleaseFacts>) -> String {
    match facts.map(|f| f.kind.as_str()) {
        Some(kind @ ("Single" | "EP")) if !title.to_lowercase().ends_with(&format!(" {}", kind.to_lowercase())) => format!("{title} - {}", tr(kind)),
        _ => title.to_owned(),
    }
}
/// Records of an artist, whose name says nothing on their own page: with the year below.
fn record_cards<'a>(p: &ArtistPage, cards: impl Iterator<Item = &'a Card>) -> Vec<Card> {
    cards
        .map(|c| {
            let facts = p.releases.get(&c.uri);
            let when = facts.and_then(|f| f.year).or_else(|| year(&c.subtitle));
            Card { title: record_title(&c.title, facts), subtitle: when.map_or_else(String::new, |y| y.to_string()), ..c.clone() }
        })
        .collect()
}
/// What the page of an artist shows on its shelves, and its biography without markup.
struct ArtistCards {
    /// Albums, singles and compilations.
    records: [Vec<Card>; 3],
    guest: Vec<Card>,
    bio: String,
}
/// The records of an artist by kind, where there are any. The `first` ones are of all kinds.
fn kinds<'a>(p: &'a ArtistPage, first: (&'static str, Vec<&'a Card>)) -> Vec<(&'static str, Vec<&'a Card>)> {
    let own = [("Albums", &p.albums), ("Singles & EPs", &p.singles), ("Compilations", &p.compilations)];
    std::iter::once(first).chain(own.map(|(label, cards)| (label, cards.iter().collect()))).filter(|k| !k.1.is_empty()).collect()
}
/// The places of these records in the order that is chosen for them. Those of the same day keep the order
/// that Spotify gives them, in both directions.
fn records_in_order(p: &ArtistPage, cards: &[&Card], order: CardOrder) -> Vec<usize> {
    let day = |c: &Card| p.releases.get(&c.uri).map(|f| (f.year, &f.date));
    let names: Vec<String> = if order.key == LibrarySort::Name { cards.iter().map(|c| c.title.to_lowercase()).collect() } else { Vec::new() };
    let mut places: Vec<usize> = (0..cards.len()).collect();
    places.sort_by(|&x, &y| {
        let by = if names.is_empty() { day(cards[x]).cmp(&day(cards[y])) } else { names[x].cmp(&names[y]) };
        if order.desc { by.reverse() } else { by }
    });
    places
}
/// A record with its year and its kind below the title, or `when` instead of the year.
fn dated_record(p: &ArtistPage, c: &Card, when: Option<&str>) -> Card {
    let facts = p.releases.get(&c.uri);
    let kind = tr(facts.map_or("Album", |f| f.kind.as_str()));
    let when = when.map(str::to_owned).or_else(|| facts.and_then(|f| f.year).or_else(|| year(&c.subtitle)).map(|y| y.to_string()));
    Card { subtitle: when.map_or(kind.to_owned(), |w| format!("{w} · {kind}")), ..c.clone() }
}
/// Where the lower part of an artist picture begins to soften into the page, in parts of its width.
const PHOTO_BLUR_START: f32 = 0.385;
/// How tall the picture is, in parts of its width.
const PHOTO_TALL: f32 = 0.655;
/// How much of the way of the page it goes.
const PHOTO_SLOWER: f32 = 0.4;
/// Between these places of the page all of the picture is blurred more and more and goes over into the
/// color of the page. Before it stays as it is. Both change evenly, and depend on no size.
const PHOTO_GOES: (f32, f32) = (180., 380.);
/// Categories of Home. Their names come in the language of the app, and these do not.
const MUSIC: &str = "music-chip";
const PODCASTS: &str = "podcasts-chip";
/// The shelves with new music that Spotify has on Home and in its music category: the releases of each
/// Friday for the listener, playlists with new music, and new music for the listener. Their titles come in
/// the language of the app as well.
const NEW_MUSIC: [&str; 3] = [
    "spotify:section:0JQ5DAKjwZmJ0lVR7e0D2E",
    "spotify:section:0JQ5DAnM3wGh0gz1MXnukA",
    "spotify:section:0JQ5DAnM3wGh0gz1MXnukB",
];
/// The recommended stations, which are only in the music category.
const STATIONS: [&str; 1] = ["spotify:section:0JQ5DAnM3wGh0gz1MXnu3R"];
/// The shelves of these pages that are at one of the `places`, each of them once.
fn shelves_at<'a>(pages: impl IntoIterator<Item = &'a Page>, places: &[&str]) -> Vec<&'a HomeSection> {
    let mut out: Vec<&HomeSection> = Vec::new();
    for page in pages {
        let Page::Home(h) = page else { continue };
        for s in h.sections.iter().filter(|s| places.contains(&s.uri.as_str()) && !s.cards.is_empty()) {
            if !out.iter().any(|x| x.uri == s.uri) {
                out.push(s)
            }
        }
    }
    out
}
/// The shelves of Home below the first one. Spotify gives a single recommendation a shelf of its own
/// and shows it as a wide card. Several of those share one shelf here, which is called `made`, and so
/// do shelves with the same title.
fn home_rows<'a>(sections: &'a [HomeSection], made: &'a str) -> Vec<HomeRow<'a>> {
    let single = |s: &HomeSection| s.cards.len() == 1 && !s.recent;
    let gather = sections.iter().filter(|s| single(s)).count() > 1;
    let mut rows: Vec<HomeRow> = Vec::new();
    for s in sections {
        let gathered = gather && single(s);
        let title = if gathered { made } else { &s.title };
        match rows.iter_mut().find(|r| r.title.eq_ignore_ascii_case(title)) {
            Some(row) => {
                row.all = None;
                for c in &s.cards {
                    if !row.cards.iter().any(|x| x.uri == c.uri) {
                        row.cards.to_mut().push(c.clone())
                    }
                }
            }
            None => rows.push(HomeRow { title, cards: Cow::Borrowed(&s.cards), all: Route::whole(s).filter(|_| !gathered).map(|r| (r, s.total)) }),
        }
    }
    rows
}
/// One of those shelves. Spotify has no page with `all` of one that was put together here.
struct HomeRow<'a> {
    title: &'a str,
    cards: Cow<'a, [Card]>,
    all: Option<(Route, usize)>,
}
/// What stands in a list of songs between the title and the time.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Columns {
    /// The album, and when each song was added.
    Dated,
    /// Only the album, where nobody knows that.
    List,
    /// Only the artist, on an album.
    Record,
    /// The artist and how often each song was played, on an album that says so.
    Plays,
}
impl Columns {
    /// Whether there is nothing behind the second one.
    fn two(self) -> bool {
        matches!(self, Self::List | Self::Record)
    }
    fn record(self) -> bool {
        matches!(self, Self::Record | Self::Plays)
    }
}
/// Where the title and the next column end in a list of songs with `free` points for its columns, as shares
/// of that. `saved` is what the listener chose. No column gets too narrow to be read, and the third one
/// always has the `words` points that what stands in it needs.
fn column_cuts(saved: [f32; 2], kind: Columns, free: f32, words: f32) -> [f32; 2] {
    let usual = match kind {
        Columns::Dated => [0.5, 0.845],
        Columns::List => [0.6, 1.],
        Columns::Record => [0.62, 1.],
        Columns::Plays => [0.55, 0.86],
    };
    // The whole width was saved where there was no third column.
    let pick = |n: usize| if saved[n].is_finite() && saved[n] > 0. && saved[n] < 1. { saved[n] } else { usual[n] };
    let (a, b) = (pick(0), pick(1));
    let least = (COLUMN / free.max(1.)).min(0.3);
    if kind.two() {
        return [a.clamp(least, 1. - least), 1.];
    }
    let words = (words / free.max(1.)).min(0.4);
    // Rounding can put one limit a hair behind the other.
    let a = a.clamp(least, (1. - least - words).max(least));
    let end = 1. - words;
    [a, b.clamp((a + least).min(end), end)]
}
/// The least a column with names gets, and what the title keeps before the next one is there.
const COLUMN: f32 = 96.;
const TITLE_COLUMN: f32 = 104.;
/// Tracks whether a loading state has lasted at least `limit` seconds.
/// Returns `(stalled, remaining_until_limit)` so callers can schedule one deadline wake-up.
fn stall_after(loading: bool, since: &mut Option<f64>, now: f64, limit: f64) -> (bool, Option<f64>) {
    if !loading {
        *since = None;
        return (false, None);
    }
    let start = *since.get_or_insert(now);
    let elapsed = (now - start).max(0.0);
    if elapsed >= limit {
        (true, None)
    } else {
        (false, Some((limit - elapsed).max(0.001)))
    }
}

/// The first year named in `s`, such as "2024 • Album".
fn year(s: &str) -> Option<u32> {
    s.split(|c: char| !c.is_ascii_digit()).find(|n| n.len() == 4).and_then(|n| n.parse().ok())
}
/// A cover's color as a page: as dark as white text needs, and never quite black. With the `light` look it is
/// brighter and paler.
fn page_color(hex: u32, light: bool) -> Color {
    /// So bright may such a page be there, or gray text on it could not be read. Yellow and green get there
    /// long before blue does.
    const MOST: f32 = 0.15;
    let (hue, sat, value) = Color::hex(hex).to_hsv();
    if !light {
        return Color::from_hsv(hue, sat.min(0.72), (value * 0.5).clamp(0.1, 0.3));
    }
    let c = Color::from_hsv(hue, sat.min(0.72) * 0.8, (value * 0.88).clamp(0.35, 0.55));
    let seen = luminance(c);
    // The channels are about the 2.2th root of the light they give.
    if seen > MOST { c.lerp(Color::BLACK, 1. - (MOST / seen).powf(1. / 2.2)) } else { c }
}
/// How bright a color is seen, from 0 to 1.
fn luminance(c: Color) -> f32 {
    0.2126 * c.r.powf(2.2) + 0.7152 * c.g.powf(2.2) + 0.0722 * c.b.powf(2.2)
}

/// The bars of the icon of the app as a plain symbol, where Music shows that of Apple while nothing plays.
fn app_mark(ui: &mut Ui, a: Rect) {
    // The proportions of the app icon: 500 wide and 460 tall.
    let k = a.width() / 600.;
    let mid = a.center();
    for (n, tall) in [180., 330., 460., 270., 150.].into_iter().enumerate() {
        let x = (n as f32 - 2.) * 110. * k;
        ui.painter().fill(Rect::from_center_size(mid + vec2(x, 0.), vec2(60., tall) * k), 30. * k, Color::white(0.5))
    }
}
/// A symbol without a button around it, as in the bars of Music.
#[allow(clippy::too_many_arguments)]
pub fn glyph(ui: &mut Ui, key: impl Hash, at: Vec2, size: f32, i: Icon, label: &str, rest: f32, on: bool) -> Response {
    let a = Rect::from_center_size(at, Vec2::splat((size + 8.).max(28.)));
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP).clamp(0., 1.);
    let stays = menus::button_stays(ui.ctx, r.id, a);
    // Those with a menu stand in a circle under the pointer.
    let circle = if matches!(i, Icon::Ellipsis | Icon::Plus) { 0.115 * h * stays } else { 0. };
    if circle > 0.001 {
        ui.painter().fill(Rect::from_center_size(at, Vec2::splat(a.width().min(30.))), Corner::Capsule, Color::white(circle))
    }
    if matches!(i, Icon::Shuffle | Icon::SmartShuffle) {
        sparks::when_changed(ui.ctx, r.id, i, on)
    }
    let c = Color::white(lerp(rest, 1., h)).lerp(accent_color(), t).fade(stays);
    if !sparks::draw(ui, r.id, at, size * (1. - 0.1 * d), i, c, c) {
        ui.painter().icon(at, size * (1. - 0.1 * d), i, c)
    }
    if r.hovered && stays >= 1. && !label.is_empty() {
        tooltip(ui.ctx, r.id, a, label)
    }
    r
}
/// Size of a symbol in the sidebar. Ours fill their square less than those of Music, each by another
/// amount, so that they come out as large as there.
fn side_icon(i: Icon) -> f32 {
    match i {
        Icon::Broadcast => 24.,
        Icon::Search | Icon::AlbumStack => 21.5,
        Icon::HomeOutline | Icon::GridOutline => 21.,
        Icon::Clock | Icon::Lyrics => 20.,
        _ => 20.5,
    }
}
/// A round button with a symbol.
pub fn round(ui: &mut Ui, key: impl Hash, at: Vec2, z: f32, i: Icon, label: &str, on: bool) -> bool {
    let a = Rect::from_center_size(at, Vec2::splat(z));
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP).clamp(0., 1.);
    let stays = menus::button_stays(ui.ctx, r.id, a);
    ui.painter().fill(a.shrink(d * 1.5), Corner::Capsule, Color::white((0.12 + 0.08 * h) * stays));
    let size = z
        * match i {
            Icon::InfoMark => 0.57,
            Icon::Ellipsis => 0.7,
            _ => 0.46,
        };
    let c = text_color().lerp(accent_color(), t).fade(stays);
    if !sparks::draw(ui, r.id, at, size, i, c, accent_color()) {
        ui.painter().icon(at, size, i, c)
    }
    if r.hovered && stays >= 1. {
        tooltip(ui.ctx, r.id, a, label)
    }
    if r.clicked() {
        sparks::start(ui.ctx, r.id, i)
    }
    r.clicked()
}
/// A symbol in the glass at the top of a page. Under the pointer there is a light circle behind it, `z`
/// wide.
fn tool(ui: &mut Ui, key: &str, a: Rect, z: f32, i: Icon, label: &str) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let stays = menus::button_stays(ui.ctx, r.id, a);
    let lit = ui.ctx.animate_bool(r.id.with("lit"), r.held, Tuning::SNAP).clamp(0., 1.);
    ui.painter().fill(Rect::from_center_size(a.center(), Vec2::splat(z)), Corner::Capsule, Color::white((0.115 * h).max(0.14 * lit) * stays));
    let size = if i == Icon::Share { 22. } else { 21. };
    ui.painter().icon(a.center(), size, i, Color::white(lerp(0.9, 1., h.max(lit)) * stays));
    if r.hovered && stays >= 1. {
        tooltip(ui.ctx, r.id, a, label)
    }
    r.clicked()
}
/// Glass for buttons in a corner of the big player. Its shadow follows the colors that drift below it. That
/// moves in steps of less than one shade of the screen, because a change in two corners at once draws all of
/// the window between them.
fn stage_glass(ui: &mut Ui, key: &str, a: Rect, material: Material) {
    const STEPS: f32 = 32.;
    let mut g = Glass::new(a, Corner::Circular(a.height() * 0.5), material);
    ui.ctx.prepare_glass(ui.make_id(key), &mut g, false);
    g.shadow_boost = (g.shadow_boost * STEPS).round() / STEPS;
    ui.painter().glass(&g)
}
/// The white button that plays a page.
fn capsule(ui: &mut Ui, key: impl Hash, a: Rect, label: &str, i: Icon) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let d = press(ui, &r);
    ui.painter().fill(a.shrink(d * 1.5), Corner::Capsule, Color::white(1. - 0.12 * h));
    let w = ui.ctx.measure(label, 14.5, Weight::Semibold).x;
    // Without room for the word there is only the symbol, in the middle.
    let t = ((a.width() - a.height()) / (w + 34. - a.height()).max(1.)).clamp(0., 1.);
    let x = a.center().x - (w + 17.) * 0.5;
    ui.painter().icon(vec2(lerp(a.center().x, x + 6., t), a.center().y), 16., i, Color::BLACK);
    if t > 0.5 {
        text(ui, rect(x + 17., a.top(), w + 2., a.height()), label, 14.5, Weight::Semibold, Color::BLACK.fade(t * 2. - 1.))
    }
    r.clicked()
}
/// A bar that fills up, without a knob. It grows under the pointer. Returns the value the pointer
/// picks while it is held, and whether it was let go.
fn slim(ui: &mut Ui, key: impl Hash, a: Rect, value: f32, thick: f32, label: &str) -> (Option<f32>, bool) {
    let (to, done, _) = slim_in(ui, key, a, value, label, |h| Rect::from_center_size(a.center(), vec2(a.width(), thick * (1. + 0.5 * h))));
    (to, done)
}
/// That bar where `line` says for how much the pointer is on it, which is returned as well. `a` is
/// what takes the pointer.
fn slim_in(ui: &mut Ui, key: impl Hash, a: Rect, value: f32, label: &str, line: impl Fn(f32) -> Rect) -> (Option<f32>, bool, f32) {
    let id = ui.make_id(key);
    let r = ui.interact(id, a, Sense::Drag);
    let h = ui.ctx.animate_bool(id.with("hover"), r.hovered || r.held, Tuning::SNAP).clamp(0., 1.);
    let line = line(h);
    let value = value.clamp(0., 1.);
    ui.painter().fill(line, Corner::Capsule, Color::white(0.2));
    // As a part of the whole bar, so that both ends keep its shape.
    let clip = ui.clip;
    ui.clip = clip.intersect(rect(line.left(), line.top() - 1., line.width() * value, line.height() + 2.));
    ui.painter().fill(line, Corner::Capsule, Color::white(0.62 + 0.38 * h));
    ui.clip = clip;
    if let Some(n) = ui.access(id, Role::Slider, a) {
        n.label(label).numeric((value * 100.).into(), 0., 100., None);
    }
    ui.ctx.focusable(id);
    ui.focus_ring(id, a, 6.);
    if let Some(v) = ui.ctx.take_access_number(id) {
        return (Some((v as f32 / 100.).clamp(0., 1.)), true, h);
    }
    let at = r.pointer.map(|p| ((p.x - a.left()) / a.width().max(1.)).clamp(0., 1.));
    (at.filter(|_| r.held || r.released), r.released, h)
}
/// The small mark behind the title of an explicit song. Returns the room it takes.
pub fn explicit(ui: &mut Ui, x: f32, mid: f32) -> f32 {
    explicit_badge(ui, rect(x + 4., mid - 8., 11., 17.))
}

impl Desk {
    /// Whether what has no color of its own is light.
    fn light(&mut self, now: f64) -> bool {
        // Themes with colors are made for a dark window.
        if css::theme_has_bg() {
            return false;
        }
        match self.extra.appearance {
            Appearance::Light => true,
            Appearance::Dark => false,
            Appearance::System => match self.v.apple.system {
                Some((light, at)) if now - at < 2. => light,
                _ => self.v.apple.system.insert((native::light_system(), now)).0,
            },
        }
    }
    pub fn apple_layout(&mut self, ctx: &mut Context) {
        let s = ctx.screen;
        let content = self.pages.get(&self.route).cloned();
        let light = self.light(ctx.time);
        // While a page loads the color of the one before stays. Settings and themes have nothing to wait for.
        if content.is_some() || !self.loading.contains_key(&self.route) {
            self.v.apple.tint = self.tint_of(content.as_deref(), light)
        }
        // A page in the color of its cover has white text, whatever the others are like.
        let own = self.v.apple.tint;
        let bright = light && own.is_none();
        ctx.set_negative(bright);
        self.v.apple.bright = bright;
        css::set_light(bright);
        ctx.theme.accent = accent_color();
        // Nothing is painted behind the sidebar, so this is its ground.
        ctx.clear_color = Color::gray(if bright { 0.93 } else { 0.18 }).alpha(0.);
        // This version has no library that folds.
        (self.v.library_typing, self.v.rail, self.v.library_edge) = (false, false, Rect::default());
        if Place::of(&self.route).is_some() {
            self.ensure(&self.route.clone())
        }
        if self.v.apple.find_on.as_ref() != Some(&self.route) {
            self.v.apple.find.clear();
            (self.v.apple.find_asked, self.v.apple.find_focus) = (false, false);
            self.v.apple.loved = false;
            self.v.apple.find_on = Some(self.route.clone());
            // Parts of a page that could not be loaded are asked for again on the next visit.
            let here = self.route.clone();
            self.errors.retain(|r, _| *r == here || !matches!(r, Route::Item(..)))
        }
        self.v.apple.wants.clear();
        if self.route == Route::Settings && !self.v.expanded && matches!(self.v.pane, Pane::Lyrics | Pane::Queue) {
            // Left open in the big player.
            (self.v.pane, self.v.pane_at_once) = (Pane::None, true)
        }
        let away = self.route == Route::Settings || self.v.expanded || self.v.artist_modal.is_some() || self.mixer.editor.is_some();
        let back = std::mem::replace(&mut self.v.pane_away, away) && !away;
        if let Some(p) = self.v.pane_back.filter(|_| back && self.v.pane == Pane::None) {
            self.v.pane = p
        }
        if !away {
            // The small sheets with devices are only there until something else is pressed.
            let stays = matches!(self.v.pane, Pane::Queue | Pane::Details) || self.v.pane == Pane::Lyrics && !self.song_first();
            self.v.pane_back = stays.then_some(self.v.pane);
            if self.extra.side_open != self.v.pane_back {
                self.extra.side_open = self.v.pane_back;
                self.save()
            }
        }
        self.drop_pane(ctx);
        let open = self.v.pane != Pane::None && !self.v.expanded;
        if self.v.pane != Pane::None {
            self.v.last_pane = self.v.pane
        }
        let pane = ctx.animate_bool(Id::new("inspector"), open, SHEET).clamp(0., 1.);
        // The editor of a transition has the place of the sheet, and the whole page when it is expanded.
        let editing = self.editing_mix();
        let (mix, mix_full) = if editing { self.mix_panel_motion(ctx) } else { (0., 0.) };
        let (open, out) = (open || self.mixer.editor.as_ref().is_some_and(|e| e.closing.is_none()), pane.max(mix));
        if std::mem::take(&mut self.v.player_at_once) {
            ctx.set(Id::new("expand"), rust_glass::animation::Spring::new(self.v.expanded as u8 as f32))
        }
        let expand = shell::player_slide(ctx, self.v.expanded);
        let rests = (expand - self.v.expanded as u8 as f32).abs() < 0.001;
        self.v.player_rests = if rests { self.v.player_rests.saturating_add(1) } else { 0 };
        if self.v.player_rests < 3 {
            // The window waits for these frames, see [`Desk::windows`].
            ctx.request_repaint()
        }

        // What floats over the page makes room for the sheet, and so do pages with songs.
        let main = Rect { min: vec2(SIDE, 0.), max: s.max };
        let page = main.shrink2(vec2(PAD, 0.));
        // In a window without room for more the sheet lies on the page and keeps its usual width.
        let most = (main.width() - PLAYER_MIN).clamp(self.look.side, shell::INSPECTOR_MAX);
        let still = pane >= 0.999 && out <= pane && expand < 0.001 && !editing && self.v.artist_modal.is_none();
        let edge = still.then(|| self.pull_inspector(ctx, most));
        let wide = self.inspector_width(most);
        self.v.apple.wide = wide;
        let free = Rect { max: vec2(s.right() - wide * out, s.bottom()), ..main };
        let narrow = main.width() - wide < PLAYER_MIN;
        let room = if narrow { main } else { free };
        let bar_w = (room.width() - 2. * BAR_LIFT).min(BAR.0);
        let bar = rect((room.center().x - bar_w * 0.5).round(), s.bottom() - BAR_LIFT - BAR.1, bar_w, BAR.1);
        let sheet = rect(s.right() - wide * pane, 0., wide, if narrow { bar.top() - self.look.gap } else { s.height() });
        self.v.apple.free = room.right();
        self.v.apple.sheet = free.right();
        ctx.set(Id::new("apple-sheet-right"), if out > 0.001 { free.right() } else { 0. });
        let docked = Rect { min: vec2(s.right() - wide * mix, 0.), max: vec2(s.right() + wide * (1. - mix), sheet.bottom()) };
        let editor = docked.lerp(&main, mix_full);
        self.v.floating = [if expand < 0.5 { bar } else { Rect::default() }, if pane > 0.5 { sheet } else { Rect::default() }, Rect::default(), Rect::default(), if editing { editor } else { Rect::default() }];

        // The page of radio has a card for the DJ. Its panel grows from there, or from the entry of
        // that page where another one is open.
        self.dj.anchor = rect(24., TOP + 3.5 * LINE - 14., 28., 28.);
        let plain = if light { Color::WHITE } else { css::active().bg_top.unwrap_or(PAGE) };
        // The big player comes up over all of this, which stays as it is until it is covered.
        let covered = expand >= 0.999;
        let seen = if covered { 0. } else { 1. };
        let tint = self.backdrop_apple(ctx, room, content.as_deref(), own.unwrap_or(plain), seen);
        if !covered {
            let side = rect(0., 0., SIDE, s.height());
            self.sidebar_apple(ctx, side, tint, 1.);
            self.library_drop_target(ctx, side.shrink(5.), 10.);
        }
        // A click on nothing takes the mark off the song that was picked. One that only closes a menu
        // does not.
        let closes = self.v.menu.is_some() || self.v.search_history_open || self.v.suggest_open || Self::song_menu_open(ctx) || [Self::sort_id(), Self::more_id()].iter().any(|id| ctx.popup_open(*id));
        if ctx.input.pressed && !ctx.any_active() && !closes && !covered && ctx.input.pointer.is_some_and(|p| main.contains(p) && !self.v.floating.iter().any(|r| r.contains(p))) {
            self.v.apple.line = None
        }
        let below = BAR.1 + BAR_LIFT + 24.;
        // The sheet would lie on the times of songs, so their pages get narrower with it, as in Music.
        // Shelves stay as they are below it, and grids move their covers to other lines, see `grid_cells`.
        // The sidebar above may just have opened another page than `content`. That one is drawn below, and
        // with the width of the page before it would get narrower in the next frame, and move its titles.
        if let Some(fits) = makes_room(&self.route, self.pages.get(&self.route).map(|p| &**p)) {
            self.v.apple.fits = fits
        }
        let own = |fits: bool| {
            let gives = if fits && !narrow { wide } else { 0. };
            (if fits { room.shrink2(vec2(PAD, 0.)) } else { page }, Room { whole: page.width(), gives, out, opens: open })
        };
        let (page, room) = own(self.v.apple.fits);
        // The page that is left may have another width than the one that comes, and keeps it until it is gone.
        let left = self.v.prev_route.as_ref().and_then(|r| makes_room(r, self.v.prev_page.as_deref()));
        self.v.apple.left = own(left.unwrap_or(self.v.apple.fits));
        self.v.apple.room = room;
        self.content(ctx, page, seen, (TOP, below), (TOP, below), (0., 0.), 1., 0.);
        self.v.page_targets = self.v.right_targets.len();
        if !covered {
            self.tools_apple(ctx, main, free, 1.);
            // The covers that scroll below it are bright at times, and its text is white.
            let glass = Material { dark_range: (0.07, 0.3), ..ctx.theme.thick };
            Panel::new("player", bar).padding(0.).corner(Corner::Capsule).material(glass).presence(1.).show(ctx, |ui| self.bar_apple(ui, bar));
        }
        if expand > 0.001 {
            let was = ctx.set_negative(false);
            self.stage_apple(ctx, expand);
            ctx.set_negative(was && !self.v.expanded);
        }
        if pane > 0.001 {
            self.sheet_apple(ctx, sheet, tint, seen)
        }
        self.inspector_edge(ctx, sheet, edge, most);
        if editing && mix > 0.001 && !covered {
            self.mix_apple(ctx, editor)
        }
        self.recent_searches(ctx);
        self.library_menu(ctx);
        self.more_menu(ctx, f32::MAX);
        self.key_menu(ctx);
        self.tempo_menu(ctx);
        self.mix_menu(ctx);
        self.leave_mix(ctx)
    }

    /// The editor of a transition, always dark: its waves are made for that.
    fn mix_apple(&mut self, ctx: &mut Context, a: Rect) {
        let was = ctx.set_negative(false);
        let id = Id::new("apple-mix");
        let layer = ctx.layer(id, Order::Bar);
        ctx.interact(id.with("block"), a, Rect::EVERYTHING, layer, Sense::Hover);
        // Its buttons are below those of the window, where Rustify has its own.
        let head = chrome::buttons(ctx, self.v.whole_screen).height();
        let mut ui = Ui::new(ctx, layer, id, Rect { min: a.min + vec2(0., head), ..a });
        ui.clip = a;
        ui.surface = Surface::Content { dark: true };
        ui.painter().glass(&Glass::new(a, 0., Material::blur(VEIL_BLUR)));
        ui.painter().fill(a, 0., Color::gray(0.12).alpha(0.86));
        ui.painter().fill(Rect { max: vec2(a.left() + 1., a.bottom()), ..a }, 0., Color::white(0.13));
        self.mix_panel(&mut ui);
        ctx.set_negative(was);
    }

    /// Changes to the room of the page that is left, or back again. Returns the left and the right end of it.
    pub fn swap_room(&mut self) -> (f32, f32) {
        let v = &mut self.v.apple;
        std::mem::swap(&mut v.room, &mut v.left.1);
        (v.left.0.left(), v.left.0.right())
    }

    /// Whether there is room for the best match next to the songs, on both sides of the way of the sheet, so
    /// that they do not change their places while it moves.
    pub fn search_is_wide(&self, w: f32) -> bool {
        let [shut, open] = self.v.apple.room.ends(w);
        shut >= 760. && open >= 480.
    }
    /// The card of the best match and the space behind it, see [`search_split`].
    pub fn search_columns(&self, w: f32) -> (f32, f32) {
        let room = self.v.apple.room;
        (room.at(w, |w| search_split(w).0), room.at(w, |w| search_split(w).1))
    }
    /// Draws something on the right part of the page, next to the best match, as if that were all of it.
    pub fn beside_best(&mut self, w: f32, draw: impl FnOnce(&mut Self)) {
        let room = self.v.apple.room;
        let [shut, open] = room.ends(w).map(|w| {
            let (card, gap) = search_split(w);
            w - card - gap
        });
        self.v.apple.room = Room { whole: shut, gives: shut - open, ..room };
        draw(self);
        self.v.apple.room = room
    }
    /// Whether the glass at the top of the page `uri` has its button for more.
    fn more_on_top(&self, uri: &str) -> bool {
        let kind = uri.split(':').nth(1).unwrap_or_default();
        is_liked(uri) || ["album", "playlist", "show"].contains(&kind)
    }

    // ----- pages of its own -----

    /// What a page is tinted with, if anything.
    fn tint_of(&self, p: Option<&Page>, light: bool) -> Option<Color> {
        let page_color = |hex| page_color(hex, light);
        let p = p?;
        let art = match p {
            Page::List(l) if l.uri == LIKED => return Some(page_color(0x5a45c8)),
            Page::List(l) => &l.art,
            Page::Album(a) => &a.art,
            Page::Artist(a) if a.header_art.sources.is_empty() => {
                // Without a banner the page is grey, with a touch of the picture of the artist.
                let gray = Color::gray(if light { 0.41 } else { 0.262 });
                let own = p.color().or_else(|| self.art.color(&a.art)).map_or(Color::gray(0.26), page_color);
                return Some(gray.lerp(own, 0.15));
            }
            Page::Artist(a) => &a.art,
            Page::Track(t) => &t.art,
            Page::Show(s, _) => &s.show.art,
            Page::Episode(e) => &e.art,
            _ => return None,
        };
        p.color().or_else(|| self.art.color(art)).map(page_color)
    }
    /// The page in the color `to`, and the picture on top of an artist. Returns the color on its way
    /// there.
    fn backdrop_apple(&mut self, ctx: &mut Context, main: Rect, page: Option<&Page>, to: Color, shown: f32) -> Color {
        let s = ctx.screen;
        let mut channel = |n: u8, v: f32| ctx.animate(Id::new(("apple-tint", n)), v, Tuning::SMOOTH);
        let tint = Color::rgb(channel(0, to.r), channel(1, to.g), channel(2, to.b));
        let was = ctx.set_negative(false);
        self.v.apple.pictured = 0.;
        // That of the page that is left goes with it.
        let held = self.v.prev_page.clone().filter(|_| self.v.apple.held > 0.001);
        let active_artist = match page {
            Some(Page::Artist(a)) => {
                if self.v.apple.photo.as_ref().is_none_or(|p| p.0 != a.uri) {
                    self.v.apple.photo = Some((a.uri.clone(), ctx.time))
                }
                let since = self.v.apple.photo.as_ref().map_or(0., |p| p.1);
                let seen = if ctx.theme.reduce_motion { 1. } else { ((ctx.time - since) / 0.35).clamp(0., 1.) as f32 };
                if seen < 1. {
                    ctx.request_repaint()
                }
                let alpha = shown * seen * seen * (3. - 2. * seen);
                Some((a, alpha))
            }
            _ => {
                self.v.apple.photo = None;
                None
            }
        };
        // Skip painting the solid page tint behind an opaque artist header that already covers
        // those pixels in full (eliminates a full-screen overdraw pass on every scroll frame).
        let mut main_top = s.top() - 64.;
        if held.is_none() {
            if let Some((a, alpha)) = active_artist {
                if alpha >= 0.999 && !a.header_art.sources.is_empty() {
                    let y = self.v.page_scroll;
                    let gone = ((y - PHOTO_GOES.0) / (PHOTO_GOES.1 - PHOTO_GOES.0)).clamp(0., 1.);
                    let w = main.width();
                    let b = rect(main.left(), -PHOTO_SLOWER * y.max(0.), w, w * PHOTO_TALL);
                    if gone < 1.
                        && b.top() <= s.top()
                        && b.left() <= SIDE
                        && b.right() + w >= s.right()
                        && self.photo_ready(ctx, &a.header_art, w.max(b.height())).is_some_and(|(_, s_img, _)| s_img >= 0.999)
                    {
                        main_top = (b.bottom() - 2.).max(s.top() - 64.);
                    }
                }
            }
        }
        // Of the page only two fifths reach the sidebar, as in Music.
        if main_top < s.bottom() + 64. {
            ctx.background().fill(Rect { min: vec2(SIDE, main_top), max: s.max + vec2(64., 64.) }, 0., tint);
        }
        ctx.background().fill(Rect { min: s.min - vec2(64., 64.), max: vec2(SIDE, s.bottom() + 64.) }, 0., tint.fade(0.4));
        if let Some(Page::Artist(a)) = held.as_deref() {
            self.photo_apple(ctx, main, a, tint, self.v.apple.held_scroll, shown * self.v.apple.held)
        }
        if let Some((a, alpha)) = active_artist {
            self.photo_apple(ctx, main, a, tint, self.v.page_scroll, alpha)
        }
        ctx.set_negative(was);
        tint
    }
    /// The picture on top of the page of an artist that is scrolled by `y`. It moves slower than the page.
    /// Its lower part is blurred and goes over into the page, and further down on the page all of it does.
    /// Below the sidebar and the sheet it goes on as in a mirror.
    fn photo_apple(&mut self, ctx: &mut Context, page: Rect, a: &ArtistPage, tint: Color, y: f32, shown: f32) {
        let art = &a.header_art;
        let gone = ((y - PHOTO_GOES.0) / (PHOTO_GOES.1 - PHOTO_GOES.0)).clamp(0., 1.);
        if art.sources.is_empty() || shown <= 0.001 || gone >= 1. {
            return;
        }
        let w = page.width();
        let b = rect(page.left(), -PHOTO_SLOWER * y.max(0.), w, w * PHOTO_TALL);
        let Some((id, seen, aspect)) = self.photo_ready(ctx, art, w.max(b.height())) else {
            return;
        };
        let (aspect, target) = (aspect.max(0.01), (b.width() / b.height().max(1.)).max(0.01));
        let uv = if aspect > target {
            let k = target / aspect;
            rect((1. - k) * 0.5, 0., k, 1.)
        } else {
            let k = aspect / target;
            rect(0., (1. - k) * 0.25, 1., k)
        };
        let mirror_uv = Rect { min: vec2(uv.max.x, uv.min.y), max: vec2(uv.min.x, uv.max.y) };
        let side = shown * (1. - gone);
        let far = ctx.screen.expand(64.);
        let edge = page.right();
        // The energy saver goes without, but not behind the names of the sidebar.
        let blur = if ctx.quality == Quality::Low { 0. } else { PHOTO_BLUR };
        let (blur_start, tint_start) = (PHOTO_BLUR_START / PHOTO_TALL, 0.4 / PHOTO_TALL);
        for (clip, x, u) in [
            (Rect { min: vec2(SIDE, far.top()), max: vec2(edge, far.bottom()) }, 0., uv),
            (Rect { min: vec2(edge, far.top()), max: far.max }, w, mirror_uv),
        ] {
            if clip.width() < 1. {
                continue;
            }
            let mut p = ctx.background();
            p.clip = p.clip.intersect(clip);
            p.soft_image(
                b.translate(vec2(x, 0.)),
                id,
                u,
                tint.alpha(shown * seen),
                blur * gone,
                blur,
                blur_start,
                tint_start,
                gone,
                90.,
                0.28,
            );
        }
        // Behind the sidebar, draw the mirrored photo already blurred so the sidebar needs no live blur pass.
        let side_clip = Rect { min: far.min, max: vec2(SIDE, far.bottom()) };
        if side_clip.width() >= 1. && side > 0.001 && b.bottom() > far.top() {
            let mut p = ctx.background();
            p.clip = p.clip.intersect(side_clip);
            let mask = p.add_mask(
                Rect { min: vec2(far.left(), far.top()), max: vec2(SIDE, b.bottom()) },
                0.,
                false,
                Feather { bottom: w * (PHOTO_TALL - 0.4), ..Feather::default() },
            );
            p.with_mask(mask, |p| {
                p.soft_image(
                    b.translate(vec2(-w, 0.)),
                    id,
                    mirror_uv,
                    tint.alpha(side * seen),
                    VEIL_BLUR,
                    0.,
                    1.,
                    tint_start,
                    gone,
                    90.,
                    0.28,
                )
            });
        }
        self.v.apple.pictured = self.v.apple.pictured.max(side);
    }
    /// Like [`Self::below_side`] for a picture without words.
    fn below_side_art(&mut self, ui: &mut Ui, cover: Rect, art: &ImageSet, corner: Corner) {
        let soft = COVERS_BLUR;
        let a = cover.expand(soft * 0.5);
        if a.right() < 0. || !a.intersects(&ui.ctx.screen) {
            return;
        }
        let Some(blurred) = self.art.blurred(art) else { return };
        let shown = 0.4 * ui.opacity;
        let far = ui.ctx.screen.expand(64.);
        let was = ui.ctx.set_negative(false);
        let mut p = ui.ctx.background();
        p.clip = p.clip.intersect(Rect { min: far.min, max: vec2(SIDE, far.bottom()) });
        let mask = p.add_mask(a, corner, false, Feather { left: soft, top: soft, right: soft, bottom: soft });
        p.with_mask(mask, |p| p.image(a, corner, blurred, UV, Color::white(shown)));
        ui.ctx.set_negative(was);
    }
    /// The part of a cover at `a` that has been scrolled below the sidebar. It is seen through it, blurred
    /// and as faint as the page there. The window is open behind the sidebar and leaves glass nothing to
    /// blur, so this takes the small blurred copy that every cover has. A tall card goes on with its
    /// color for `foot` points below the cover.
    pub fn below_side(&mut self, ui: &mut Ui, a: Rect, c: &Card, foot: Option<(f32, Color)>) {
        let soft = COVERS_BLUR;
        let cover = a;
        let a = a.expand(soft * 0.5);
        if a.right() < 0. || !a.intersects(&ui.ctx.screen) {
            return;
        }
        let Some(blurred) = self.art.blurred(&c.art) else { return };
        let shown = 0.4 * ui.opacity;
        // The cover of a tall card is never round.
        let round = c.round && foot.is_none();
        let corner = if round { Corner::Capsule } else { Corner::Radius(cover_radius(a.width())) };
        let far = ui.ctx.screen.expand(64.);
        // The color is that of the card, also in a light window.
        let was = ui.ctx.set_negative(false);
        let mut p = ui.ctx.background();
        p.clip = p.clip.intersect(Rect { min: far.min, max: vec2(SIDE, far.bottom()) });
        let feather = Feather { left: soft, top: soft, right: soft, bottom: soft };
        let mask = if round { p.add_soft_mask(a, corner, soft) } else { p.add_mask(a, corner, false, feather) };
        p.with_mask(mask, |p| p.image(a, corner, blurred, UV, Color::white(shown)));
        if let Some((tall, color)) = foot {
            // Where the cover fades out this fades in.
            let b = Rect { min: vec2(a.left(), a.bottom() - soft), max: vec2(a.right(), a.bottom() + tall) };
            let mask = p.add_mask(b, 0., false, feather);
            p.with_mask(mask, |p| p.fill(b, 0., color.fade(shown)))
        } else {
            ui.ctx.set_negative(was);
        }
        // What is written there is only a trace of each line, as nobody could read it.
        let small = if c.round && foot.is_none() { String::new() } else { i18n::subtitle(&strip_html(&c.subtitle)).to_string() };
        let (first, second) = if foot.is_some() { (27., 46.) } else { (16., 32.) };
        for (words, y, ink) in [(item_title(&c.uri, &c.title), first, 0.3), (&small, second, 0.18)] {
            let wide = ui.ctx.measure(words, 12.5, Weight::Medium).x.min(cover.width());
            let left = if foot.is_some() || c.round { cover.center().x - wide * 0.5 } else { cover.left() };
            if wide > 0. && left < SIDE {
                let mut p = ui.ctx.background();
                p.clip = p.clip.intersect(Rect { min: far.min, max: vec2(SIDE, far.bottom()) });
                p.shadow(rect(left, cover.bottom() + y - 4., wide, 8.), 4., 13., Color::white(ink * ui.opacity))
            }
        }
        ui.ctx.set_negative(was);
    }
    /// Keeps the page that was left in view until the next one is there, so that nothing blinks. One
    /// that takes long goes after a moment, and the spinner comes.
    pub fn hold_page(&mut self, ctx: &mut Context, waits: bool) {
        if ctx.theme.reduce_motion {
            self.v.apple.held = if waits { self.v.apple.held } else { 0. };
            return;
        }
        if self.v.transition_at < 0. {
            self.v.transition_at = ctx.time
        }
        let smooth = |x: f64| {
            let x = x.clamp(0., 1.) as f32;
            x * x * (3. - 2. * x)
        };
        let gone = if waits && self.turns_page() {
            // Its list and the buttons below it stay for as long as it takes.
            0.
        } else if waits {
            smooth((ctx.time - self.v.transition_at - 0.35) / motion::secs(Move::Page, PAGE_FADE))
        } else if self.v.entered < 0. {
            0.
        } else {
            smooth((ctx.time - self.v.entered) / motion::secs(Move::Page, PAGE_FADE))
        };
        self.v.apple.held = self.v.apple.held.min(1. - gone);
        if self.v.apple.held > 0. {
            ctx.request_repaint()
        }
    }

    // ----- the sidebar -----

    /// The green sign of what is downloaded, or a ring while it is on its way, from `x` on at the height
    /// `mid`. Returns how much room it takes.
    pub fn kept_mark(&self, ui: &mut Ui, uri: &str, x: f32, mid: f32) -> f32 {
        const R: f32 = 6.;
        let at = vec2(x + R, mid);
        match self.kept(uri) {
            offline::Kept::No => return 0.,
            offline::Kept::Yes => on_color(ui, |ui| download_glyph(&mut ui.painter(), at, R, SPOTIFY_GREEN, Color::WHITE)),
            offline::Kept::Loads(done, total) => {
                let spin = ui.ctx.time as f32 * 2.4;
                let part = if total > 0 { done as f32 / total as f32 } else { 0. };
                download_ring(&mut ui.painter(), at, R, 1.6, part, total, spin, false);
                ui.ctx.request_repaint_after(Duration::from_millis(33))
            }
        }
        2. * R + 5.
    }
    /// An entry of the sidebar. While `list` plays it has a mark at the end, which the name leaves room
    /// for.
    #[allow(clippy::too_many_arguments)]
    fn side_line(&mut self, ui: &mut Ui, key: impl Hash, i: Icon, face: Option<&ImageSet>, label: &str, on: bool, list: Option<&str>) -> (Response, Rect) {
        let a = row(ui, LINE);
        let b = a.shrink2(vec2(10., 0.));
        // Only the page that is open has a mark, as in Music. The pointer leaves none.
        let (r, _) = hit(ui, key, b, label);
        let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP).clamp(0., 1.);
        ui.painter().fill(b, 8., Color::white(0.13 * t));
        let at = vec2(a.left() + 38., a.center().y);
        match face {
            Some(art) => self.cover(ui, Rect::from_center_size(at, Vec2::splat(22.)), art, true, i),
            None => ui.painter().icon(at, side_icon(i), i, accent_color()),
        }
        // A song that plays on its own comes from no list, and neither do the entries that are pages.
        let plays = list.is_some_and(|l| !l.is_empty() && self.audio.is_context_active(l));
        // Lists only say that they are there. How far a download has come is seen on their pages.
        let kept = face.is_none() && list.is_some_and(|l| l.starts_with("spotify:") && self.kept(l) == offline::Kept::Yes);
        let taken = if plays { 20. } else { 0. };
        // The names of lists are of one size, whatever their length.
        let named = list.is_some_and(|l| l.starts_with("spotify:playlist:"));
        let room = a.width() - 71. - taken;
        // Others go without this mark when they are cut because of it.
        let kept = kept && (named || ui.ctx.measure(label, 13., Weight::Semibold).x * 0.84 <= room - 16.);
        if kept {
            self.kept_mark(ui, list.unwrap_or_default(), b.right() - 20. - taken, b.center().y);
        }
        let words = sub(a, 55., 0., room - if kept { 16. } else { 0. }, LINE);
        let weight = if on { Weight::Semibold } else { Weight::Medium };
        let size = if named { 13. } else { snug(ui, label, TextStyle::new(13.).weight(Weight::Semibold), words.width()).size };
        if !named && ui.ctx.measure(label, size, Weight::Semibold).x > words.width() + 0.5 {
            // Still too long for one line, as "Liked Songs" is in Croatian.
            let l = clamp(ui, label, 11., weight, words.width(), 2);
            ui.painter().text(vec2(words.left(), (words.center().y - l.size.y * 0.5).round()), &l, WHITE)
        } else {
            text(ui, words, label, size, weight, WHITE)
        }
        if plays {
            bars(ui, vec2(b.right() - 14., b.center().y), 11., self.audio.is_on())
        }
        (r, b)
    }
    fn side_head(&mut self, ui: &mut Ui, label: &str) -> Rect {
        let a = row(ui, 33.);
        text(ui, sub(a, 16., 13., a.width() - 52., 20.), label, 11., Weight::Semibold, FAINT);
        a
    }
    /// The title of a part that folds. Returns where it is, and whether its entries are shown.
    fn side_fold(&mut self, ui: &mut Ui, label: &'static str) -> (Rect, bool) {
        let a = self.side_head(ui, tr(label));
        let open = !self.extra.folded.iter().any(|f| f == label);
        let (r, h) = hit(ui, ("fold", label), sub(a, 10., 12., a.width() - 52., 21.), tr(label));
        let shown = ui.ctx.animate_bool(r.id.with("mark"), !open, Tuning::SNAP).clamp(0., 1.).max(h);
        let x = 16. + ui.ctx.measure(tr(label), 11., Weight::Semibold).x + 11.;
        ui.painter().icon(vec2(a.left() + x, a.top() + 23.), 11., if open { Icon::ChevronDown } else { Icon::ChevronRight }, FAINT.fade(shown));
        if r.clicked() {
            if open { self.extra.folded.push(label.into()) } else { self.extra.folded.retain(|f| f != label) }
            self.save()
        }
        (a, open)
    }
    /// The category `id` of Home, once it is known that there is one.
    fn facet(&self, id: &str) -> Option<Route> {
        // Home may have come without having been looked at yet.
        let home = match self.pages.get(&Route::home()).map(AsRef::as_ref) {
            Some(Page::Home(h)) => &h.chips[..],
            _ => &[],
        };
        self.v.chips.iter().chain(home).any(|c| c.id == id).then(|| Route::Home(id.into()))
    }
    fn sidebar_apple(&mut self, ctx: &mut Context, a: Rect, tint: Color, shown: f32) {
        let photo = self.v.apple.pictured;
        region(ctx, "apple-side", a, |ui| {
            ui.opacity = shown;
            ui.clip = a;
            ui.spacing = 0.;
            if photo > 0.001 {
                ui.opacity = shown * photo;
                ui.painter().fill(a, 0., tint.fade(0.42));
                ui.painter().fill(a, 0., Color::white(0.055));
                ui.opacity = shown
            }
            ui.painter().fill(sub(a, a.width() - 1., 0., 1., a.height()), 0., Color::white(0.13));
            if chrome::own_frame() {
                // Windows has the name of the app there. macOS has the buttons of the window.
                text(ui, rect(a.left() + 18., TOOLS - 14., a.width() - 36., 28.), "Rustify", 13., Weight::Semibold, Color::white(0.75))
            }
            let foot = a.bottom() - 58.;
            let top = TOP - 1.;
            let shift = self.download_header(ui, rect(a.left(), top, a.width(), offline::DOWNLOAD_HEADER));
            let list = Rect { min: vec2(a.left(), top + shift), max: vec2(a.right(), foot) };
            ui.in_rect("places", list, |ui| {
                ScrollArea::new().id("places").bars(false).height(list.height()).fade(0., 14.).insets(0., 10.).show(ui, |ui| {
                    ui.spacing = 0.;
                    self.places_apple(ui)
                })
            });
            ui.painter().fill(rect(a.left(), foot, a.width() - 1., 1.), 0., Color::white(0.07));
            let me = rect(a.left() + 10., foot + 8., a.width() - 20., 42.);
            let (r, _) = hit(ui, "me", me, tr("Profile and settings"));
            if self.route == Route::Settings {
                ui.painter().fill(me, 8., Color::white(0.13))
            }
            let (art, name) = match self.pages.get(&Route::Profile).map(AsRef::as_ref) {
                Some(Page::Profile(p)) => (p.avatar.clone(), if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() }),
                _ => (ImageSet::default(), String::new()),
            };
            self.cover(ui, rect(a.left() + 18., foot + 15., 28., 28.), &art, true, Icon::User);
            text(ui, rect(a.left() + 52., foot + 15., a.width() - 70., 28.), if name.is_empty() { tr("Settings") } else { &name }, 13., Weight::Medium, WHITE);
            if r.clicked() {
                self.go(Route::Settings)
            }
        })
    }
    /// Entries of one part of the sidebar in the order chosen there. They are dragged into another one, which
    /// begins once the pointer has gone up or down by the height of an entry. What the saved order does not know yet comes
    /// first with `new_first`, and last without. Returns the page that was clicked and the place of its entry.
    fn side_group(&mut self, ui: &mut Ui, group: &'static str, mut items: Vec<SideEntry>, new_first: bool) -> Option<(Route, usize)> {
        items.retain(|e| !self.extra.side_hidden.iter().any(|h| h.key == e.key && h.group == group));
        if let Some(saved) = self.extra.side_order.get(group) {
            // The first one counts, should a key be there twice.
            let places: HashMap<&str, usize> = saved.iter().enumerate().rev().map(|(n, k)| (k.as_str(), n + 1)).collect();
            items.sort_by_key(|e| places.get(e.key.as_str()).copied().unwrap_or(if new_first { 0 } else { usize::MAX }))
        }
        // One that was dragged and put back is not clicked.
        let id = ui.make_id(("side-moved", group));
        let mut moved: bool = ui.ctx.get(id);
        if ui.ctx.input.pressed {
            moved = false
        }
        let mut clicked = None;
        let (changed, all) = ui.reorder_rows(("side-group", group), &mut items, |ui, e| {
            let next = ui.next_pos();
            if !rect(next.x, next.y, SIDE, LINE).intersects(&ui.clip) {
                row(ui, LINE);
                return;
            }
            if self.side_line(ui, (group, &e.key), e.icon, e.face.as_ref(), &e.label, e.on, e.list.as_deref()).0.clicked() {
                clicked = Some(e.key.clone())
            }
        });
        moved |= changed || all.iter().any(|r| r.changed);
        ui.ctx.set(id, moved);
        if changed {
            let mut order: Vec<String> = items.iter().map(|e| e.key.clone()).collect();
            // What is not there now, such as a list that is still to load, is not forgotten.
            let gone = self.extra.side_order.remove(group).unwrap_or_default();
            order.extend(gone.into_iter().filter(|k| !items.iter().any(|e| e.key == *k)));
            self.extra.side_order.insert(group.into(), order);
            self.save();
            return None;
        }
        let mut to = None;
        for (n, (e, r)) in items.into_iter().zip(all).enumerate() {
            if r.rect.intersects(&ui.clip) {
                self.side_menu(ui, (group, &e.key, &e.label), e.menu(), r.rect.shrink2(vec2(10., 0.)), r.secondary_clicked)
            }
            if !moved && (r.clicked() || clicked.as_ref() == Some(&e.key)) {
                to = Some((e.route, n))
            }
        }
        to
    }
    /// Whether an entry of these parts of the sidebar is hidden.
    fn side_hides(&self, group: &str) -> bool {
        self.extra.side_hidden.iter().any(|h| menus::hidden_with(group, &h.group))
    }
    /// The plus at the end of the title `head`, which shows what is hidden in that part.
    fn side_plus(&mut self, ui: &mut Ui, group: &'static str, head: Rect, label: &str) {
        if glyph(ui, ("plus", group), vec2(head.right() - 26., head.top() + 23.), 13., Icon::Plus, label, 0.4, false).clicked() {
            self.popup(ui.ctx, Menu::Hidden(group))
        }
    }
    /// The menu of an entry at `b`, which opens when it was `asked` for. It can hide the entry, given by its
    /// part, key and label, and has below `menu` what can be done with it elsewhere.
    fn side_menu(&mut self, ui: &mut Ui, entry: (&str, &str, &str), menu: Option<Menu>, b: Rect, asked: bool) {
        let entry = SideHidden { group: entry.0.into(), key: entry.1.into(), label: entry.2.into() };
        let menu = Menu::Side(entry, menu.map(Box::new));
        if asked {
            self.popup(ui.ctx, menu.clone())
        }
        self.v.right_targets.push((b, menu))
    }
    fn places_apple(&mut self, ui: &mut Ui) {
        let here = self.route.clone();
        let place = Place::of(&here);
        let podcasts = self.facet(PODCASTS);
        let home = matches!(here, Route::Home(_)) && Some(&here) != podcasts.as_ref();
        let entry = |icon: Icon, label: &str, route: Route, on: bool| SideEntry { key: label.into(), icon, face: None, label: tr(label).into(), list: Some(route.uri().to_string()), on, route, item: None };
        let at = |icon: Icon, label: &str, p: Place| entry(icon, label, p.route(), place == Some(p));
        let mut to = None;
        // Where a group begins, for the way that the page moves when another one is opened.
        let mut open = |from: usize, picked: Option<(Route, usize)>| {
            if let Some((route, n)) = picked {
                to = Some((route, from + n))
            }
        };

        let top = vec![
            entry(Icon::Search, "Search", Route::Search(String::new()), matches!(here, Route::Search(_))),
            entry(Icon::HomeOutline, "Home", Route::home(), home),
            at(Icon::GridOutline, "New", Place::New),
            at(Icon::Broadcast, "Radio", Place::Radio),
            entry(Icon::Palette, "Themes", Route::Themes, matches!(here, Route::Themes | Route::Theme(_))),
        ];
        open(1, self.side_group(ui, "top", top, false));

        // The entries above have no title of their own, so what is hidden there is found here too.
        let head = self.side_head(ui, tr("Library"));
        if self.side_hides("library") {
            self.side_plus(ui, "library", head, tr("Hidden"))
        }
        // The list with its cover, and with the menu that it has everywhere. It is not among the playlists.
        let loved = self.library().iter().find(|i| i.kind == LibraryKind::LikedSongs).cloned();
        let route = loved.as_ref().and_then(library::item_route).unwrap_or_else(|| Route::item(LIKED));
        let on = route.uri() == here.uri() || place == Some(Place::Songs);
        let mut mine = vec![
            SideEntry { item: loved.map(|i| (Rc::new(vec![i]), 0)), ..entry(Icon::HeartOutline, "Liked Songs", route, on) },
            at(Icon::Clock, "Recently added", Place::Added),
            at(Icon::Lyrics, "Artists", Place::Artists),
            at(Icon::AlbumStack, "Albums", Place::Albums),
        ];
        if let Some(p) = podcasts {
            let on = here == p;
            mine.push(entry(Icon::Mic, "Podcasts", p, on))
        }
        // It keeps the place that it has had under its first name.
        mine.push(SideEntry { key: "Local files".into(), ..entry(Icon::Folder, "Downloads", Route::Files, here == Route::Files) });
        open(10, self.side_group(ui, "library", mine, false));

        let (head, shown) = self.side_fold(ui, "Playlists");
        // This one is always there, as new playlists are made with it.
        self.side_plus(ui, "playlists", head, tr("Create playlist or folder"));
        if shown {
            const ALL_LISTS: &str = "All playlists";
            if !self.extra.side_hidden.iter().any(|h| h.key == ALL_LISTS) {
                let (r, b) = self.side_line(ui, ALL_LISTS, Icon::GridOutline, None, tr(ALL_LISTS), place == Some(Place::Playlists), None);
                if r.clicked() {
                    open(20, Some((Place::Playlists.route(), 0)))
                }
                if b.intersects(&ui.clip) {
                    self.side_menu(ui, ("playlists", ALL_LISTS, tr(ALL_LISTS)), None, b, r.secondary_clicked)
                }
            }
            let all = self.shelf_for(ui.ctx, "side-lists", &[LibraryKind::Playlist, LibraryKind::Folder], "", self.extra.library_sort, None);
            let lists = all.iter().enumerate().filter_map(|(n, i)| {
                let route = library::item_route(i)?;
                let icon = if i.kind == LibraryKind::Folder { Icon::Folder } else { Icon::NoteList };
                let on = route.uri() == here.uri();
                Some(SideEntry { key: i.uri.clone(), icon, face: None, label: item_title(&i.uri, &i.name).into(), list: Some(route.uri().to_string()), on, route, item: Some((all.clone(), n)) })
            });
            let lists = lists.collect();
            open(21, self.side_group(ui, "playlists", lists, true))
        }
        let who = self.shelf_for(ui.ctx, "side-artists", &[LibraryKind::Artist], "", self.extra.library_sort, None);
        let artists = !who.is_empty() && {
            let (head, shown) = self.side_fold(ui, "Artists");
            if self.side_hides("artists") {
                self.side_plus(ui, "artists", head, tr("Hidden"))
            }
            shown
        };
        if artists {
            let who = who.iter().enumerate().map(|(n, i)| {
                let route = Route::item(&i.uri);
                SideEntry { key: i.uri.clone(), icon: Icon::User, face: Some(i.art.clone()), label: i.name.clone(), list: Some(i.uri.clone()), on: route == here, route, item: Some((who.clone(), n)) }
            });
            let who = who.collect();
            open(5000, self.side_group(ui, "artists", who, true))
        }
        if let Some((route, index)) = to {
            self.v.focus_search = matches!(route, Route::Search(_));
            self.navigate_side(route, index)
        }
    }

    // ----- what floats over the page -----

    /// Back and forward on the left, Home and the search in the middle, and on the right what the page has: a
    /// field to find something in it, how it is sorted, and its own buttons. `free` is what the sheet on the
    /// right leaves of the page.
    fn tools_apple(&mut self, ctx: &mut Context, main: Rect, free: Rect, shown: f32) {
        const FIELD: f32 = 218.;
        /// What is left free next to that field at least.
        const SPARE: f32 = 40.;
        /// The widest and the narrowest field for all of Spotify.
        const SEARCH: f32 = 440.;
        const LEAST: f32 = 120.;
        let glass = Material { dark_range: (0.07, 0.34), shadow: 0.12, ..ctx.theme.regular };
        let bar = |id: &str, a: Rect, shown: f32| Panel::new(id, a).corner(Corner::Capsule).material(glass).presence(shown);
        // The column of the artists has its title at the top.
        let column = if Place::of(&self.route) == Some(Place::Artists) { artists_width(self.extra.artists_width, main.width()) } else { 0. };
        let history = rect(main.left() + column + 9., TOOLS - 18., 72., 36.);
        // With the sheet open the window buttons are above that.
        let right = (free.right() - 10.).min(chrome::buttons(ctx, self.v.whole_screen).left() - 8.);
        let held = self.pages.get(&self.route).cloned();
        let (place, page) = (Place::of(&self.route), held.as_deref());
        let hint = match (place, page) {
            (Some(Place::Artists), _) => tr("Find in artists"),
            (Some(Place::Albums), _) => tr("Find in albums"),
            (Some(Place::Playlists), _) => tr("Find in playlists"),
            (Some(Place::Songs), _) => tr("Find in songs"),
            (_, Some(Page::Album(_))) => tr("Find in album"),
            (_, Some(Page::List(_))) => tr("Find in playlist"),
            (_, Some(Page::Show(s, _))) if s.show.is_podcast => tr("Find in podcast"),
            _ => "",
        };
        let what = self.sorted_here(place, page);
        let subject = match page {
            Some(Page::Album(a)) => Some((&a.uri, &a.title, &a.art)),
            Some(Page::Artist(a)) => Some((&a.uri, &a.name, &a.art)),
            Some(Page::List(l)) => Some((&l.uri, &l.title, &l.art)),
            Some(Page::Show(s, _)) => Some((&s.show.uri, &s.show.name, &s.show.art)),
            Some(Page::Episode(e)) => Some((&e.uri, &e.name, &e.art)),
            _ => None,
        };
        // Spotify has previews of the songs for some pages.
        let (previews, label) = match page {
            Some(Page::Album(a)) => (a.feed.as_ref(), tr("Scroll through previews of tracks from this album")),
            Some(Page::Artist(a)) => (a.feed.as_ref(), tr("Scroll through previews of tracks from this artist")),
            Some(Page::List(l)) => (l.feed.as_ref(), tr("Scroll through previews of tracks from this playlist")),
            _ => (None, ""),
        };

        // The field gives way first: it is there with some room to spare, and otherwise only its symbol is. Then
        // the space goes. Only after that a button does: first the previews, then the one that the menu next to
        // it has too.
        let searches = !hint.is_empty();
        // Nobody else can open the songs somebody likes.
        let shares = subject.is_some_and(|(uri, ..)| !is_liked(uri));
        let word = ctx.measure(tr("Search"), ctx.theme.body_size, Weight::Regular).x + 56.;
        // Where even that symbol has no room next to the column of the artists it is at the end of that.
        let inside = searches && column > 0. && right - history.right() < 44.;
        // Home and the search are in the middle, or as close to it as the buttons of the page allow. The search
        // is a symbol where there is not much room, and without any both are only in the sidebar.
        let own = Tools { field: 0., gap: 0., share: shares, previews: previews.is_some() }.wide();
        let least = 44. * (searches as u8 + what.is_some() as u8) as f32 + if subject.is_some() { own + 8. } else { 0. };
        let room = right - least - history.right() - 52.;
        let asks = room >= 36. && !matches!(self.route, Route::Settings | Route::Themes | Route::Theme(_) | Route::Files);
        // While something is to be found on the page, the search of Spotify makes room for that.
        let gives = if searches && self.v.apple.find_asked { (room - 36.).clamp(0., FIELD - 36.) } else { 0. };
        let (least, fits) = (least + gives, room - gives >= LEAST);
        let line = |least: f32, roomy: f32| {
            let (from, to) = (history.right() + 8., right - least);
            let whole = 44. + lerp(36., (to - from - 44.).clamp(36., SEARCH), roomy);
            rect((free.center().x - whole * 0.5).min(to - whole).max(from), TOOLS - 18., whole, 36.)
        };
        let moved = ctx.animate_bool(Id::new("apple-find-inside"), inside, SHEET).clamp(0., 1.);
        let left = if inside { main.left() + 8. } else if asks { line(least, fits as u8 as f32).right() } else { history.right() };
        let search = {
            // On another page they go to their place there.
            let least = ctx.animate(Id::new("apple-search-least"), least, SHEET);
            let roomy = ctx.animate_bool(Id::new("apple-search-room"), fits, SHEET).clamp(0., 1.);
            line(least, roomy)
        };
        let right = lerp(right, main.left() + column - 9., moved);
        let tools = tool_places(right - left, searches, what.is_some(), subject.map(|_| (previews.is_some(), shares)));
        self.v.apple.share_folded = shares && !tools.share;
        let previews = previews.filter(|_| tools.previews);

        // From the right to the left.
        let (mut end, mut field) = (right, right + 24.);
        if searches {
            let asked = self.v.apple.find_asked;
            // Asked for, it takes what there is, and the buttons next to it move over.
            let fits = tools.field >= if asked { word } else { FIELD + SPARE } && !inside;
            let roomy = ctx.animate_bool(Id::new("apple-find-room"), fits, SHEET).clamp(0., 1.);
            // Where that is too little it lies over them while one types, and over those for the way back only
            // where there is no other room.
            let open = ctx.animate_bool(Id::new("apple-find-open"), asked && !fits, SHEET).clamp(0., 1.);
            let over = right - left - 8.;
            let over = if over >= word { over } else { right - main.left() - 9. };
            let rests = lerp(36., tools.field.clamp(36., FIELD), roomy);
            let w = lerp(rests, over.clamp(36., FIELD), open);
            let a = rect(right - w, TOOLS - 18., w, 36.);
            if w < 37. && !asked {
                if bar("apple-find", a, shown).padding(0.).show(ctx, |ui| tool(ui, "find", a, 30., Icon::Search, hint)) {
                    (self.v.apple.find_asked, self.v.apple.find_focus) = (true, true);
                    ctx.request_repaint()
                }
            } else {
                bar("apple-find", a, shown).padding(2.).show(ctx, |ui| {
                    let usual = std::mem::replace(&mut ui.ctx.theme.control_height, 32.);
                    let whole = ui.ctx.measure(hint, ui.ctx.theme.body_size, Weight::Regular).x + 54. <= w;
                    let r = ui.add(TextEdit::new(&mut self.v.apple.find).search().bare().hint(if whole { hint } else { tr("Search") }).width(w - 4.));
                    ui.ctx.access_label(r.id, hint);
                    // The button that clears it gives the keyboard back to it within this frame.
                    let typing = r.focused || ui.ctx.has_focus(r.id);
                    self.v.editing |= typing;
                    let sent = std::mem::take(&mut self.v.apple.find_focus);
                    if sent {
                        ui.ctx.set_focus(Some(r.id));
                        ui.ctx.request_repaint()
                    }
                    // It stays open for as long as it does something.
                    self.v.apple.find_asked = sent || typing || !self.v.apple.find.is_empty();
                    ui.ctx.theme.control_height = usual
                })
            }
            field = a.left();
            end = right - rests - tools.gap
        }
        // What the open field comes over goes away.
        let seen = |a: Rect| if a.left() >= right { shown } else { shown * (1. - (a.right() + 2. - field) / 20.).clamp(0., 1.) };
        let clear = seen(history);
        if clear > 0.01 {
            toolbar::afloat(ctx, "history", history, clear, |ui| self.history_pair(ui, history, glass))
        }
        let clear = if asks { seen(search) } else { 0. };
        let (home, a) = (sub(search, 0., 0., 36., 36.), sub(search, 44., 0., search.width() - 44., 36.));
        self.v.apple.asks = clear > 0.01 && a.width() >= 37.;
        if clear > 0.01 {
            toolbar::afloat(ctx, "home", home, clear, |ui| self.home_button(ui, home, glass));
            if self.v.apple.asks {
                bar("apple-search", a, clear).padding(2.).show(ctx, |ui| self.search_apple(ui, a))
            } else if bar("apple-search", a, clear).padding(0.).show(ctx, |ui| tool(ui, "search", a, 30., Icon::Search, tr("Search"))) {
                self.v.focus_search = true;
                self.go(Route::Search(String::new()))
            }
        }
        if let Some(what) = what {
            let a = rect(end - 36., TOOLS - 18., 36., 36.);
            let clear = seen(a);
            // The glass of a button goes with it into its menu.
            let stays = menus::button_stays(ctx, Id::new("order-glass"), a);
            if clear > 0.01 && bar("apple-order", a, clear * stays).padding(0.).show(ctx, |ui| tool(ui, "order", a, 35., Icon::Decrease, tr("Sort"))) {
                self.popup_from(ctx, Menu::Sorting(what), Some(a))
            }
            end = a.left() - tools.gap
        }
        let Some((uri, name, art)) = subject else { return };
        let wide = tools.wide();
        let a = rect(end - wide, TOOLS - 18., wide, 36.);
        let clear = seen(a);
        if clear <= 0.01 {
            return;
        }
        let (left, right) = (sub(a, wide - 73.5, 0., 36., 36.), sub(a, if wide > 36. { wide - 37. } else { 0. }, 0., 36., 36.));
        let stays = menus::button_stays(ctx, Id::new("page-glass"), right);
        let (watch, share, more) = bar("apple-page", a, clear * stays).padding(0.).show(ctx, |ui| {
            let watch = previews.is_some_and(|f| self.feed_button(ui, sub(a, 2., 0., 36., 36.), if f.art.sources.is_empty() { art } else { &f.art }, label));
            let share = tools.share && tool(ui, "share", left, 30., Icon::Share, tr("Share"));
            (watch, share, tool(ui, "whole", right, 30., Icon::Ellipsis, tr("More options")))
        });
        if let (true, Some(link)) = (watch, previews) {
            self.open_feed(link, name, ctx.time)
        }
        if share {
            self.v.share = Some(chrome::Share { uri: uri.clone(), name: name.clone(), art: art.clone(), from: left })
        }
        if more {
            let songs = |ts: &[Track]| ts.iter().filter(|t| t.uri.starts_with("spotify:track:")).cloned().collect::<Arc<[Track]>>();
            let item = LibraryItem { uri: uri.clone(), name: name.clone(), art: art.clone(), ..Default::default() };
            let menu = match page {
                Some(Page::List(_)) if !shares => Menu::Details(uri.clone(), name.clone(), false),
                Some(Page::Album(a)) => {
                    let item = LibraryItem { kind: LibraryKind::Album, subtitle: a.artist_names.clone(), year: a.year.parse().ok(), ..item };
                    Menu::Whole { item, own: false, tracks: songs(&a.tracks) }
                }
                Some(Page::List(l)) => {
                    let item = LibraryItem { kind: LibraryKind::Playlist, subtitle: l.owner.clone(), ..item };
                    Menu::Whole { item, own: l.owner == "You", tracks: songs(&self.playlist_tracks_ordered(l)) }
                }
                Some(Page::Show(..)) => Menu::Details(uri.clone(), name.clone(), false),
                Some(Page::Episode(e)) => Menu::track(e.as_track(), None),
                _ => Menu::artist(ArtistRef { uri: uri.clone(), name: name.clone() }),
            };
            self.popup_from(ctx, menu, Some(right))
        }
    }
    /// The field that searches Spotify, on the glass `a`. It has a ring while one types.
    fn search_apple(&mut self, ui: &mut Ui, a: Rect) {
        let ring = ui.ctx.animate_bool(Id::new("apple-find-ring"), self.v.searching, Tuning::SNAP).clamp(0., 1.);
        if ring > 0.001 {
            let ink = if self.v.apple.bright { accent_color().alpha(0.45) } else { Color::hex(0x3c6891) };
            on_color(ui, |ui| ui.painter().stroke(a.expand(3.5), Corner::Capsule, 3.5, ink.fade(ring)))
        }
        let usual = std::mem::replace(&mut ui.ctx.theme.control_height, 32.);
        let w = a.width() - 4.;
        let hint = toolbar::search_hint(ui, w);
        self.search_box(ui, w, hint);
        ui.ctx.theme.control_height = usual
    }
    /// What the button with three lines sorts on this page, if anything.
    fn sorted_here(&self, place: Option<Place>, page: Option<&Page>) -> Option<Sorted> {
        // The first songs tell for all of them whether Spotify counted.
        let songs = |l: &PlaylistPage, liked: bool| Sorted::Songs { uri: l.uri.clone(), liked, plays: l.tracks.iter().take(50).any(|t| t.playcount.is_some()) };
        match (place, page) {
            (Some(p @ (Place::Albums | Place::Playlists)), _) => Some(Sorted::Cards(p)),
            (Some(Place::Songs), _) => match self.pages.get(&Route::item(LIKED)).map(AsRef::as_ref) {
                Some(Page::List(l)) => Some(songs(l, true)),
                _ => None,
            },
            (_, Some(Page::List(l))) => Some(songs(l, l.uri == LIKED || l.uri == LIKED_SONGS_URI)),
            (_, Some(Page::Show(s, _))) if s.show.is_podcast => Some(Sorted::Episodes(s.show.uri.clone())),
            _ => None,
        }
    }
    /// The songs of a page that match its field, and are liked if only those are asked for, as an order
    /// for [`Rows`].
    pub fn found_in_page(&self, ctx: &mut Context, tracks: &[Track], order: Option<&[usize]>) -> Option<Vec<usize>> {
        let q = self.v.apple.find.trim().to_lowercase();
        let loved = self.v.apple.loved;
        if q.is_empty() && !loved || !css::apple() {
            return None;
        }
        let fits = |t: &Track| [&t.title, &t.artist_names].iter().any(|s| s.to_lowercase().contains(&q)) || t.album.as_ref().is_some_and(|a| a.name.to_lowercase().contains(&q));
        let find = || {
            let mut all = order.map_or_else(|| (0..tracks.len()).collect(), <[usize]>::to_vec);
            all.retain(|i| tracks.get(*i).is_some_and(|t| q.is_empty() || fits(t)));
            all
        };
        let mine = |p: &&Arc<Page>| p.playback().is_some_and(|(_, _, ts)| std::ptr::eq(ts, tracks));
        let page = [&self.route, &Route::item(LIKED)].into_iter().filter_map(|r| self.pages.get(r)).find(mine).cloned();
        let mut found = match page.filter(|_| !q.is_empty()) {
            Some(page) => remember(ctx, Id::new("found-in-page"), (Same(page), q.clone(), order.map(<[usize]>::to_vec)), find).to_vec(),
            None => find(),
        };
        found.retain(|i| !loved || self.saved(&tracks[*i].uri));
        Some(found)
    }

    // ----- the player -----

    /// Updates the loading start timestamp and returns whether playback has been
    /// loading for at least 1 second. While under 1 second, schedules a single
    /// deadline wake-up at `since + 1.0s` instead of polling.
    fn audio_stalled(&mut self, ctx: &mut Context) -> bool {
        let loading = self.audio.audio_loading || self.v.pending_play.is_some();
        let (stalled, wait) = stall_after(loading, &mut self.v.apple.loading_since, ctx.time, 1.0);
        if let Some(delay) = wait {
            ctx.request_repaint_after(Duration::from_secs_f64(delay));
        }
        stalled
    }

    fn play_state(&self) -> (Icon, &'static str) {
        if self.audio.is_on() || self.v.pending_play.is_some() {
            (Icon::Pause, tr("Pause"))
        } else {
            (Icon::Play, tr("Play"))
        }
    }
    /// Shuffle, repeat and Mix around previous, play and next. An episode has its speed and the way to
    /// the next one there, and goes 15 seconds back and forward.
    fn transport_apple(&mut self, ui: &mut Ui, at: [Vec2; 6], sizes: [f32; 3], rest: f32) {
        let a = self.audio.clone();
        let dj = a.context_uri == rustify_core::dj::URI;
        let speech = a.now_playing.as_ref().is_some_and(rustify_player::is_speech);
        // Another device keeps its own speed.
        if speech && sizes[2] > 4. && self.remote_target().is_none() {
            let size = (sizes[2] * 0.9).max(13.);
            let b = Rect::from_center_size(at[0], vec2(size * 2.3, 28.));
            let (r, h) = hit(ui, "pace", b, tr("Playback speed"));
            let stays = menus::button_stays(ui.ctx, r.id, b);
            let d = press(ui, &r);
            let color = Color::white(lerp(rest * 0.8, 1., h) * stays);
            center(ui, b.expand(4.), &menus::pace_label(a.pace), size * (1. - 0.08 * d), Weight::Semibold, color);
            if r.hovered && stays >= 1. {
                tooltip(ui.ctx, r.id, b, tr("Playback speed"))
            }
            if r.clicked() {
                self.popup_from(ui.ctx, Menu::Pace, Some(b))
            }
        }
        if speech && sizes[2] > 4. && glyph(ui, "next", at[4], sizes[2] * 1.3, Icon::Forward, tr("Next"), rest * 0.8, false).clicked() {
            self.skip(1)
        }
        if !dj && !speech && sizes[2] > 4. {
            let (i, label) = self.shuffle_look(true);
            if glyph(ui, "shuffle", at[0], sizes[2], i, label, rest * 0.8, a.shuffle).clicked() {
                self.toggle_shuffle_active()
            }
            let (i, label) = match a.repeat {
                RepeatMode::Off => (Icon::Repeat, tr("Repeat is off")),
                RepeatMode::Context => (Icon::Repeat, tr("Repeating all")),
                RepeatMode::Track => (Icon::RepeatOne, tr("Repeating this song")),
            };
            if glyph(ui, "repeat", at[4], sizes[2], i, label, rest * 0.8, a.repeat != RepeatMode::Off).clicked() {
                self.cycle_repeat_active()
            }
            let on = self.extra.global_mix.on;
            let r = glyph(ui, "mix", at[5], sizes[2], Icon::Crossfade, tr("Mix all songs"), rest * 0.8, on);
            self.v.mix_button = r.rect;
            if r.clicked() {
                ui.ctx.toggle_popup(Self::mix_menu_id())
            }
        }
        if speech {
            for (at, by, i, label) in [(at[1], -15, Icon::BackBy, tr("Back 15 seconds")), (at[3], 15, Icon::ForwardBy, tr("Forward 15 seconds"))] {
                let r = glyph(ui, ("by", by), at, sizes[1], i, label, rest, false);
                center(ui, Rect::from_center_size(at + vec2(0., sizes[1] * 0.045), Vec2::splat(sizes[1])), "15", sizes[1] * 0.36, Weight::Bold, Color::white(if r.hovered { 1. } else { rest }));
                if r.clicked() {
                    self.seek_by(ui.ctx, by * 1000)
                }
            }
        } else if glyph(ui, "previous", at[1], sizes[1], Icon::Backward, tr("Previous"), rest, false).clicked() {
            self.skip(-1)
        }
        if self.audio_stalled(ui.ctx) {
            sized_spinner(ui, at[2], 0.9, sizes[0] * 0.5)
        } else {
            let (i, label) = self.play_state();
            if glyph(ui, "play", at[2], sizes[0], i, label, rest, false).clicked() {
                self.toggle()
            }
        }
        if !speech && glyph(ui, "next", at[3], sizes[1], Icon::Forward, tr("Next"), rest, false).clicked() {
            self.skip(1)
        }
    }
    /// The seek line in `a`. Returns where it stands, from 0 to 1.
    fn seek_apple(&mut self, ui: &mut Ui, a: Rect, thick: f32) -> f32 {
        let now = self.seek_at();
        let (to, done) = slim(ui, "seek", a, now, thick, tr("Seek"));
        self.seek_to(to, done, now)
    }
    fn seek_at(&self) -> f32 {
        self.v.seek.unwrap_or_else(|| (self.audio.position_ms / 125 * 125) as f32 / self.audio.duration_ms.max(1) as f32)
    }
    /// Takes over what a bar for the position returned.
    fn seek_to(&mut self, to: Option<f32>, done: bool, now: f32) -> f32 {
        let duration = self.audio.duration_ms.max(1);
        if let Some(to) = to {
            self.v.seek = (!done).then_some(to);
            if done {
                self.seek_active((duration as f32 * to) as u64)
            }
        }
        to.unwrap_or(now).clamp(0., 1.)
    }
    fn speaker(&self) -> (Icon, &'static str) {
        match self.audio.volume {
            0.0 => (Icon::VolumeX, tr("Unmute  ·  M")),
            v if v < 0.5 => (Icon::VolumeLow, tr("Volume")),
            _ => (Icon::Volume, tr("Volume")),
        }
    }
    /// How far the volume is open in the player `a`, from 0 to 1. A click on the speaker opens it, and it
    /// closes as soon as the pointer is gone.
    fn loud_open(&mut self, ui: &mut Ui, a: Rect) -> f32 {
        let id = ui.make_id("loud-open");
        let was: bool = ui.ctx.get(id);
        let zone = Self::loud_zone(a, was);
        let held: bool = ui.ctx.get(id.with("held"));
        let by_key = ["loud", "volume"].iter().any(|k| ui.ctx.shows_focus(ui.make_id(k)));
        let open = was && (held || by_key || self.v.menu.is_none() && ui.pointer_in(zone));
        ui.ctx.set(id, open);
        ui.ctx.animate_bool(id, open, if open { Tuning::new(0.4, 1.) } else { Tuning::SNAP.paced(0.9) }).clamp(0., 1.)
    }
    /// What keeps the volume open, or opens it: the speaker with the room around it.
    fn loud_zone(a: Rect, open: bool) -> Rect {
        let w = if open { LOUD.0 + 7. } else { 44. };
        rect(a.right() - w, a.top(), w, a.height())
    }
    /// The speaker at the end of the player `a`. The volume opens from there to the left on a glass of
    /// its own, over the buttons that are next to it. Once it is open a click turns the sound off and on.
    fn loud_apple(&mut self, ui: &mut Ui, a: Rect, t: f32) {
        let mid = a.center().y;
        let w = lerp(LOUD.1, LOUD.0, t);
        let b = rect(a.right() - 7. - w, mid - LOUD.1 * 0.5, w, LOUD.1);
        let id = ui.make_id("loud-open");
        if t > 0.001 {
            let mut g = Glass::new(b, Corner::Capsule, Material { shadow: 0., ..ui.ctx.theme.regular }).presence((t * 2.).min(1.));
            ui.ctx.prepare_glass(id, &mut g, false);
            ui.painter().glass(&g)
        }
        let mut held = false;
        if t > 0.5 {
            let opacity = ui.opacity;
            ui.opacity = opacity * (t * 2. - 1.);
            let line = rect(b.left() + 16., mid - 4., w - 58., 8.);
            let (to, _, _) = slim_in(ui, "volume", Rect::from_center_size(line.center(), vec2(line.width(), LOUD.1)), self.audio.volume, tr("Volume"), |_| line);
            ui.opacity = opacity;
            let mut to = to;
            if ui.ctx.shows_focus(ui.make_id("volume")) {
                for (key, step) in [(Key::Left, -0.05), (Key::Right, 0.05)] {
                    if ui.ctx.input.take_key(key) {
                        to = Some((self.audio.volume + step).clamp(0., 1.))
                    }
                }
            }
            held = to.is_some();
            if let Some(v) = to {
                self.set_volume_active(v)
            }
        }
        ui.ctx.set(id.with("held"), held);
        let (i, label) = match self.speaker() {
            (i @ Icon::VolumeX, label) => (i, label),
            (i, _) => (i, tr("Mute  ·  M")),
        };
        let open: bool = ui.ctx.get(id);
        let label = if open { label } else { tr("Volume") };
        let at = vec2(a.right() - 27., mid);
        let (r, h) = hit(ui, "loud", Rect::from_center_size(at, Vec2::splat(32.)), label);
        let d = press(ui, &r);
        ui.painter().icon(at, 18. * (1. - 0.1 * d), i, Color::white(lerp(0.92, 1., h)));
        if r.clicked() {
            if open {
                self.mute()
            } else {
                ui.ctx.set(id, true);
                ui.ctx.request_repaint()
            }
        }
        let zone = Self::loud_zone(a, t > 0.5);
        let wheel = ui.scroll_wheel(ui.make_id("loud-wheel"), zone, false, true);
        if wheel.y != 0. {
            self.set_volume_active((self.audio.volume + wheel.y / 56. * 0.05).clamp(0., 1.))
        }
    }
    fn bar_apple(&mut self, ui: &mut Ui, a: Rect) {
        let (w, mid) = (a.width(), a.center().y);
        let (loose, fits) = transport_room(w);
        self.v.apple.transport_folded = !fits;
        // Shuffle and repeat come and go with a motion, as the sheet passes that width on its way.
        let all = ui.ctx.animate_bool(ui.make_id("transport"), fits, SHEET).clamp(0., 1.);
        let at = |x: f32| vec2(a.left() + x, mid);
        let song = self.audio.now_playing.clone();
        let rest = if song.is_some() { 0.92 } else { 0.4 };
        let spot = |alone: f32, tight: f32, usual: f32| at(lerp(alone, lerp(tight, usual, loose), all));
        let spots = [
            spot(12., 19., 22.),
            spot(26., 45., 50.),
            spot(59., 76., 83.),
            spot(92., 107., 115.),
            spot(104., 133., 143.),
            spot(104., 160., 171.),
        ];
        self.transport_apple(ui, spots, [27., 25., 14.5 * all], rest);

        let loud = self.loud_open(ui, a);
        if loud < 0.5 {
            let opacity = ui.opacity;
            ui.opacity = opacity * (1. - loud * 2.);
            for (n, z, i, label, pane) in [(139., 22., Icon::Quote, "Lyrics", Pane::Lyrics), (101., 21., Icon::ListBullet, "Queue", Pane::Queue), (63., 20., Icon::Speaker, "Connect", Pane::Connect)] {
                if glyph(ui, label, at(w - n), z, i, tr(label), 0.92, self.v.pane == pane).clicked() {
                    self.flip(pane)
                }
            }
            ui.opacity = opacity
        }
        self.loud_apple(ui, a, loud);

        let (left, right) = (lerp(110., lerp(184., 198., loose), all), w - 166.);
        let Some(t) = song else {
            app_mark(ui, Rect::from_center_size(at((left + right) * 0.5), Vec2::splat(30.)));
            return;
        };
        // While the line below it is under the pointer the song is only a blurred trace behind the time.
        let id = ui.make_id("seek-grown");
        let was: f32 = if t.narration.is_none() { ui.ctx.get(id) } else { 0. };
        let (opacity, enabled) = (ui.opacity, ui.enabled);
        ui.opacity *= lerp(1., TRACE, was);
        ui.enabled &= was < 0.5;
        let art = rect(a.left() + left, a.top() + 10., 34., 34.);
        self.now_cover(ui, art);
        let (r, h) = hit(ui, "expand", art, tr("Expand player"));
        on_color(ui, |ui| {
            ui.painter().fill(art, cover_radius(34.), Color::black(0.5 * h));
            ui.painter().icon(art.center(), 16., Icon::ArrowsOut, Color::white(h))
        });
        if r.clicked() {
            self.expand_player()
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
        let words = rect(art.right() + 10., mid - 17., right - left - 44. - 40., 34.);
        if was < 0.5 {
            self.v.right_targets.push((words, Menu::track(t.clone(), None)))
        }
        self.song_lines(ui, words, &t, 12.5, 11.5, 16., true);
        // The dots leave nothing behind.
        ui.opacity = opacity * (1. - was);
        self.more_button(ui, rect(a.left() + right - 32., mid - 13., 26., 26.), true);
        (ui.opacity, ui.enabled) = (opacity, enabled);
        if was > 0.01 {
            let soft = 6.;
            // Soft on all sides, as the light at the edges of the player would show where it ends.
            let b = Rect { min: art.min - vec2(2. * soft, soft + 2.), max: vec2(words.right() + 2. * soft, art.bottom() + soft + 2.) };
            let mut p = ui.painter();
            let mask = p.add_mask(b, 0., false, Feather { left: 2. * soft, top: soft, right: 2. * soft, bottom: soft });
            p.with_mask(mask, |p| p.blur(b, 0., soft * was))
        }
        // That line grows, and the time stands above it. Speech between two songs cannot be skipped through.
        if t.narration.is_none() {
            let (x, wide, now) = (a.left() + left, right - left, self.seek_at());
            let zone = Rect { min: vec2(x, a.top() + lerp(42., 28., was)), max: vec2(x + wide, a.bottom()) };
            let (to, done, h) = slim_in(ui, "seek", zone, now, tr("Seek"), |h| rect(x, a.top() + lerp(47.3, 36.5, h), wide, lerp(2.2, 8., h)));
            ui.ctx.set(id, h);
            let past = (self.audio.duration_ms as f32 * self.seek_to(to, done, now)) as u64;
            if h > 0.01 {
                let line = rect(x, a.top() + 18., wide, 18.);
                text(ui, line, &format_ms(past), 13., Weight::Medium, WHITE.fade(h));
                ui_kit::right(ui, line, &format!("−{}", format_ms(self.audio.duration_ms.saturating_sub(past))), 13., Weight::Medium, WHITE.fade(h))
            }
        }
    }
    /// Opens what the song plays from: an album, a playlist, a radio, or the files of this computer.
    pub fn open_source(&mut self, ctx: &mut Context, t: &Track) {
        self.v.expanded = false;
        let uri = self.audio.context_uri.clone();
        if uri == LOCAL || uri == "rustify:downloads" || uri.is_empty() && local_files::is_local_uri(&t.uri) {
            self.go(Route::Files);
            self.v.files_tab = (uri == "rustify:downloads") as u8
        } else if rustify_core::dj::is_uri(&uri) || Route::link(&uri).is_some() {
            self.open(ctx, &uri)
        } else if let Some(al) = t.album.as_ref().filter(|al| !al.uri.is_empty()) {
            // A search and the like has no page of its own.
            self.open(ctx, &al.uri)
        }
    }
    /// Opens the album or single of what plays, wherever it plays from.
    pub fn open_own(&mut self, ctx: &mut Context, t: &Track) {
        // An episode has a page of its own, and a file or the DJ who speaks only where it plays from.
        let album = t.album.as_ref().map(|al| al.uri.as_str()).filter(|_| t.uri.starts_with("spotify:track:"));
        let own = album.and_then(Route::link).or_else(|| Route::link(&t.uri).filter(|_| !local_files::is_local_uri(&t.uri)));
        match own {
            Some(own) => {
                self.v.expanded = false;
                self.go(own)
            }
            None => self.open_source(ctx, t),
        }
    }
    /// Title over artist and album of what plays, each a link, in two lines of `line` points. The title
    /// leads to the album of the song, wherever that plays from. With `heart` one follows it.
    fn song_lines(&mut self, ui: &mut Ui, a: Rect, t: &Track, size: f32, small: f32, line: f32, heart: bool) {
        let name = if t.title.is_empty() { tr("Untitled") } else { item_title(&t.uri, &t.title) };
        let mark = if t.explicit { 18. } else { 0. };
        let w = ui.ctx.measure(name, size, Weight::Semibold).x.min(a.width() - mark - if heart { 22. } else { 0. });
        let top = sub(a, 0., 0., w + 1., line + 2.);
        text(ui, top, name, size, Weight::Semibold, WHITE);
        if hit(ui, "source", top, name).0.clicked() {
            self.open_own(ui.ctx, t)
        }
        if t.explicit {
            explicit(ui, top.right(), top.center().y);
        }
        if heart {
            self.heart_apple(ui, "like", Rect::from_center_size(vec2(top.right() + mark + 11., top.center().y), vec2(20., 20.)), t, 1., 13., None, false)
        }
        let low = sub(a, 0., line + 1., a.width(), line);
        self.artist_line_in(ui, ui.make_id("by"), low, t, small, Weight::Regular, MUTED);
        // An episode has its podcast in both places.
        if let Some(al) = t.album.as_ref().filter(|al| !al.name.is_empty() && !rustify_player::is_speech(t)) {
            let x = ui.ctx.measure(&t.artist_names, small, Weight::Regular).x;
            if a.width() - x > 40. {
                // Spaces at the ends are not measured.
                let wide = ui.ctx.measure("—", small, Weight::Regular).x;
                let dash = wide + 8.;
                text(ui, sub(low, x + 4., 0., wide + 1., line), "—", small, Weight::Regular, MUTED);
                if link_text_ex(ui, "album", sub(low, x + dash, 0., a.width() - x - dash, line), &al.name, small, Weight::Regular, MUTED).0 && !al.uri.is_empty() {
                    self.v.expanded = false;
                    self.open(ui.ctx, &al.uri)
                }
            }
        }
    }
    /// The sheet that slides over the page from the right. The page below it is blurred, and two fifths
    /// of that are seen, as in Music.
    fn sheet_apple(&mut self, ctx: &mut Context, a: Rect, tint: Color, shown: f32) {
        // Each edge rounded by itself would make it a pixel wider and narrower on its way.
        let whole = |v: f32| (v * ctx.pixels_per_point).round() / ctx.pixels_per_point;
        let a = rect(whole(a.left()), whole(a.top()), whole(a.width()), whole(a.height()));
        let id = Id::new("apple-sheet");
        let layer = ctx.layer(id, Order::Bar);
        ctx.interact(id.with("block"), a, Rect::EVERYTHING, layer, Sense::Hover);
        // It goes on beyond the window, where its other edges are not seen.
        let low = if a.bottom() < ctx.screen.bottom() { 0. } else { 64. };
        let face = Rect { min: a.min - vec2(0., 64.), max: a.max + vec2(64., low) };
        let mut ui = Ui::new(ctx, layer, id, a);
        ui.opacity = shown;
        let veil = if self.v.apple.bright { Color::gray(0.91) } else { tint.lerp(Color::WHITE, 0.07) };
        // Unlike `blur` this fades.
        ui.painter().glass(&Glass::new(face, 0., Material::blur(VEIL_BLUR)));
        on_color(&mut ui, |ui| ui.painter().fill(face, 0., veil.alpha(0.566)));
        ui.painter().fill(Rect { max: vec2(a.left() + 1., face.bottom()), ..face }, 0., Color::white(0.13));
        // What floats over the page does not float over what is on the sheet.
        let floating = std::mem::take(&mut self.v.floating);
        // It begins below the window buttons, where Rustify has its own.
        let head = chrome::buttons(ui.ctx, self.v.whole_screen).height();
        self.pane_apple(&mut ui, Rect { min: a.min + vec2(0., head), ..a });
        self.v.floating = floating
    }
    /// What is on that sheet: what comes next, the lyrics, or devices.
    fn pane_apple(&mut self, ui: &mut Ui, a: Rect) {
        let pane = self.v.last_pane;
        if pane == Pane::Queue {
            if self.song_first() && self.audio.now_playing.is_some() {
                let body = Rect { min: a.min + vec2(0., 6.), max: a.max };
                ui.in_rect("song", body, |ui| self.song_view(ui));
                return;
            }
            // Its buttons are in one line with those of the page.
            let body = Rect { min: vec2(a.left() + 14., a.top() + TOOLS - 18.), max: vec2(a.right() - 14., a.bottom() - 10.) };
            self.continue_playing_apple(ui, body);
            return;
        }
        let title = match pane {
            Pane::Details => tr("Song details"),
            Pane::Connect => tr("Devices"),
            Pane::AudioOutput => tr("Audio output"),
            _ => "",
        };
        // The lyrics have the sheet for themselves, as in Music. Their button in the player closes them.
        let head = if title.is_empty() { 18. } else { 50. };
        if !title.is_empty() {
            text(ui, sub(a, 18., 12., a.width() - 70., 28.), title, 15., Weight::Bold, WHITE);
            if glyph(ui, "close", vec2(a.right() - 26., a.top() + 26.), 14., Icon::Close, tr("Close panel"), 0.6, false).clicked() {
                self.v.pane = Pane::None
            }
        }
        let body = Rect { min: vec2(a.left() + 14., a.top() + head), max: vec2(a.right() - 14., a.bottom() - 10.) };
        ui.in_rect("body", body, |ui| {
            ui.spacing = 10.;
            match pane {
                Pane::Details => self.details(ui),
                Pane::Connect => self.connect_pane(ui),
                Pane::AudioOutput => self.devices(ui),
                _ => match self.audio.now_playing.clone() {
                    Some(t) => self.verse(ui, ui.available(), &t, self.audio.position_ms, false),
                    None => {
                        state(ui, Icon::Quote, tr("No lyrics yet"), tr("They appear when a song plays"), None);
                    }
                },
            }
        })
    }

    /// AutoPlay and Crossfade next to each other as glass pills.
    pub fn pills_apple(&mut self, ui: &mut Ui, a: Rect) {
        let gap = 10.;
        let pill_h = PILLS;
        let half = ((a.width() - gap) * 0.5).max(80.);
        // A long word takes some room from the short one.
        let least = (ui.ctx.measure(tr("Mix"), 13., Weight::Medium).x + 40.).clamp(56., half);
        let first = (ui.ctx.measure(tr("AutoPlay"), 13., Weight::Medium).x + 44.).clamp(half, (a.width() - gap - least).max(half));
        let second = a.width() - gap - first;
        let pill_glass = Material { dark_range: (0.08, 0.28), shadow: 0.08, ..ui.ctx.theme.regular };

        let toggle_pill = |ui: &mut Ui, key: &str, r_rect: Rect, icon: Icon, label: &str, on: bool, enabled: bool| -> bool {
            let (r, h) = hit(ui, key, r_rect, label);
            let d = if enabled { press(ui, &r) } else { 0. };
            let box_r = r_rect.shrink(d * 1.2);
            let mut g = Glass::new(box_r, Corner::Capsule, pill_glass);
            ui.ctx.prepare_glass(r.id, &mut g, false);
            ui.painter().glass(&g);
            if on {
                ui.painter().fill(box_r, Corner::Capsule, Color::white(0.16 + 0.06 * h));
            } else if h > 0.01 && enabled {
                ui.painter().fill(box_r, Corner::Capsule, Color::white(0.06 * h));
            }
            let fg = if !enabled {
                Color::white(0.32)
            } else if on {
                WHITE
            } else {
                Color::white(lerp(0.58, 0.86, h))
            };
            // As wide as in Music, where the sign without an end is the wider one.
            let (icon_w, drawn) = if icon == Icon::Infinity { (19., 22.5) } else { (16., 19.5) };
            let gap_i = 5.;
            let room = (box_r.width() - icon_w - gap_i - 14.).max(20.);
            let size = snug(ui, label, TextStyle::new(13.).weight(Weight::Medium), room).size;
            let tw = ui.ctx.measure(label, size, Weight::Medium).x.min(room);
            let start_x = box_r.center().x - (icon_w + gap_i + tw) * 0.5;
            ui.painter().icon(vec2(start_x + icon_w * 0.5, box_r.center().y), drawn, icon, fg);
            text(ui, rect(start_x + icon_w + gap_i, box_r.top(), tw + 2., box_r.height()), label, size, Weight::Medium, fg);
            enabled && r.clicked()
        };

        let left_pill = rect(a.left(), a.top(), first, pill_h);
        let right_pill = rect(a.left() + first + gap, a.top(), second, pill_h);

        let autoplay_on = self.audio.autoplay;
        if toggle_pill(ui, "apple-autoplay", left_pill, Icon::Infinity, tr("AutoPlay"), autoplay_on, true) {
            self.player.set_autoplay(!autoplay_on)
        }

        let ctx_uri = self.audio.context_uri.clone();
        let can_crossfade = !ctx_uri.is_empty() && ctx_uri != rustify_core::dj::URI;
        let crossfade_on = can_crossfade && self.mixes(&ctx_uri);
        if toggle_pill(ui, "apple-crossfade", right_pill, Icon::Crossfade, tr("Mix"), crossfade_on, can_crossfade) {
            self.toggle_mix(&ctx_uri)
        }

    }
    /// The queue with those pills on top, and below them two tabs: what comes next and what was played.
    fn continue_playing_apple(&mut self, ui: &mut Ui, a: Rect) {
        self.pills_apple(ui, sub(a, 0., 0., a.width(), PILLS));
        let head = sub(a, 0., PILLS + 10., a.width(), 32.);
        self.queue_head_apple(ui, head);
        let list = Rect { min: vec2(a.left(), head.bottom() + 8.), max: a.max };
        self.queue_tabs(ui, list, |d, ui, tab| {
            let empty = if tab == 1 { d.nothing_played() } else { d.audio.upcoming.is_empty() };
            if empty {
                let a = ui.available();
                center(ui, a, Self::nothing_in(tab), 13., Weight::Regular, Color::white(0.45));
            }
            ScrollArea::new().id(if tab == 1 { "continue-played" } else { "continue-next" }).fade(6., 28.).show(ui, |ui| d.queue_rows_apple(ui, tab))
        })
    }
    fn nothing_in(tab: u8) -> &'static str {
        if tab == 1 { tr("Nothing played yet") } else { tr("There’s no music in the queue.") }
    }
    /// The same two lists at the end of a longer page.
    pub fn lists_apple(&mut self, ui: &mut Ui) {
        let head = row(ui, 32.);
        self.queue_head_apple(ui, head);
        ui.space(8.);
        let (tab, opacity) = (self.v.queue_tab, ui.opacity);
        ui.opacity = opacity * self.queue_tab_shown(ui.ctx);
        let empty = if tab == 1 { self.nothing_played() } else { self.audio.upcoming.is_empty() };
        let from = ui.next_pos().y;
        self.queue_rows_apple(ui, tab);
        if empty {
            let a = row(ui, 60.);
            center(ui, a, Self::nothing_in(tab), 13., Weight::Regular, Color::white(0.45))
        }
        ui.opacity = opacity;
        let tall = ui.next_pos().y - from;
        self.v.apple.lists[tab.min(1) as usize] = tall;
        // A short list leaves as much room as the other one, or the tabs would move away from the pointer.
        let other = self.v.apple.lists[1 - tab.min(1) as usize].min(ui.clip.height() - 60.);
        ui.space(14. + (other - tall).max(0.))
    }
    fn queue_rows_apple(&mut self, ui: &mut Ui, tab: u8) {
        let was = std::mem::replace(&mut ui.spacing, 2.);
        if tab == 1 {
            self.played_apple(ui)
        } else {
            self.now_apple(ui);
            self.queue_groups(ui)
        }
        ui.spacing = was
    }
    /// The names of the two lists, with a line below them.
    fn queue_head_apple(&mut self, ui: &mut Ui, a: Rect) {
        let head = sub(a, 0., 0., a.width(), 30.);
        let sep_y = a.bottom();
        ui.painter().fill(rect(a.left(), sep_y, a.width(), 1.), 0., Color::white(0.12));
        // In some languages both only fit when they are smaller.
        let tabs = [tr("Queue"), tr("Recently played")];
        const BETWEEN: f32 = 22.;
        let long: f32 = tabs.iter().map(|l| ui.ctx.measure(l, 15., Weight::Bold).x).sum();
        let size = 15. * ((head.width() - 8. - BETWEEN) / long.max(1.)).min(1.);
        let mut x = head.left() + 4.;
        for (n, label) in tabs.into_iter().enumerate() {
            let w = ui.ctx.measure(label, size, Weight::Bold).x + 1.;
            let (r, h) = hit(ui, ("queue-tab", n), rect(x, head.top(), w, head.height() + 3.), label);
            let on = ui.ctx.animate_bool(r.id.with("on"), self.v.queue_tab == n as u8, Tuning::SNAP).clamp(0., 1.);
            text(ui, rect(x, head.top(), w, head.height()), label, size, Weight::Bold, Color::white(lerp(lerp(0.5, 0.8, h), 1., on)));
            ui.painter().fill(rect(x, sep_y - 1., w - 1., 2.), 1., Color::white(on));
            if r.clicked() {
                self.pick_queue_tab(ui.ctx, n as u8)
            }
            x += w + BETWEEN
        }
    }
    /// The song that plays, above what comes next.
    fn now_apple(&mut self, ui: &mut Ui) {
        const LIST: &str = "now";
        let Some(t) = self.audio.now_playing.clone() else { return };
        let head = row(ui, 32.);
        text(ui, sub(head, 4., 2., head.width() - 8., 26.), tr("Now playing"), 13., Weight::Semibold, MUTED);
        let b = row(ui, 48.);
        ui.space(8.);
        let (r, h) = hit(ui, LIST, b, item_title(&t.uri, &t.title));
        let picked = self.v.apple.line.as_ref().is_some_and(|l| l.0 == LIST && l.1 == t.uri);
        let by = ui.make_id((LIST, "by"));
        self.queue_row(ui, by, b, &recent_item_from_track(&t), t.explicit, &format_ms(t.duration_ms), h, (picked, true));
        self.v.right_targets.push((b, Menu::track(t.clone(), None)));
        let on_cover = ui.ctx.input.pointer.is_some_and(|p| playback::queue_cover(b).contains(p));
        if r.secondary_clicked {
            self.popup(ui.ctx, Menu::track(t, None))
        } else if r.clicked() && r.released && !on_cover {
            self.v.apple.line = Some((LIST.into(), t.uri, 0))
        } else if r.clicked() || r.double_clicked && !on_cover && !self.audio.is_on() {
            self.toggle()
        }
    }
    /// What was played, the last one first. As in the queue the cover plays, and a click elsewhere picks the
    /// line.
    fn played_apple(&mut self, ui: &mut Ui) {
        const LIST: &str = "played";
        self.know_played();
        let items = self.played_items();
        for (n, i) in items.iter().enumerate() {
            let b = row(ui, 48.);
            if !b.intersects(&ui.clip) {
                continue;
            }
            let (r, h) = hit(ui, (LIST, n), b, item_title(&i.uri, &i.title));
            let on = self.audio.now_playing.as_ref().is_some_and(|t| t.uri == i.uri);
            let picked = self.v.apple.line.as_ref().is_some_and(|l| l.0 == LIST && l.1 == i.uri && l.2 == n);
            let by = ui.make_id((LIST, n, "by"));
            self.queue_row(ui, by, b, i, false, "", h, (picked, on));
            let menu = self.played_menu(i);
            self.v.right_targets.push((b, menu.clone()));
            let on_cover = ui.ctx.input.pointer.is_some_and(|p| playback::queue_cover(b).contains(p));
            if r.secondary_clicked {
                self.popup(ui.ctx, menu)
            } else if r.clicked() && r.released && !on_cover {
                self.v.apple.line = Some((LIST.into(), i.uri.clone(), n))
            } else if r.clicked() || r.double_clicked && !on_cover {
                self.play_played(ui.ctx, i)
            }
        }
    }

    /// What stands in `a` where a song has no lyrics.
    pub fn no_lyrics_apple(ui: &mut Ui, a: Rect) {
        let mid = a.center();
        center(ui, Rect::from_center_size(mid - vec2(0., 21.), vec2(a.width(), 20.)), tr("No Lyrics Available"), 13., Weight::Bold, Color::white(0.45));
        let w = a.width().min(232.);
        let l = ui.layout_text(tr("There aren’t any lyrics available for this song."), &TextStyle::new(13.).wrap(w).align(TextAlign::Center));
        let b = rect(mid.x - w * 0.5, mid.y - 4., w, l.size.y);
        ui.painter().text_centered(b, &l, Color::white(0.55), 1.)
    }

    // ----- the big player -----

    /// The big player, `t` of the way up from the lower edge of the window.
    fn stage_apple(&mut self, ctx: &mut Context, t: f32) {
        let s = ctx.screen.translate(vec2(0., (ctx.screen.height() * (1. - t) * ctx.pixels_per_point).round() / ctx.pixels_per_point));
        let song = self.audio.now_playing.clone();
        let color = self.cover_color(song.as_ref().map(|t| (&t.art, t.color)));
        let id = Id::new("stage");
        let layer = ctx.layer(id, Order::Window);
        ctx.interact(id.with("block"), s, Rect::EVERYTHING, layer, Sense::Hover);
        let far = ctx.screen.expand(64.);
        // On to where the window is not seen any more, which the glass blurs as well.
        let face = Rect { min: vec2(far.left(), if t < 1. { s.top() } else { far.top() }), max: far.max };
        ctx.painter(layer, far).gradient(face, 0., color.lerp(Color::BLACK, 0.3), color.lerp(Color::BLACK, 0.72), vec2(0.3, 1.));
        if let Some(song) = &song {
            self.haze_on(ctx, layer, face, &song.art, 1., self.audio.is_playing())
        }
        Ui::new(ctx, layer, id, s).in_rect("all", s, |ui| {
            let a = ui.available();
            let (w, h) = (a.width(), a.height());
            let queue = self.v.pane == Pane::Queue;
            let words = self.v.stage.mode == 1 && song.is_some() && !queue;
            let beside = words || queue;
            let split = beside && w >= 820.;
            // Deck height without bottom volume (volume lives in the top-right glass capsule).
            const DECK: f32 = 152.;
            let most = if split { w * 0.34 } else { w * 0.56 };
            let z = (h - DECK - 120.).min(most).clamp(160., 520.);
            let mid = if split { w * 0.25 } else { w * 0.5 };
            let top = ((h - z - DECK) * 0.5).max(76.);
            let art = sub(a, (mid - z * 0.5).round(), top.round(), z, z);
            let deck = if beside && !split { z.max(320.).min(w - 60.) } else { z.max(280.) };
            let b = rect(a.left() + mid - deck * 0.5, if beside && !split { a.bottom() - DECK - 18. } else { art.bottom() + 22. }, deck, DECK);
            if !beside || split {
                if song.is_some() {
                    self.now_art(ui, art);
                } else {
                    ui.painter().fill(art, 12., Color::white(0.14));
                    app_mark(ui, Rect::from_center_size(art.center(), Vec2::splat((z * 0.42).round())));
                }
                let r = hit(ui, "art", art, self.play_state().1).0;
                if r.clicked() {
                    self.toggle()
                } else if r.secondary_clicked {
                    self.song_menu(ui.ctx)
                }
            }
            self.deck_apple(ui, b, song.as_ref());

            // Right column: lyrics (same position) or Continue Playing queue.
            let side = if split {
                rect(a.left() + w * 0.5, a.top() + 76., w * 0.5 - 48., h - 138.)
            } else {
                rect(a.left() + 40., a.top() + 68., w - 80., h - DECK - 96.)
            };
            if let (true, Some(song)) = (words, &song) {
                self.verse(ui, side, song, self.audio.position_ms, true)
            } else if queue {
                let q_rect = Rect::from_center_size(side.center(), vec2(side.width().min(540.), side.height()));
                self.continue_playing_apple(ui, q_rect);
            }

            // `Corner::Capsule` squares its ends off a little, which shows on ones as short as these.
            // Top-left Liquid Glass capsule: Close (X) + Mini Player (PiP), beside macOS traffic lights.
            let glass_mat = Material { dark_range: (0.08, 0.30), shadow: 0.12, ..ui.ctx.theme.regular };
            let top_y = a.top() + TOOLS;
            let can_mini = self.can_mini_player();
            let tl_x = if self.v.whole_screen || chrome::own_frame() { a.left() + 14. } else { a.left() + 80. };
            let tl_w = if can_mini { 66. } else { 32. };
            let tl_pill = rect(tl_x, top_y - 16., tl_w, 32.);
            stage_glass(ui, "stage-tl-pill", tl_pill, glass_mat);
            let close_at = vec2(tl_pill.left() + 17., tl_pill.center().y);
            if glyph(ui, "stage-close", close_at, 14., Icon::Close, tr("Close player"), 0.88, false).clicked() {
                (self.v.expanded, self.v.fullscreen) = (false, false)
            }
            if can_mini {
                let pip_at = vec2(tl_pill.right() - 18., tl_pill.center().y);
                if glyph(ui, "stage-mini", pip_at, 16., Icon::MiniPlayer, tr("Mini player"), 0.88, false).clicked() {
                    self.v.mini_requested = true;
                    (self.v.expanded, self.v.fullscreen) = (false, false);
                }
            }

            // Top-right Liquid Glass volume capsule (slider with thumb + speaker/mute icon).
            let vol_w = 166.;
            let vol_right = (a.right() - 14.).min(chrome::buttons(ui.ctx, self.v.whole_screen).left() - 8.);
            let vol_pill = rect(vol_right - vol_w, top_y - 16., vol_w, 32.);
            stage_glass(ui, "stage-vol-pill", vol_pill, glass_mat);
            let track = rect(vol_pill.left() + 14., vol_pill.center().y - 2.5, vol_w - 50., 5.);
            let vol_hit = rect(track.left() - 6., vol_pill.top(), track.width() + 12., vol_pill.height());
            let (to, _, vh) = slim_in(ui, "stage-volume", vol_hit, self.audio.volume, tr("Volume"), |_| track);
            if let Some(v) = to {
                self.set_volume_active(v)
            }
            // Crisp white pill thumb on the volume slider, matching Apple Music.
            let knob_x = track.left() + track.width() * self.audio.volume.clamp(0., 1.);
            let knob_w = lerp(18., 20., vh);
            let knob_h = lerp(11., 12., vh);
            let knob_cx = knob_x.clamp(track.left() + knob_w * 0.5, track.right() - knob_w * 0.5);
            ui.painter().fill(Rect::from_center_size(vec2(knob_cx, track.center().y), vec2(knob_w, knob_h)), Corner::Circular(knob_h * 0.5), Color::WHITE);
            let spk_at = vec2(vol_pill.right() - 18., vol_pill.center().y);
            let (si, slabel) = match self.speaker() {
                (i @ Icon::VolumeX, label) => (i, label),
                (i, _) => (i, tr("Mute  ·  M")),
            };
            if glyph(ui, "stage-mute", spk_at, 15., si, slabel, 0.82, false).clicked() {
                self.mute()
            }
            let wheel = ui.scroll_wheel(ui.make_id("stage-vol-wheel"), vol_pill, false, true);
            if wheel.y != 0. {
                self.set_volume_active((self.audio.volume + wheel.y / 56. * 0.05).clamp(0., 1.))
            }

            // Bottom-right Liquid Glass segmented toggle pill: [ Lyrics | Queue ].
            let br_pill = rect(a.right() - 88., a.bottom() - 48., 72., 34.);
            stage_glass(ui, "stage-br-pill", br_pill, glass_mat);
            let slots = [
                (vec2(br_pill.left() + 19., br_pill.center().y), Icon::Quote, "Lyrics", words, false),
                (vec2(br_pill.right() - 19., br_pill.center().y), Icon::ListBullet, "Queue", queue, true),
            ];
            for (center, icon, label, active, is_queue) in slots {
                let hit_r = Rect::from_center_size(center, Vec2::splat(30.));
                let (r, hv) = hit(ui, ("stage-seg", label), hit_r, tr(label));
                let d = press(ui, &r);
                let active_t = ui.ctx.animate_bool(r.id.with("on"), active, Tuning::SNAP).clamp(0., 1.);
                if active_t > 0.01 {
                    let circle = Rect::from_center_size(center, Vec2::splat(28. - d * 1.5));
                    ui.painter().fill(circle, Corner::Capsule, Color::white(0.88 * active_t));
                } else if hv > 0.01 {
                    let circle = Rect::from_center_size(center, Vec2::splat(28.));
                    ui.painter().fill(circle, Corner::Capsule, Color::white(0.10 * hv));
                }
                let icon_color = Color::white(lerp(0.82, 1., hv)).lerp(Color::hex(0x1c1c1e), active_t);
                ui.painter().icon(center, 15. * (1. - 0.08 * d), icon, icon_color);
                if r.hovered {
                    tooltip(ui.ctx, r.id, hit_r, tr(label))
                }
                if r.clicked() {
                    if is_queue {
                        self.flip(Pane::Queue)
                    } else {
                        self.v.pane = Pane::None;
                        self.show_mode(if words { 0 } else { 1 })
                    }
                }
            }
        })
    }
    /// Title, like/more buttons, seek line, and transport buttons below the big cover.
    fn deck_apple(&mut self, ui: &mut Ui, a: Rect, song: Option<&Track>) {
        let w = a.width();
        match song {
            Some(t) => {
                let about = sub(a, 0., 0., w - 76., 46.);
                self.v.right_targets.push((about, Menu::track(t.clone(), None)));
                self.song_lines(ui, about, t, 17., 15., 22., true);
            }
            None => {
                // Keep the empty deck quiet; the heart lives on the left of the song line.
                ui.painter().fill(Rect::from_center_size(vec2(a.left() + 14., a.top() + 22.), Vec2::splat(28.)), Corner::Capsule, Color::white(0.10));
                ui.painter().icon(vec2(a.left() + 14., a.top() + 22.), 13., Icon::HeartOutline, Color::white(0.45));
            }
        }
        if round(ui, "stage-more", vec2(a.right() - 14., a.top() + 22.), 28., Icon::Ellipsis, tr("More options"), false) {
            if let Some(t) = song {
                self.popup(ui.ctx, Menu::Short(Box::new(t.clone()), None))
            }
        }
        if song.is_none_or(|t| t.narration.is_none()) {
            let now = self.seek_apple(ui, sub(a, 0., 54., w, 16.), 5.);
            let duration = self.audio.duration_ms;
            let past = (duration as f32 * now) as u64;
            text(ui, sub(a, 0., 72., 80., 16.), &format_ms(past), 11., Weight::Medium, MUTED);
            right(ui, sub(a, w - 80., 72., 80., 16.), &format!("−{}", format_ms(duration.saturating_sub(past))), 11., Weight::Medium, MUTED)
        }
        let m = vec2(a.center().x, a.top() + 116.);
        let far = (w * 0.5 - 24.).min(176.);
        let step = (far / 2.5).min(72.);
        self.transport_apple(ui, [-2.5, -1.5, -0.5, 0.5, 1.5, 2.5].map(|n| m + vec2(n * step, 0.)), [43., 35., 18.], 0.92);
    }
    /// The heart that keeps a song, `size` points high, as much as `shown` says while it is not kept. On
    /// a line that is picked it has the color of what else is written there.
    #[allow(clippy::too_many_arguments)]
    pub fn heart_apple(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, t: &Track, shown: f32, size: f32, color: Option<Color>, sparks: bool) {
        if local_files::is_local_uri(&t.uri) || t.narration.is_some() {
            return;
        }
        let on = self.saved(&t.uri);
        let (r, h) = hit(ui, key, a, if on { tr("Remove from Liked Songs") } else { tr("Add to Liked Songs") });
        let c = if on { color.unwrap_or_else(accent_color) } else { color.unwrap_or_else(|| muted_color().lerp(text_color(), h)).fade(shown.max(h)) };
        let i = if on { Icon::Heart } else { Icon::HeartOutline };
        if !sparks::draw(ui, r.id, a.center(), size, i, c, color.unwrap_or_else(accent_color)) {
            ui.painter().icon(a.center(), size, i, c)
        }
        if r.clicked() {
            if sparks {
                sparks::start(ui.ctx, r.id, i)
            }
            self.like(ui.ctx, t)
        }
    }
    // ----- heads of pages -----

    /// Cover, title, artist, facts and buttons, all within the height of the cover.
    pub fn head_apple(&mut self, ui: &mut Ui, h: &Head, order: Option<&[usize]>) {
        let z = self.v.apple.room.at(ui.available_width(), cover_size);
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 7., 0., z, z), h.art, h.round, if h.liked { Icon::Heart } else { Icon::Music });
        let b = Rect { min: vec2(a.left() + z + 39., a.top()), max: vec2(a.right() - 12., a.bottom()) };
        let w = b.width();
        let large = ((z - 170.) / 50.).clamp(0., 1.);
        let (size, line) = (lerp(19., 26., large), lerp(24., 31., large));
        let l = clamp(ui, h.title, size, Weight::Bold, w, 2);
        let mut y = (z * 0.15 - (l.size.y - line) * 0.5).max(0.);
        ui.painter().text(vec2(b.left(), (b.top() + y).round()), &l, text_color());
        y += l.size.y;
        if !h.artists.is_empty() {
            let t = Track { artists: h.artists.to_vec(), ..Default::default() };
            self.artist_line_in(ui, ui.make_id("by"), sub(b, 0., y, w, line), &t, size, Weight::Regular, WHITE);
            y += line
        } else if !h.owner.is_empty() || h.members.len() > 1 {
            self.owner_links(ui, sub(b, 0., y, w, line), h, size, Weight::Regular, WHITE);
            y += line
        }
        // A playlist also says whom it is for and who can see it, a little further down.
        let low = h.rows.uri.starts_with("spotify:playlist:");
        let (down, size) = if low { ((y + 30.).min(z - 60.).max(y + 3.), 12.5) } else { (y + 3., 11.5) };
        // What it says about itself stands right above the buttons, on one line or on two. The second one
        // comes when asked for, and the first goes up for it. More than that goes below the head.
        let about = (!h.text.is_empty()).then(|| About::of(ui, &h.text, w));
        let end = z - 36. - 12.;
        let first = about.as_ref().map_or(end, |about| end - about.whole.size.y);
        let fits = about.as_ref().is_some_and(|about| about.whole.size.y < about.one * 2.5) && first >= y + 3. + 18. + 2.;
        let up = self.about_way(ui, ("up", h.rows.uri), fits);
        self.v.apple.about_up = up;
        let y = lerp(down, down.min(first - 18. - 8.).max(y + 3.), up);
        let mut facts = h.facts.join(" · ");
        if h.facts.len() > 3 && ui.ctx.measure(&facts, size * 0.84, Weight::Semibold).x > w {
            // Who can see it is the least of what a playlist says.
            facts = h.facts.iter().enumerate().filter(|f| f.0 != 1).map(|f| f.1.as_str()).collect::<Vec<_>>().join(" · ")
        }
        text_snug(ui, sub(b, 0., y, w, 18.), &facts, size, Weight::Semibold, MUTED);
        if let Some(about) = about.filter(|_| up > 0.01) {
            let t = self.about_way(ui, ("head", h.rows.uri), self.v.opened.contains(h.rows.uri));
            let high = about.height(t);
            let opacity = ui.opacity;
            ui.opacity *= up;
            self.about_in(ui, "head", h.rows.uri, &about, sub(b, 0., end - high, w, high), t);
            ui.opacity = opacity
        }
        self.actions_apple(ui, sub(b, 0., z - 36., w, 36.), h, order)
    }
    /// What a page says about itself where its head had no room for that, see [`Self::head_apple`]: one line,
    /// and the rest of it when asked for. Then the same text goes on below, and what is under it moves down.
    pub fn about_apple(&mut self, ui: &mut Ui, key: &str, s: &str) {
        let there = 1. - self.v.apple.about_up;
        if there < 0.01 {
            return;
        }
        let about = About::of(ui, s, ui.available_width().min(760.));
        let t = self.about_way(ui, ("below", key), self.v.opened.contains(key));
        let high = about.height(t);
        let line = row(ui, (high + 12.) * there);
        let opacity = ui.opacity;
        ui.opacity *= there;
        self.about_in(ui, "below", key, &about, sub(line, 0., 0., line.width(), high), t);
        ui.opacity = opacity
    }
    /// Goes to 1 while `on`. On a page that just came it is there at once, without a motion.
    fn about_way(&self, ui: &mut Ui, what: (&str, &str), on: bool) -> f32 {
        let id = ui.make_id(("about", what));
        let (seen, now) = (ui.ctx.try_get::<u64>(id), ui.ctx.frame);
        ui.ctx.set(id, now);
        if seen.is_none_or(|n| n + 1 < now) {
            ui.ctx.set(id, Spring::new(on as u8 as f32))
        }
        ui.ctx.animate_bool(id, on, Tuning::new(0.34, 1.)).clamp(0., 1.)
    }
    /// Draws it in `a`, which is as high as it is while `t` of it is open. The button is at the end of the
    /// last line.
    fn about_in(&mut self, ui: &mut Ui, place: &str, key: &str, about: &About, a: Rect, t: f32) {
        let clip = ui.clip;
        ui.clip = clip.intersect(a);
        ui.painter().text(a.min, if t > 0.001 { &about.whole } else { &about.short }, muted_color());
        ui.clip = clip;
        if about.link > 0. {
            let label = if self.v.opened.contains(key) { tr("Show less") } else { tr("Show more") };
            let at = rect(a.left() + about.words + 14., a.bottom() - about.one, about.link, about.one);
            if link_text_ex(ui, ("about-more", place), at, label, About::SIZE, Weight::Semibold, WHITE).0 && !self.v.opened.remove(key) {
                self.v.opened.insert(key.into());
            }
        }
    }
    /// Shuffle, play, and what can be done with the page, left to right.
    fn actions_apple(&mut self, ui: &mut Ui, a: Rect, h: &Head, order: Option<&[usize]>) {
        let (name, uri, raw) = (h.rows.name, h.rows.uri, h.rows.tracks);
        let count = order.map_or(raw.len(), <[usize]>::len);
        // Only a press needs the songs as they are shown.
        let shown = || order.map(|o| o.iter().filter_map(|&i| raw.get(i).cloned()).collect::<Vec<Track>>());
        let on = self.audio.is_context_active(uri);
        let mid = a.center().y;
        // All of them are there on every width. How close they stand depends on the room.
        let playing = on && self.audio.is_on();
        let label = if playing { tr("Pause") } else { tr("Play") };
        let random = count > 1 && !uri.starts_with("spotify:show:");
        let more = !self.more_on_top(uri);
        let mixes = self.pages.get(&self.route).is_some_and(|p| match &**p {
            Page::List(_) => !raw.is_empty(),
            Page::Album(_) => raw.len() > 1,
            _ => false,
        });
        let rounds = [random, h.saves.is_some(), h.download.is_some(), more].into_iter().filter(|there| *there).count();
        let word = ui.ctx.measure(label, 14.5, Weight::Semibold).x;
        // At the other end, in line with the songs, where it has room for its name.
        let mix_w = ui.ctx.measure(tr("Mix"), 14., Weight::Semibold).x + 51.;
        let before_mix = a.width() - mix_w;
        let mix_wide = mixes && rounds as f32 * 46. + (word + 60.).max(90.) <= before_mix;
        let (room, beside) = if mix_wide { (before_mix, rounds) } else { (a.width(), rounds + mixes as usize) };
        let (play_w, gap, bare) = action_sizes(room, beside, word);
        let t = ui.ctx.animate_bool(ui.make_id("bare-play"), bare, SHEET).clamp(0., 1.);
        let play_w = lerp(if bare { word + 34. } else { play_w }, 36., t);
        let step = 36. + gap;
        let mut x = a.left() + 18.;
        if count > 0 {
            if random {
                let (i, label) = self.shuffle_look(on);
                if round(ui, "random", vec2(x, mid), 36., i, label, on && self.audio.shuffle) {
                    if on {
                        self.toggle_shuffle_active()
                    } else {
                        self.player.set_shuffle(true);
                        self.start(name, uri, shown().as_deref().unwrap_or(raw), ui.ctx.frame as usize % count)
                    }
                }
                x += step
            }
            x -= 18.;
            if capsule(ui, "context", rect(x, a.top(), play_w, 36.), label, if playing { Icon::Pause } else { Icon::Play }) {
                if on { self.toggle() } else { self.start(name, uri, shown().as_deref().unwrap_or(raw), 0) }
            }
            x += play_w + gap + 18.
        }
        if let Some(kind) = h.saves {
            let saved = self.saved(uri);
            let label = match (matches!(kind, LibraryKind::Artist | LibraryKind::Show), saved) {
                (true, true) => tr("Following"),
                (true, false) => tr("Follow"),
                (false, true) => tr("Saved"),
                (false, false) => tr("Save"),
            };
            if round(ui, "save", vec2(x, mid), 36., if saved { Icon::Check } else { Icon::Plus }, label, false) {
                let item = LibraryItem { name: name.into(), uri: uri.into(), kind, art: h.art.clone(), ..Default::default() };
                self.change(ui.ctx, Change::Save(item, !saved))
            }
            x += step
        }
        if let Some(uri) = h.download {
            self.keep_round(ui, vec2(x, mid), uri, None);
            x += step
        }
        // Mostly that is at the top, next to the one for sharing.
        if more {
            if round(ui, "more", vec2(x, mid), 36., Icon::Ellipsis, tr("More options"), false) {
                self.popup(ui.ctx, Menu::Details(uri.into(), name.into(), h.own))
            }
            x += step
        }
        if mixes {
            let on = self.mixes(uri);
            let pressed = if mix_wide {
                pill(ui, "mix", rect(a.right() + 12. - mix_w, a.top(), mix_w, 36.), tr("Mix"), Some(Icon::Crossfade), on)
            } else {
                round(ui, "mix", vec2(x, mid), 36., Icon::Crossfade, tr("Mix"), on)
            };
            if pressed && uri.starts_with("spotify:album:") {
                self.request_mix_action(mixer::MixAction::Toggle(uri.into()), ui.ctx)
            } else if pressed {
                self.toggle_mix(uri)
            }
        }
    }
    /// The round button that downloads a list, or one `song`, and removes the download again.
    fn keep_round(&mut self, ui: &mut Ui, at: Vec2, uri: &str, song: Option<&Track>) {
        let uri = canonical_uri(uri);
        let b = Rect::from_center_size(at, Vec2::splat(36.));
        ui.painter().fill(b, Corner::Capsule, Color::white(0.12));
        let state = match self.download.as_ref().filter(|d| d.uri == uri) {
            Some(d) => DownloadButton::Active { done: d.done, total: d.total, canceling: d.canceling },
            None if self.is_downloaded(&uri) => DownloadButton::Done,
            None => DownloadButton::Idle,
        };
        let kind = match state {
            DownloadButton::Active { .. } => 1u8,
            DownloadButton::Done => 2,
            DownloadButton::Idle => 0,
        };
        if download_button(ui, "download", b.shrink(1.), state) {
            match kind {
                1 => self.cancel_download(ui.ctx, &uri),
                2 => self.remove_download(ui.ctx, &uri),
                _ => match song {
                    Some(t) => self.start_track_download(ui.ctx, t),
                    None => self.start_download(ui.ctx, &uri),
                },
            }
        }
    }
    /// The page of an episode, laid out like that of an album. The podcast under its name leads to its page.
    pub fn episode_apple(&mut self, ui: &mut Ui, e: &podcast::Episode) {
        let z = self.v.apple.room.at(ui.available_width(), cover_size);
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 7., 0., z, z), &e.art, false, Icon::Mic);
        let b = Rect { min: vec2(a.left() + z + 39., a.top()), max: vec2(a.right() - 12., a.bottom()) };
        let w = b.width();
        let large = ((z - 170.) / 50.).clamp(0., 1.);
        let (size, line) = (lerp(19., 26., large), lerp(24., 31., large));
        let l = clamp(ui, if e.name.is_empty() { tr("Untitled") } else { &e.name }, size, Weight::Bold, w, 2);
        let mut y = (z * 0.15 - (l.size.y - line) * 0.5).max(0.);
        ui.painter().text(vec2(b.left(), (b.top() + y).round()), &l, text_color());
        y += l.size.y;
        if link_text_ex(ui, "show", sub(b, 0., y, w, line), &e.show_name, size * 0.85, Weight::Regular, WHITE).0 {
            self.open(ui.ctx, &e.show_uri)
        }
        y += line;
        let facts = [e.publisher.clone(), self.episode_facts(e)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        self.facts_heard(ui, sub(b, 0., y + 3., w, 18.), &facts, e, 11.5, Weight::Semibold, MUTED);

        let t = e.as_track();
        let c = sub(b, 0., z - 36., w, 36.);
        let on = self.current(&e.uri);
        let playing = on && self.audio.is_on();
        let label = if playing { tr("Pause") } else { tr("Play") };
        let wide = (ui.ctx.measure(label, 14.5, Weight::Semibold).x + 60.).max(if w < 330. { 90. } else { 130. });
        if capsule(ui, "context", sub(c, 0., 0., wide, 36.), label, if playing { Icon::Pause } else { Icon::Play }) {
            if on { self.toggle() } else { self.single(&t) }
        }
        let mut at = vec2(c.left() + wide + 30., c.center().y);
        let saved = self.saved(&e.uri);
        if round(ui, "save", at, 36., if saved { Icon::Check } else { Icon::Plus }, if saved { tr("Saved") } else { tr("Save") }, false) {
            self.like(ui.ctx, &t)
        }
        at.x += STEP;
        if offline::can_download(&t) {
            self.keep_round(ui, at, &e.uri, Some(&t))
        }
        ui.space(24.);
        if !e.playable {
            para(ui, tr("This title may need a separate purchase or subscription."));
            ui.space(12.);
        }
        self.episode_words(ui, e)
    }
    /// The page of an artist: the name on their picture, the newest record next to the songs people
    /// play most, and shelves with the rest.
    pub fn artist_apple(&mut self, ui: &mut Ui, a: &ArtistPage, h: &Head) {
        ui.spacing = 0.;
        let tall = if a.header_art.sources.is_empty() { BARE_HEAD } else { artist_head(ui.available_width() + 2. * PAD) - TOP };
        let b = row(ui, tall);
        let mid = b.center().x;
        let l = clamp(ui, h.title, 42., Weight::Bold, b.width(), 1);
        ui.painter().text(vec2((mid - l.size.x * 0.5).round(), (b.bottom() - 131. - l.size.y * 0.5).round()), &l, text_color());
        let y = b.bottom() - 56.;
        let ts = h.rows.tracks;
        if !ts.is_empty() {
            let on = self.audio.is_context_active(&a.uri);
            let playing = on && self.audio.is_on();
            let c = Rect::from_center_size(vec2(mid, y), Vec2::splat(72.));
            let (r, hover) = hit(ui, "context", c, if playing { tr("Pause") } else { tr("Play") });
            let d = press(ui, &r);
            ui.painter().fill(c.expand(1.5 * hover - 3. * d), Corner::Capsule, Color::WHITE);
            let stalled = on && self.audio_stalled(ui.ctx);
            if stalled {
                ui.in_rect("wait", c.shrink(20.), |ui| ui.add(Spinner::new().size(32.).color(Color::BLACK)));
            } else {
                ui.painter().icon(c.center() + vec2(if playing { 0. } else { 1. }, 0.), 44., if playing { Icon::Pause } else { Icon::Play }, Color::hex(0x1c1c1e))
            }
            if r.clicked() {
                if on { self.toggle() } else { self.start(&a.name, &a.uri, ts, 0) }
            }
        }
        if round(ui, "about", vec2(mid - 84., y), 48., Icon::InfoMark, tr("About the artist"), false) {
            self.open_artist_modal(&a.uri, ui.ctx.time)
        }
        let saved = self.saved(&a.uri);
        if round(ui, "save", vec2(mid + 84., y), 48., if saved { Icon::Heart } else { Icon::HeartOutline }, if saved { tr("Following") } else { tr("Follow") }, saved) {
            let item = LibraryItem { name: a.name.clone(), uri: a.uri.clone(), kind: LibraryKind::Artist, art: a.art.clone(), ..Default::default() };
            self.change(ui.ctx, Change::Save(item, !saved))
        }
        ui.space(11.);
        let (w, room, gap) = (ui.available_width(), self.v.apple.room, self.look.space);
        let [shut, open] = room.columns(ui.ctx, "records", w, record_columns);
        let [alone, beside] = room.ends(w);
        let size = room.between([record_size(alone, shut, gap), record_size(beside, open, gap)]);
        self.newest_and_top(ui, a, &h.rows);
        self.discography_shelf(ui, a, size);
        let made = {
            // Those on the last shelf are by others, whose names stay.
            let guest = |c: &Card| Card { title: record_title(&c.title, a.releases.get(&c.uri)), ..c.clone() };
            let make = || ArtistCards {
                records: [&a.albums, &a.singles, &a.compilations].map(|r| record_cards(a, r.iter())),
                guest: a.appears_on.iter().map(guest).collect(),
                bio: strip_html(&a.bio),
            };
            match self.page_of(&Route::item(&a.uri), a) {
                Some(page) => remember(ui.ctx, Id::new(("artist-cards", &a.uri)), page, make),
                None => Rc::new(make()),
            }
        };
        for (title, records) in ["Albums", "Singles & EPs", "Compilations"].into_iter().zip(&made.records) {
            // It leads to all of that kind, on the page with all records.
            let (here, all) = (self.route.clone(), Route::Records(a.uri.clone()));
            self.shelf_strip_to(ui, title, None, records, size, Some((all.clone(), 0)));
            if self.route != here && self.route == all {
                self.v.apple.kinds.insert(all, title);
            }
        }
        self.shelf_strip_to(ui, "Appears on", None, &made.guest, size, Some((Route::Shelf(a.uri.clone(), ArtistShelf::AppearsOn), 0)));
        self.shelf_strip_to(ui, "Similar artists", None, &a.related, FACE, Some((Route::Shelf(a.uri.clone(), ArtistShelf::Related), 0)));
        self.shelf_strip_to(ui, &pages::shelf_title(ArtistShelf::Featuring, &a.name), None, &a.featuring, size, Some((Route::Shelf(a.uri.clone(), ArtistShelf::Featuring), 0)));
        ui.space(24.);
        section_title(ui, tr("About"));
        ui.space(2.);
        let facts = tf("{count} monthly listeners", &[("count", &format_count(a.monthly_listeners))]);
        let line = row(ui, 22.);
        text(ui, line, &facts, 13., Weight::Medium, WHITE);
        if !made.bio.is_empty() {
            ui.space(4.);
            self.blurb(ui, "bio", &made.bio, 5)
        }
    }
    /// The page of `route`, if that is still the one with `a`. While it fades out it may be another one.
    fn page_of(&self, route: &Route, a: &ArtistPage) -> Option<Same> {
        self.pages.get(route).filter(|p| matches!(&***p, Page::Artist(x) | Page::Records(x) if std::ptr::eq(x, a))).cloned().map(Same)
    }
    /// One of `kinds` for the page of `route`, with a line of buttons for them where there are several.
    fn pick_kind<'a>(&mut self, ui: &mut Ui, route: Route, mut kinds: Vec<(&'static str, Vec<&'a Card>)>) -> (&'static str, Vec<&'a Card>) {
        let on = self.v.apple.kinds.get(&route).and_then(|k| kinds.iter().position(|x| x.0 == *k)).unwrap_or(0);
        if kinds.len() > 1 {
            let labels: Vec<&str> = kinds.iter().map(|k| tr(k.0)).collect();
            if let Some(n) = self.choices(ui, "kinds", &labels, on) {
                self.v.apple.kinds.insert(route, kinds[n].0);
                ui.ctx.request_repaint()
            }
        }
        kinds.swap_remove(on)
    }
    /// The records of an artist in one row, first those that are played the most. The title leads to all
    /// of them with their songs.
    fn discography_shelf(&mut self, ui: &mut Ui, a: &ArtistPage, w: f32) {
        // The one that came out last is the first of the popular ones.
        let last = a.latest.as_ref();
        let popular = last.into_iter().chain(a.popular.iter().filter(|c| last.is_none_or(|l| l.uri != c.uri)));
        let kinds = kinds(a, ("Popular releases", if a.popular.is_empty() { Vec::new() } else { popular.collect() }));
        if kinds.is_empty() {
            return;
        }
        ui.space(22.);
        let head = row(ui, 34.);
        if self.section_link(ui, "discography", sub(head, 0., 0., head.width(), 30.), tr("Discography"), true) {
            self.go(Route::Records(a.uri.clone()))
        }
        ui.space(4.);
        let (label, cards) = self.pick_kind(ui, Route::item(&a.uri), kinds);
        ui.space(14.);
        let line = row(ui, w + 50.);
        let bleed = (line.left() - ui.clip.left(), ui.clip.right() - line.right());
        if line.expand(COVERS_BLUR * 0.5).intersects(&ui.clip) {
            let latest = |c: &Card| last.is_some_and(|l| l.uri == c.uri).then(|| tr("Latest release"));
            let cards: Vec<Card> = cards.into_iter().map(|c| dated_record(a, c, latest(c))).collect();
            self.strip_row(ui, &format!("discography-{label}"), line, &cards, w, bleed, &mut Vec::new());
        }
    }
    /// All records of an artist, with their songs or as a grid.
    pub fn discography(&mut self, ui: &mut Ui, a: &ArtistPage) {
        ui.spacing = 0.;
        let i = LibraryItem { uri: a.uri.clone(), name: a.name.clone(), kind: LibraryKind::Artist, art: a.art.clone(), ..Default::default() };
        self.records_apple(ui, &i, Some(a))
    }
    /// The menu of a record on the page of an artist, which is that of Spotify.
    pub fn record_target(&self, c: &Card) -> Option<Menu> {
        let Some(Page::Artist(a) | Page::Records(a)) = self.pages.get(&self.route).map(AsRef::as_ref).filter(|_| css::apple() && c.uri.starts_with("spotify:album:")) else { return None };
        // The titles on that page say more than the name.
        let own = a.albums.iter().chain(&a.singles).chain(&a.compilations).chain(&a.latest).find(|x| x.uri == c.uri);
        let (name, by) = own.map_or((&c.title, &c.subtitle), |x| (&x.title, &a.name));
        Some(Menu::Record(Box::new(LibraryItem { uri: c.uri.clone(), name: name.clone(), subtitle: by.clone(), kind: LibraryKind::Album, art: c.art.clone(), ..Default::default() })))
    }
    fn newest_and_top(&mut self, ui: &mut Ui, a: &ArtistPage, rows: &Rows) {
        const SONG: f32 = 56.;
        const ART: f32 = 160.;
        let w = ui.available_width();
        let gap = self.look.space;
        let room = self.v.apple.room;
        let last = || a.albums.iter().chain(&a.singles).max_by_key(|c| year(&c.subtitle).unwrap_or(0));
        let newest = a.latest.as_ref().or_else(last).map(|c| {
            // The day, the title, and how many songs there are.
            let facts = a.releases.get(&c.uri);
            let when = facts.map(|f| pages::day(&f.date, true)).filter(|s| !s.is_empty());
            let when = when.or_else(|| facts.and_then(|f| f.year).or_else(|| year(&c.subtitle)).map(|y| y.to_string())).unwrap_or_default();
            let songs = facts.and_then(|f| f.songs).map(|n| tf(if n == 1 { "{count} song" } else { "{count} songs" }, &[("count", &format_count(n))]));
            (c, record_title(&c.title, facts), when, songs.unwrap_or_default())
        });
        let n = rows.tracks.len();
        let both = newest.is_some() && n > 0;
        // The newest record is as wide as what is written next to its cover.
        let need = newest.as_ref().map_or(0., |(_, title, when, songs)| {
            let [title, songs] = [title, songs].map(|s| ui.ctx.measure(s, 15., Weight::Regular).x);
            title.min(190.).max(songs).max(ui.ctx.measure(when, 11.5, Weight::Semibold).x).max(100.) + 4.
        });
        let wide_as = |w: f32| (ART + 16. + need + gap + 14.).min(song_pitch(w, song_columns(w)));
        // How many columns of songs there are next to it, or below each other with nothing next to them.
        let ends = room.ends(w);
        let side = ends.map(|w| both && song_columns(w) > 1.);
        let cols = [0, 1].map(|i| {
            let (w, all) = (ends[i], song_columns(ends[i]));
            if side[i] { ((w - wide_as(w)) / 310.).floor().max(all - 1.) } else { all }
        });
        // While the window changes its size they get more or fewer little by little.
        let mut soft = |key: &str, i: usize, to: f32| ui.ctx.animate(Id::new(("top-songs", key, i)), to, SHEET);
        let next = [0, 1].map(|i| soft("side", i, side[i] as u8 as f32).clamp(0., 1.));
        let many = [0, 1].map(|i| soft("columns", i, cols[i]).max(1.));
        let lefts = [0, 1].map(|i| wide_as(ends[i]) * next[i]);
        let pitch = room.between([0, 1].map(|i| (ends[i] - lefts[i] - 2. * (many[i] - 1.).max(next[i]).clamp(0., 1.)) / many[i]));
        let (next, left) = (room.between(next), room.between(lefts));
        let key = format!("{:?}", self.route);
        let open = self.v.opened.contains(&key);
        // Three below each other, and what follows is scrolled to. The arrow shows all of them below each
        // other. Without the sheet and next to it they are in other places then.
        let lines = cols.map(|cols| if open { n.div_ceil(cols as usize) } else { 3.min(n) }.max(1));
        let page = room.target(cols);
        let tall = if n > 0 { room.between(lines.map(|l| l as f32)) * SONG } else { 0. };
        let high = if newest.is_some() { tall.max(ART) } else { tall };
        let b = row(ui, 36. + high);
        if !b.expand(COVERS_BLUR * 0.5).intersects(&ui.clip) {
            return;
        }
        // Where only one column has room the newest record is the first of them, and scrolls away.
        let lead = if both { pitch * (1. - next) } else { 0. };
        let max = (lead + room.between([0, 1].map(|i| n.div_ceil(lines[i]) as f32 - many[i])) * pitch).max(0.);
        // Up to the edge of the window, where the next column begins to show, and to the sidebar. Next to
        // the newest record the songs fade out before they reach it.
        const FADE: f32 = 14.;
        let from = if next > 0.99 { b.left() + left - FADE } else { ui.clip.left() };
        let view = Rect { min: vec2(from, b.top() + 36.), max: vec2(ui.clip.right(), b.top() + 36. + high) };
        let start = b.left() + left - from;
        let mut x = 0.;
        if n > 0 {
            ui.in_rect("top-strip", view, |ui| {
                const KEY: &str = "Top songs";
                // The same column stays at the start while they change their size.
                let id = ui.make_id("kept");
                let was: Option<(f32, f32)> = ui.ctx.try_get(id);
                ui.ctx.set(id, (pitch, lead));
                let at = scroll_offset(ui, "strip").x;
                if let Some((old, before)) = was.filter(|w| *w != (pitch, lead) && at > 0.) {
                    let to = if at >= before - 1. { lead + (at - before) / old.max(1.) * pitch } else { at * lead / before };
                    restore_scroll_offset(ui, "strip", vec2(to.clamp(0., max), 0.))
                }
                let fade = if next > 0.99 { FADE } else { 0. };
                ScrollArea::horizontal().id("strip").speed(motion::speed(Move::Shelves)).height(view.height()).fade_sides(fade, 0.).show(ui, |ui| {
                    ui.spacing = 0.;
                    let area = ui.allocate(vec2(max + view.width(), view.height()));
                    for i in 0..n {
                        // Down first and then across, as in Music.
                        let x = start + lead + room.between(lines.map(|l| (i / l) as f32)) * pitch;
                        let y = room.between(lines.map(|l| (i % l) as f32)) * SONG;
                        let c = sub(area, x, y, pitch - gap, SONG);
                        if from < SIDE + 1. && c.left() < SIDE {
                            let art = &rows.tracks[i].art;
                            self.below_side_art(ui, sub(c, 0., 4., 48., 48.), art, Corner::Radius(cover_radius(48.)))
                        }
                        if c.intersects(&ui.clip) {
                            let l = room.target(lines);
                            self.song_cell(ui, c, a, rows, i, i % l + 1 < l && i + 1 < n)
                        }
                    }
                });
                self.strip_settles(ui, pitch, max);
                x = scroll_position(ui, "strip").x;
                // In the margins of the page, or between the record and the songs, and not on the covers.
                let first = if next > 0.99 { b.left() + left - gap * 0.5 } else { b.left() - PAD * 0.5 };
                let ends = (first - pages::PADDLE.x * 0.5, view.right().min(self.v.apple.free) - PAD * 0.5 - pages::PADDLE.x * 0.5);
                self.strip_arrows(ui, KEY, view, ends, view.top() + tall * 0.5, page * pitch, max)
            })
        }
        // The title tells which of the two is there.
        let gone = if lead > 1. { (x / lead).clamp(0., 1.) } else { 0. };
        let old = ui.opacity;
        if n > 0 {
            let seen = if both { next.max(gone * 2. - 1.) } else { 1. };
            ui.opacity = old * seen;
            let more = seen > 0.5 && (n > 3 * page as usize || open);
            if seen > 0.01 && self.section_link(ui, "top-songs", sub(b, left, 0., w - left, 26.), tr("Top songs"), more) && !self.v.opened.remove(&key) {
                self.v.opened.insert(key);
            }
            ui.opacity = old
        }
        let Some((c, title, when, songs)) = newest else { return };
        let seen = next.max(1. - gone * 2.);
        ui.opacity = old * seen;
        if seen > 0.01 {
            text(ui, sub(b, 0., 0., w, 26.), tr("Latest release"), section_size(), Weight::Bold, WHITE)
        }
        ui.opacity = old;
        let first = lerp(w.min(420.), left - gap, next).max(ART + 60.);
        let words = (first - ART - 16.).max(60.);
        let b = sub(b, -x * (1. - next), 36., first, ART);
        let art = sub(b, 0., 0., ART, ART);
        if art.left() < SIDE {
            self.below_side_art(ui, art, &c.art, Corner::Radius(cover_radius(ART)))
        }
        if !b.intersects(&ui.clip) {
            return;
        }
        self.card(ui, "newest", b, c, self.card_target(c), (art, false), |d, ui, r, h| {
            d.cover(ui, art, &c.art, false, Icon::Music);
            let title = clamp(ui, &title, 15., Weight::Regular, words, 3);
            let y = (ART - title.size.y - 40.) * 0.5;
            text(ui, sub(art, ART + 16., y, words, 18.), &when, 11.5, Weight::Semibold, MUTED);
            ui.painter().text(vec2(art.left() + ART + 16., art.top() + y + 19.), &title, text_color());
            text(ui, sub(art, ART + 16., y + 21. + title.size.y, words, 20.), &songs, 15., Weight::Regular, MUTED);
            d.card_play(ui, r.id, sub(art, 10., 120., 30., 30.), c, h.max(d.plays(c)))
        })
    }
    /// A song with its cover, and album and year below the title.
    fn song_cell(&mut self, ui: &mut Ui, b: Rect, a: &ArtistPage, list: &Rows, i: usize, line: bool) {
        let t = &list.tracks[i];
        self.v.right_targets.push((b, Menu::track(t.clone(), None)));
        let name = if t.title.is_empty() { tr("Untitled") } else { item_title(&t.uri, &t.title) };
        let (r, _) = hit(ui, ("song", i, &t.uri), b, name);
        let h = ui.ctx.animate_bool(r.id.with("inside"), r.hovered || self.over(ui, b), Tuning::SNAP).clamp(0., 1.);
        let on = self.current(&t.uri);
        let art = sub(b, 0., 4., 48., 48.);
        self.cover(ui, art, &t.art, false, Icon::Music);
        self.cover_play(ui, art, h, on);
        let x = 60.;
        let w = b.width() - x - 40.;
        let mark = if t.explicit { 18. } else { 0. };
        let wide = ui.ctx.measure(name, 13.5, Weight::Regular).x.min(w - mark);
        let top = sub(b, x, 11., wide + 1., 18.);
        text(ui, top, name, 13.5, Weight::Regular, if on { accent_color() } else { WHITE });
        if t.explicit {
            explicit(ui, top.right(), top.center().y);
        }
        let below = t.album.as_ref().map_or_else(|| t.artist_names.clone(), |al| {
            let facts = a.releases.get(&al.uri);
            let name = record_title(&al.name, facts);
            facts.and_then(|f| f.year).map_or(name.clone(), |y| format!("{name} · {y}"))
        });
        let kept = self.kept_mark(ui, &t.uri, b.left() + x, b.top() + 37.);
        let line_2 = sub(b, x + kept, 28., w - kept, 18.);
        match t.album.as_ref().filter(|al| !al.uri.is_empty()) {
            Some(al) => {
                if link_text_ex(ui, ("album", i), line_2, &below, 13., Weight::Regular, MUTED).0 {
                    self.open(ui.ctx, &al.uri)
                }
            }
            None => text(ui, line_2, &below, 13., Weight::Regular, MUTED),
        }
        if line {
            ui.painter().fill(sub(b, x, b.height() - 0.5, b.width() - x, 1.), 0., Color::white(0.1))
        }
        let dots = glyph(ui, ("dots", i), vec2(b.right() - 20., b.center().y), 19., Icon::Ellipsis, tr("Song options"), 0.75, false);
        if dots.clicked() {
            self.popup(ui.ctx, Menu::Short(Box::new(t.clone()), Some(a.uri.clone())))
        } else if r.secondary_clicked {
            self.popup(ui.ctx, Menu::track(t.clone(), None))
        } else if r.clicked() {
            self.play_index(list.name, list.uri, list.tracks, i, ui.ctx.time)
        }
    }
    /// What a small cover shows under the pointer, and while its song plays.
    pub fn cover_play(&mut self, ui: &mut Ui, art: Rect, h: f32, on: bool) {
        let shown = h.max(on as u8 as f32);
        if shown < 0.01 {
            return;
        }
        on_color(ui, |ui| {
            ui.painter().fill(art, cover_radius(art.width()), Color::black(0.5 * shown));
            if on && h < 0.5 {
                bars(ui, art.center(), art.width() * 0.4, self.audio.is_on())
            } else {
                let i = if on && self.audio.is_on() { Icon::Pause } else { Icon::Play };
                ui.painter().icon(art.center(), art.width() * 0.44, i, Color::white(h))
            }
        })
    }
    /// The title of a section. With `more` it has an arrow and can be pressed.
    pub fn section_link(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, label: &str, more: bool) -> bool {
        let size = section_size();
        let w = ui.ctx.measure(label, size, Weight::Bold).x.min(a.width() - 18.);
        text(ui, sub(a, 0., 0., w + 1., a.height()), label, size, Weight::Bold, WHITE);
        if !more {
            return false;
        }
        let (r, h) = hit(ui, key, sub(a, 0., 0., w + 18., a.height()), label);
        ui.painter().icon(vec2(a.left() + w + 9. + 2. * h, a.center().y + 0.5), 13., Icon::ChevronRight, muted_color().lerp(text_color(), h));
        r.clicked()
    }

    // ----- songs -----

    /// The line at the end of the column `n` in the head `a` of a list. It is dragged, and a double click
    /// puts it back.
    fn column_edge(&mut self, ui: &mut Ui, a: Rect, x: f32, n: usize, kind: Columns, (lead, free, words): (f32, f32, f32)) {
        let at = a.left() + x;
        let r = ui.interact(ui.make_id(("column", n)), Rect::from_center_size(vec2(at, a.center().y), vec2(14., a.height())), Sense::Drag);
        let h = ui.ctx.animate_bool(r.id.with("hover"), r.hovered || r.held, Tuning::SNAP).clamp(0., 1.);
        ui.painter().fill(rect(at - 0.5, a.top() + 5., 1., 14.), 0., Color::white(lerp(0.16, 0.6, h)));
        if r.hovered || r.held {
            ui.ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal
        }
        let saved = &mut self.extra.song_columns[kind.record() as usize];
        if r.double_clicked {
            *saved = [0.; 2]
        } else if let Some(p) = r.pointer.filter(|_| r.held && r.delta.x != 0.) {
            let mut cuts = column_cuts(*saved, kind, free, words);
            // Behind each column there is a gap, and the line is in the middle of it.
            // Far outside of the list it stays at the end, because 0 and 1 are the usual place.
            cuts[n] = ((p.x - a.left() - lead - 8. - 16. * n as f32) / free).clamp(0.001, 0.999);
            let cuts = column_cuts(cuts, kind, free, words);
            // A list without the last column keeps where it is on the others.
            *saved = if kind.two() { [cuts[0], saved[1]] } else { cuts }
        }
        if r.released {
            self.save()
        }
    }

    /// The name of the column `n` of a list in `a`, which sorts the list. The arrow tells that it does by
    /// this one, and `desc` which way. Returns whether it was pressed.
    fn column_name(&mut self, ui: &mut Ui, n: usize, a: Rect, label: &str, desc: Option<bool>) -> bool {
        let caret = if desc.is_some() { 18. } else { 0. };
        let room = (a.width() - caret).max(0.);
        let w = ui.ctx.measure(label, 11., Weight::Semibold).x.min(room);
        let (r, h) = hit(ui, ("sort", n), Rect { max: vec2(a.max.x.min(a.left() + w + 24.), a.max.y), ..a }, label);
        let on = ui.ctx.animate_bool(r.id.with("on"), desc.is_some(), Tuning::SNAP).clamp(0., 1.);
        text(ui, sub(a, 0., 0., (w + 1.).min(room), a.height()), label, 11., Weight::Semibold, muted_color().lerp(text_color(), on.max(h)));
        if let Some(desc) = desc {
            let i = if desc { Icon::CaretDown } else { Icon::CaretUp };
            ui.painter().icon(vec2((a.left() + w + 10.).min(a.right() - 6.), a.center().y), 12., i, accent_color().fade(on))
        }
        r.clicked()
    }

    /// The songs of a page: with numbers on an album, and with covers and columns elsewhere.
    pub fn rows_apple(&mut self, ui: &mut Ui, list: Rows) {
        let named = list.art || list.uri.starts_with("spotify:album:");
        self.rows_ex(ui, list, named, None)
    }
    /// Those rows, with columns behind the title only where they are `named`. `ends` is how wide they are
    /// without the sheet and next to it, where that is not the same as for the page.
    fn rows_ex(&mut self, ui: &mut Ui, list: Rows, named: bool, ends: Option<[f32; 2]>) {
        let w = ui.available_width();
        let ts = list.tracks;
        let len = list.order.map_or(ts.len(), |o| o.len().min(ts.len()));
        let choosing = self.v.selecting && canonical_uri(list.uri) == self.v.selection_uri;
        if choosing {
            self.track_selection_bar(ui, &list)
        }
        if let Some((_, song)) = self.v.apple.mark.take_if(|m| m.0 == list.uri) {
            let at = |i: &usize| ts.get(list.order.map_or(*i, |o| o[*i])).is_some_and(|t| t.uri == song);
            self.v.apple.line = (0..len).find(at).map(|i| (list.uri.to_owned(), song, i))
        }
        let record = list.uri.starts_with("spotify:album:");
        let h = if list.art { 52. } else { 46. };
        // The number, and then the cover.
        let lead = if list.art { 92. } else { 42. };
        // Right edge of the time, with the menu behind it.
        let time = w - 55.;
        let plays = record && ts.iter().any(|t| t.playcount.is_some());
        let added_by = list.added_by;
        let has_by = added_by.is_some_and(|b| b.iter().take(30).any(|m| !library::member_name(m).is_empty()));
        let dated = !record && (has_by || ts.iter().take(30).any(|t| !t.added_at.is_empty()));
        let kind = match (record, plays, dated) {
            (true, true, _) => Columns::Plays,
            (true, ..) => Columns::Record,
            (_, _, true) => Columns::Dated,
            _ => Columns::List,
        };
        // The heart is in front of the time.
        let free = time - 90. - lead;
        // How much is there of the second and of the third column, which come and go while the sheet moves.
        // The last one goes first.
        let room = self.v.apple.room;
        let has = |least: f32| if named { room.at(w, |w| (w - 145. - lead >= least) as u8 as f32) } else { 0. };
        // And how much of them the listener wants, which a right click on their names asks for.
        let hidden = self.extra.song_hidden[record as usize];
        let wanted = [0, 1].map(|n| ui.ctx.animate_bool(Id::new(("song-column", record, n)), !hidden[n], SHEET).clamp(0., 1.));
        // The third one needs what its longest values take, with the gaps on both sides.
        // Long translated headers truncate with an ellipsis instead of hiding the column early.
        let words = match kind {
            Columns::Plays => {
                let most = ts.iter().filter_map(|t| t.playcount).max().unwrap_or(0);
                ui.ctx.measure(&format_count(most), 13., Weight::Regular).x.max(52.)
            }
            Columns::Dated => {
                let widest = if has_by {
                    added_by.unwrap_or(&[])
                        .iter()
                        .take(30)
                        .map(|m| ui.ctx.measure(library::member_name(m), 13., Weight::Regular).x)
                        .fold(0., f32::max)
                } else {
                    let days = ["2020-09-28T00:00:00Z"].into_iter().chain(ts.iter().take(30).map(|t| t.added_at.as_str()));
                    days.map(|d| ui.ctx.measure(&format_added_at(d), 13., Weight::Regular).x).fold(0., f32::max)
                };
                widest.max(64.)
            }
            _ => 0.,
        } + 34.;
        let shown = has(TITLE_COLUMN + COLUMN) * wanted[0];
        let last = !kind.two();
        let behind = if last { has(TITLE_COLUMN + if hidden[0] { 0. } else { COLUMN } + words) * wanted[1] } else { 0. };
        // Without the third one the first two share its place.
        let fewer = match kind {
            Columns::Plays => Columns::Record,
            Columns::Dated => Columns::List,
            kind => kind,
        };
        let saved = self.extra.song_columns[record as usize];
        let (two, three) = (column_cuts(saved, fewer, free, words), column_cuts(saved, kind, free, words));
        let cuts = [lerp(two[0], three[0], behind), lerp(1., three[1], behind)];
        let kind = if behind > 0.5 { kind } else { fewer };
        // Without columns the plays stand in front of the heart, and below the title where that would have
        // too little room next to them.
        // The largest number is not always the widest one.
        let count_w = if plays && !named { ts.iter().filter_map(|t| t.playcount).map(|n| ui.ctx.measure(&format_count(n), 13., Weight::Regular).x).fold(0., f32::max).ceil() + 2. } else { 0. };
        // They go there as far as the sheet is out, or on their own when the window gets narrower.
        let [down, left] = if plays && !named {
            let ends = ends.unwrap_or(room.ends(w));
            plays_way(room.between([0, 1].map(|e| {
                let narrow = ends[e] - (w - free) - count_w - 16. < 150.;
                ui.ctx.animate_bool(Id::new(("plays-below", list.uri, e)), narrow, SHEET).clamp(0., 1.)
            })))
        } else {
            [1.; 2]
        };
        // Without the second one the title goes on up to the third.
        let title_w = free * lerp(cuts[1], cuts[0], shown) - (count_w + 16.) * (1. - left);
        let by = (lead + free * cuts[0] + 16., free * (cuts[1] - cuts[0]) - 16. * (1. - behind));
        // When a song was added, or how often it was played.
        let third = (by.0 + by.1 + 16., (free * (1. - cuts[1]) - 32.).max(0.));
        // It is only seen where it has room for its words.
        let behind = (behind * 2. - 1.).max(0.);
        if named {
            let a = row(ui, 28.);
            // Anywhere in this line, also next to the names.
            let columns = Menu::Columns { album: record, last };
            self.v.right_targets.push((a, columns.clone()));
            if ui.ctx.input.secondary_clicked && self.over(ui, a) {
                self.popup(ui.ctx, columns)
            }
            let old = ui.opacity;
            use PlaylistSort as By;
            let names = if record { [("Song", By::Title), ("Artist", By::Artist), ("Plays", By::Plays)] } else if has_by { [("Title", By::Title), ("Album", By::Album), ("Added by", By::Added)] } else { [("Title", By::Title), ("Album", By::Album), ("Date added", By::Added)] };
            let liked = matches!(list.uri, LIKED | LIKED_SONGS_URI);
            let sorts = ts.len() > 1 && (liked || record || matches!(self.pages.get(&self.route).map(AsRef::as_ref), Some(Page::List(l)) if l.uri == list.uri));
            let sort = Some(self.playlist_sort_for(list.uri, liked)).filter(|_| sorts);
            // The first column is that of the artists too where they have none.
            let artists = !(record && shown > 0.5) && sort.is_some_and(|s| s.key == By::Artist);
            let names = [(lead, title_w), by, third].into_iter().zip(names).enumerate();
            let edges = [shown >= 0.5, !kind.two()];
            center(ui, sub(a, 3., 0., 34., 24.), "#", 11., Weight::Semibold, MUTED);
            let seen = [1., shown, behind];
            for ((n, ((x, w), (label, key))), seen) in names.zip(seen).filter(|n| n.1 > 0.01) {
                ui.opacity = old * seen;
                let label = if n == 0 && artists { tr("Artist") } else { tr(label) };
                let reserve = if n == 1 && !record { library::year_space(w, self.extra.show_release_year) } else { 0. };
                let b = sub(a, x, 0., (w - reserve).max(0.), 24.);
                if reserve > 0. {
                    let year = sub(a, x + w - reserve, 0., reserve, 24.);
                    if let Some(sort) = sort {
                        if self.column_name(ui, 3, year, tr("Year"), (sort.key == By::Year).then_some(sort.desc)) {
                            self.v.apple.mark = self.v.apple.line.take().filter(|l| l.0 == list.uri).map(|l| (l.0, l.1));
                            self.sort_by_column(list.uri, liked, By::Year)
                        }
                    } else {
                        right(ui, year, tr("Year"), 11., Weight::Semibold, MUTED);
                    }
                }
                let Some(sort) = sort else {
                    text(ui, b, label, 11., Weight::Semibold, MUTED);
                    continue;
                };
                let on = sort.key == key || n == 0 && artists;
                if n == 2 && has_by {
                    text(ui, b, label, 11., Weight::Semibold, MUTED);
                    continue;
                }
                if self.column_name(ui, n, b, label, on.then_some(sort.desc)) {
                    // The line that was picked stays picked where it goes.
                    self.v.apple.mark = self.v.apple.line.take().filter(|l| l.0 == list.uri).map(|l| (l.0, l.1));
                    self.sort_by_column(list.uri, liked, key)
                }
            }
            for (n, x) in [by.0 - 8., third.0 - 8.].into_iter().enumerate().filter(|e| edges[e.0]) {
                ui.opacity = old * seen[n + 1];
                self.column_edge(ui, a, x, n, kind, (lead, free, words))
            }
            ui.opacity = old;
            right(ui, sub(a, time - 60., 0., 60., 24.), tr("Time"), 11., Weight::Semibold, MUTED);
            ui.painter().fill(sub(a, 0., 27., w, 1.), 0., Color::white(0.1))
        }
        // On a record only guests are worth a name, and what people play most gets a dot.
        let (mut usual, mut popular) = ("", None);
        if record {
            usual = ts.iter().map(|t| t.artist_names.as_str()).min_by_key(|s| s.len()).unwrap_or_default();
            let mut counts: Vec<u64> = ts.iter().filter_map(|t| t.playcount).collect();
            counts.sort_unstable();
            popular = counts.get(counts.len() * 3 / 4).copied().filter(|_| counts.len() > 4)
        }

        let n = list.limit.min(len);
        let place = |i: usize| list.order.map_or(i, |o| o.get(i).copied().unwrap_or(i));
        let disc = |i: usize| ts.get(place(i)).map_or(0, |t| t.disc_number);
        // In another order than its own a record is not told apart by discs.
        let own = self.playlist_sort_for(list.uri, false).key == PlaylistSort::Custom || list.order.is_none();
        let discs = if record && own { disc_starts((0..n).map(disc)) } else { Vec::new() };
        let area = row(ui, h * n as f32 + disc_room(discs.len()));
        for (k, at) in discs.iter().enumerate() {
            let tall = disc_room(k + 1) - disc_room(k);
            let b = sub(area, 0., h * *at as f32 + disc_room(k), w, tall);
            if b.intersects(&ui.clip) {
                // In the column of the numbers, and its name above those of the songs.
                ui.painter().icon(vec2(b.left() + 20., b.top() + tall - 15.), 17., Icon::Disc, css::active().muted.unwrap_or(MUTED));
                text(ui, sub(b, lead, tall - 26., w - lead, 20.), &tf("Disc {n}", &[("n", &disc(*at).to_string())]), 11.5, Weight::Semibold, MUTED)
            }
        }
        // Only rows in view are laid out, so three thousand cost the same as twenty. With discs they are
        // not at even distances, and an album is short.
        let even = discs.is_empty();
        let first = if even { ((ui.clip.top() - area.top()) / h).floor().max(0.) as usize } else { 0 };
        let last = if even { (((ui.clip.bottom() - area.top()) / h).ceil().max(0.) as usize).min(n) } else { n };
        for i in first..last {
            let src = place(i);
            let Some(t) = ts.get(src) else { continue };
            // Each disc counts its songs from one.
            let before = discs.partition_point(|at| *at <= i);
            let number = i + 1 - discs[..before].last().copied().unwrap_or(0);
            let b = sub(area, 0., h * i as f32 + disc_room(before), w, h);
            if !even && !b.intersects(&ui.clip) {
                continue;
            }
            let mid = b.center().y;
            let id = ui.make_id(("row", list.limit, i, &t.uri));
            let source = list.own.and_then(|l| l.uids.get(src).filter(|x| !x.is_empty()).map(|x| (list.uri.to_owned(), x.clone())));
            let short = matches!(list.uri, LIKED | LIKED_SONGS_URI);
            let pressed = if short { Menu::Short(Box::new(t.clone()), None) } else { Menu::track(t.clone(), source.clone()) };
            self.v.right_targets.push((b, pressed.clone()));
            let name = if t.title.is_empty() { tr("Untitled") } else { item_title(&t.uri, &t.title) };
            let (r, _) = hit(ui, id, b, name);
            let menu = matches!(&self.v.menu, Some(Menu::Song(song, _) | Menu::Short(song, _)) if song.uri == t.uri);
            let hover = ui.ctx.animate_bool(id.with("inside"), r.hovered || self.over(ui, b) || menu, Tuning::SNAP).clamp(0., 1.);
            let on = self.current(&t.uri);
            let pickable = offline::can_download(t);
            let picked = choosing && pickable && self.v.selected_tracks.contains(&t.uri);
            // One line at a time is picked with a click, and is as blue as in the sidebar.
            let blue = !choosing && self.v.apple.line.as_ref().is_some_and(|l| l.2 == i && l.1 == t.uri && l.0 == list.uri);
            let face = if blue { picked_color(self.v.apple.bright) } else { Color::white(0.07 * hover).lerp(accent_color().fade(0.3), picked as u8 as f32) };
            let negative = if blue { ui.ctx.set_negative(false) } else { ui.ctx.negative() };
            let muted = if blue { Color::white(0.8) } else { MUTED };
            ui.painter().fill(b.shrink2(vec2(0., 1.)), 6., face);
            if i + 1 < n {
                ui.painter().fill(sub(b, lead - 2., h - 0.5, w - lead - 10., 1.), 0., Color::white(0.1))
            }
            if t.playcount.zip(popular).is_some_and(|(n, least)| n >= least) {
                ui.painter().fill(Rect::from_center_size(vec2(b.left() - 7., mid), Vec2::splat(5.)), Corner::Capsule, Color::white(0.5))
            }
            let spot = Rect::from_center_size(vec2(b.left() + 20., mid), vec2(34., 30.));
            let art = sub(b, 40., (h - 40.) * 0.5, 40., 40.);
            if list.art {
                self.cover(ui, art, &t.art, false, Icon::Music);
                if hover > 0.01 && !choosing {
                    let i = if on && self.audio.is_on() { Icon::Pause } else { Icon::Play };
                    on_color(ui, |ui| {
                        ui.painter().fill(art, cover_radius(40.), Color::black(0.5 * hover));
                        ui.painter().icon(art.center(), 17., i, Color::white(hover))
                    })
                }
            }
            if choosing && pickable {
                if picked {
                    ui.painter().icon(spot.center(), 19., Icon::CheckCircle, accent_color())
                } else {
                    ui.painter().stroke(Rect::from_center_size(spot.center(), Vec2::splat(18.)), Corner::Capsule, 1.6, Color::white(0.4 + 0.35 * hover))
                }
            } else if hover > 0.5 && !list.art {
                // An album has no covers to press, so the number becomes the button.
                let i = if on && self.audio.is_on() { Icon::Pause } else { Icon::Play };
                ui.painter().icon(spot.center(), 14., i, Color::white(hover))
            } else if on {
                bars_in(ui, spot.center(), 13., self.audio.is_on(), if blue { Color::WHITE } else { accent_color() })
            } else {
                center(ui, spot, &number.to_string(), 13., Weight::Regular, muted)
            }
            // A second line where nothing else tells who sings.
            let below = !t.artist_names.is_empty() && (list.art || shown < 0.5 && (!record || t.artist_names != usual));
            // Where the artist has a column the sign of a download stands there alone.
            let kept = self.kept(&t.uri) != offline::Kept::No;
            let marks = if t.explicit { 18. } else { 0. };
            let wide = ui.ctx.measure(name, 13., Weight::Medium).x.min(title_w - marks);
            let count = t.playcount.map(format_count).filter(|_| plays && !named);
            let lines = if below || kept { 1. } else if count.is_some() { down } else { 0. };
            let top = rect(b.left() + lead, mid - lerp(10., 18., lines), wide + 1., 20.);
            text(ui, top, name, 13., Weight::Medium, if t.playable || !record { WHITE } else { FAINT });
            if t.explicit {
                explicit(ui, top.right(), top.center().y);
            }
            let kept = if kept { self.kept_mark(ui, &t.uri, b.left() + lead, mid + 9.5) } else { 0. };
            let (mut on_artist, mut on_name) = (false, false);
            if below {
                on_artist = self.artist_line_in(ui, id.with("by"), sub(b, lead + kept, h * 0.5 + 1., title_w - kept - if count.is_some() { (count_w + 12.) * left } else { 0. }, 17.), t, 11.5, Weight::Regular, muted)
            }
            let old = ui.opacity;
            if let Some(count) = &count {
                // Behind the names of guests, where there are some.
                let names = if below { ui.ctx.measure(&t.artist_names, 11.5, Weight::Regular).x.min(free - kept - count_w - 12.) } else { 0. };
                let dot = if below { ui.ctx.measure(" · ", 11.5, Weight::Regular).x } else { 0. };
                let to = lead + kept + names + dot;
                if down <= 0. {
                    right(ui, sub(b, time - 92. - count_w, 0., count_w, h), count, 13., Weight::Regular, muted)
                } else if left >= 1. {
                    text(ui, sub(b, to, h * 0.5 + 1., free - to + lead, 17.), count, 11.5, Weight::Regular, muted)
                } else {
                    // On its way it is not on whole points, which would shake.
                    let l = ui.layout_text(count, &TextStyle::new(13.));
                    let scale = lerp(1., 11.5 / 13., left);
                    let at = b.min + vec2(lerp(time - 92. - l.size.x, to, left), h * 0.5 + 9.5 * down - l.size.y * 0.5 * scale);
                    let color = if blue { muted } else { css::active().muted.unwrap_or(MUTED) };
                    ui.painter().text_scaled(at, &l, color, scale, at)
                }
                if below && left > 0.01 {
                    ui.opacity = old * left;
                    text(ui, sub(b, to - dot, h * 0.5 + 1., dot + 1., 17.), " · ", 11.5, Weight::Regular, muted);
                    ui.opacity = old
                }
            }
            ui.opacity *= shown;
            if shown > 0.001 {
                if record {
                    on_artist |= self.artist_line_in(ui, id.with("by"), sub(b, by.0, 0., by.1, h), t, 13., Weight::Regular, muted)
                }
                if let Some(al) = t.album.as_ref().filter(|_| !record) {
                    let at = sub(b, by.0, 0., by.1, h);
                    let reserve = library::year_space(at.width(), self.extra.show_release_year);
                    let name = sub(at, 0., 0., (at.width() - reserve).max(0.), at.height());
                    let (open, asked) = link_text_ex(ui, id.with("album"), name, &al.name, 13., Weight::Regular, muted);
                    if let Some(year) = (reserve > 0.).then(|| self.album_year(al)).flatten() {
                        right(ui, sub(at, at.width() - reserve, 0., reserve, at.height()), &year.to_string(), 13., Weight::Regular, muted);
                    }
                    if open && !al.uri.is_empty() {
                        self.open(ui.ctx, &al.uri)
                    }
                    if al.uri.starts_with("spotify:album:") {
                        let menu = || Menu::Record(Box::new(LibraryItem { uri: al.uri.clone(), name: al.name.clone(), subtitle: t.artist_names.clone(), kind: LibraryKind::Album, art: t.art.clone(), ..Default::default() }));
                        let wide = ui.ctx.measure(&al.name, 13., Weight::Regular).x.min(name.width());
                        self.v.right_targets.push((Rect { max: vec2(at.left() + wide, at.bottom()), ..at }, menu()));
                        if asked {
                            on_name = true;
                            self.popup(ui.ctx, menu())
                        }
                    }
                }
            }
            ui.opacity = old * behind;
            if dated && behind > 0.01 {
                let who = added_by.and_then(|b| b.get(src)).map(library::member_name).unwrap_or("");
                if has_by && !who.is_empty() {
                    text(ui, sub(b, third.0, 0., third.1, h), who, 13., Weight::Regular, muted)
                } else if !has_by {
                    text(ui, sub(b, third.0, 0., third.1, h), &format_added_at(&t.added_at), 13., Weight::Regular, muted)
                }
            }
            if let Some(count) = t.playcount.filter(|_| plays && behind > 0.01) {
                text(ui, sub(b, third.0, 0., third.1, h), &format_count(count), 13., Weight::Regular, muted)
            }
            ui.opacity = old;
            self.heart_apple(ui, id.with("like"), Rect::from_center_size(vec2(b.left() + time - 66., mid), vec2(26., 30.)), t, hover, 14., blue.then_some(Color::WHITE), true);
            right(ui, sub(b, time - 50., 0., 50., h), &if t.duration_ms == 0 { "–".into() } else { format_ms(t.duration_ms) }, 13., Weight::Regular, muted);
            let dots = glyph(ui, id.with("dots"), vec2(b.left() + w - 31., mid), 19., Icon::Ellipsis, tr("Song options"), 0.7, false).clicked();
            ui.ctx.set_negative(negative);
            // A click picks the line and a second one plays it. On the button the first one does, and so do
            // the keyboard and screen readers. That is the cover, and where there is none the number.
            let button = if list.art { art } else { spot };
            let on_button = ui.ctx.input.pointer.is_some_and(|p| button.contains(p));
            let twice = r.double_clicked && !on_button && !choosing;
            if twice && on && self.audio.context_uri == list.uri {
                if !self.audio.is_on() {
                    self.toggle()
                }
                continue;
            }
            if dots || r.secondary_clicked && !on_artist && !on_name {
                // The button of the line has all there is.
                self.popup(ui.ctx, if dots { Menu::track(t.clone(), source) } else { pressed })
            } else if twice || r.clicked() {
                let keys = ui.ctx.input.modifiers;
                let marks = choosing || (keys.command || keys.ctrl || keys.shift) && pickable;
                if !marks && !twice && r.released && !on_button {
                    self.v.apple.line = Some((list.uri.to_owned(), t.uri.clone(), i))
                } else if choosing || (keys.command || keys.ctrl || keys.shift) && pickable {
                    if pickable {
                        self.click_track_row_selection(ui, &list, i, keys.shift)
                    }
                } else if self.track_blocked(t) {
                    ui.ctx.toast(Some(Icon::Warning), tr("This artist is blocked."))
                } else {
                    if let Route::Search(q) = &self.route {
                        let q = q.clone();
                        self.extra.remember(&q);
                        self.remember_history(recent_item_from_track(t))
                    }
                    let ordered: Vec<Track>;
                    let play: &[Track] = match list.order {
                        Some(o) => {
                            ordered = o.iter().filter_map(|&j| ts.get(j).cloned()).collect();
                            &ordered
                        }
                        None => ts,
                    };
                    self.play_index(list.name, list.uri, play, i, ui.ctx.time)
                }
            }
        }
    }

    // ----- home, radio and the library -----

    pub fn home_apple(&mut self, ui: &mut Ui, route: &Route, p: Option<&Page>) {
        ui.spacing = 0.;
        let title = match self.v.chips.iter().find(|c| matches!(route, Route::Home(id) if !id.is_empty() && *id == c.id)) {
            Some(c) => tr(&c.label),
            None => tr("Home"),
        };
        page_title(ui, title);
        let Some(Page::Home(h)) = p else { return self.pending(ui, route) };
        if !h.chips.is_empty() {
            self.v.chips = h.chips.clone()
        }
        let Some((first, rest)) = h.sections.split_first() else {
            state(ui, Icon::Music, tr("Nothing in this category yet"), tr("Check back later"), None);
            return;
        };
        self.picks(ui, if first.title.is_empty() { tr("Top picks for you") } else { i18n::label(&first.title) }, &first.cards);
        if matches!(route, Route::Home(id) if id.is_empty()) && !h.sections.iter().any(|s| s.recent) {
            // Spotify has a fuller shelf of what was played last. Without it that comes from the history.
            let key = Route::Recents(0);
            self.ensure(&key);
            let page = self.pages.get(&key).cloned();
            if let Some(Page::Recent(r)) = page.as_deref() {
                let mut seen = HashSet::new();
                let last: Vec<Card> = r
                    .items
                    .iter()
                    .filter(|i| i.kind != EntityKind::Track && seen.insert(i.uri.clone()))
                    .take(20)
                    .map(|i| Card { uri: i.uri.clone(), kind: i.kind, title: i.title.clone(), subtitle: i.subtitle.clone(), art: i.art.clone(), color: i.color, round: i.kind == EntityKind::Artist, track: None })
                    .collect();
                self.home_strip(ui, "Recently played", &last, Some((Route::Recents(0), 0)));
            }
        }
        for row in home_rows(rest, tr("Made for you")) {
            self.home_strip(ui, row.title, &row.cards, row.all);
        }
    }
    /// What a tall card goes on with below its cover.
    fn pick_color(&self, c: &Card) -> Color {
        let hex = c.color.or_else(|| self.art.color(&c.art)).unwrap_or(0x4a4a4e);
        let (hue, sat, value) = Color::hex(hex).to_hsv();
        Color::from_hsv(hue, sat.min(0.75), value.clamp(0.24, 0.5))
    }
    /// How much of a shelf that ends at `right` lies below the sheet, on the pages that do not get narrower
    /// next to it.
    pub fn below_sheet(&self, right: f32) -> f32 {
        if css::apple() { (right + PAD - self.v.apple.sheet).max(0.) } else { 0. }
    }
    /// The first shelf: tall cards that go on in the color of their cover, all in one line that scrolls.
    fn picks(&mut self, ui: &mut Ui, title: &str, cards: &[Card]) {
        let gap = self.look.space;
        let w = ui.available_width();
        let cols = ((w + gap) / (230. + gap)).round().max(2.) as usize;
        let z = ((w + gap) / cols as f32 - gap).floor();
        let head = row(ui, 34.);
        text(ui, sub(head, 0., 0., w, 28.), title, section_size(), Weight::Bold, WHITE);
        let a = row(ui, z + 78.);
        // Below the sidebar a card is seen a bit longer than on the page.
        if cards.is_empty() || !a.expand(COVERS_BLUR * 0.5).intersects(&ui.clip) {
            return;
        }
        // Up to the edges of the page on both sides, and with room for the shadows.
        const SHADOW: f32 = 16.;
        let view = Rect { min: vec2(ui.clip.left(), a.top() - SHADOW), max: vec2(ui.clip.right(), a.bottom() + SHADOW) };
        let content = cards.len() as f32 * (z + gap) - gap;
        // The last card can be pulled out from below the sheet.
        let under = self.below_sheet(a.right());
        let max = (content - w + under).max(0.);
        ui.in_rect("picks", view, |ui| {
            const KEY: &str = "picks";
            ScrollArea::horizontal().id("strip").speed(motion::speed(Move::Shelves)).height(view.height()).show(ui, |ui| {
                ui.spacing = 0.;
                let area = ui.allocate(vec2(max + view.width(), view.height()));
                for (n, c) in cards.iter().enumerate() {
                    let b = sub(area, a.left() - view.left() + n as f32 * (z + gap), SHADOW, z, z + 78.);
                    if view.left() < SIDE + 1. && b.left() < SIDE {
                        let foot = (b.height() - z, self.pick_color(c));
                        self.below_side(ui, sub(b, 0., 0., z, z), c, Some(foot))
                    }
                    if b.intersects(&ui.clip) {
                        self.pick(ui, n, b, c)
                    }
                }
            });
            let ends = (view.left() + pages::PADDLE_EDGE, view.right().min(self.v.apple.free) - pages::PADDLE_EDGE - pages::PADDLE.x);
            self.strip_arrows(ui, KEY, view, ends, a.center().y, ((w - under + gap) / (z + gap)).floor().max(1.) * (z + gap), max)
        });
    }
    fn pick(&mut self, ui: &mut Ui, n: usize, b: Rect, c: &Card) {
        let z = b.width();
        let art = sub(b, 0., 0., z, z);
        let color = self.pick_color(c);
        let was = ui.ctx.set_negative(false);
        self.card(ui, ("pick", n, &c.uri), b, c, self.card_target(c), (art, false), |d, ui, r, h| {
            ui.painter().shadow(b, 12., 16., Color::black(0.16));
            ui.painter().fill(b, 12., color);
            let old = (ui.mask, ui.clip);
            ui.mask = ui.painter().add_mask(b, 12., false, Default::default());
            let fallback = if is_liked(&c.uri) { Icon::Heart } else { Icon::Music };
            let loaded = d.art.picture(ui.ctx, &d.jobs, &c.art, z, d.extra.artwork);
            let instant = loaded.is_some_and(|(_, born, ..)| born == f64::NEG_INFINITY);
            let alpha = if ui.ctx.theme.reduce_motion || instant {
                1.
            } else {
                loaded.map_or(0., |(_, born, ..)| ((ui.ctx.time - born) * 5.5 * motion::rate(Move::Covers)).clamp(0., 1.) as f32)
            };
            if loaded.is_some() && alpha < 1. && !instant {
                ui.ctx.request_repaint();
            }
            if loaded.is_none() || (!instant && alpha < 1.) {
                let (hi, lo) = if fallback == Icon::Heart { (0x6439ed, 0xe7beff) } else { (0x3a3a3c, 0x2c2c2e) };
                ui.painter().gradient(art, 0., Color::hex(hi), Color::hex(lo), vec2(0.65, 1.));
                ui.painter().icon(art.center(), (z * 0.44).max(4.), fallback, Color::WHITE.fade(if loaded.is_none() { 1. } else { (1. - alpha).max(0.0_f32) }));
            }
            if let Some((id, _, aspect, _)) = loaded {
                let aspect = aspect.max(0.01);
                let (ux, uy, uw, uh) = if aspect > 1. {
                    let w = 1. / aspect;
                    ((1. - w) * 0.5, 0., w, 1.)
                } else {
                    (0., (1. - aspect) * 0.5, 1., aspect)
                };
                ui.painter().image(art, 0., id, rect(ux, uy, uw, uh), Color::WHITE.fade(alpha));
            }
            (ui.mask, ui.clip) = old;
            ui.painter().stroke(b, 12., 1., Color::white(0.12));
            // All of the card under the pointer, and what is written on it stays bright.
            ui.painter().fill(b, 12., Color::black(0.16 * h));
            let title = clamp(ui, item_title(&c.uri, &c.title), 14., Weight::Semibold, z - 28., 2);
            let small = i18n::subtitle(&strip_html(&c.subtitle)).to_string();
            let tall = title.size.y + 18.;
            let y = z + (72. - tall) * 0.5;
            let mut x = b.center().x - title.size.x * 0.5;
            x = x.round();
            ui.painter().text(vec2(x, (b.top() + y).round()), &title, text_color());
            center(ui, sub(b, 14., y + title.size.y, z - 28., 18.), &small, 12., Weight::Regular, Color::white(0.7));
            d.card_play(ui, r.id, sub(b, 12., z - 46., 34., 34.), c, h.max(d.plays(c)))
        });
        ui.ctx.set_negative(was);
    }
    /// How wide a grid on a page is without the sheet.
    pub fn grid_width(&self, ui: &Ui) -> f32 {
        let room = self.v.apple.room;
        if css::apple() && room.gives > 0. { room.whole } else { ui.available_width() }
    }
    /// Rectangles of a grid with `cols` columns on a width of `whole`, those in view. `tall` is the height
    /// of a cell of that width. Those without room next to the sheet move to the lines below while it comes,
    /// and the others fill the page up to it.
    pub fn grid_cells(&mut self, ui: &mut Ui, n: usize, whole: f32, cols: usize, gap: Vec2, tall: impl Fn(f32) -> f32) -> Vec<(usize, Rect)> {
        let z = (whole + gap.x) / cols as f32 - gap.x;
        if !css::apple() {
            return cells(ui, n, cols, gap, tall(z));
        }
        let (open, narrow) = columns_beside(whole, self.v.apple.wide, cols, z, gap.x);
        self.grid_between(ui, n, [cols, open], [z, narrow].map(|z| vec2(z, tall(z))), gap)
    }
    /// The tiles of `n` genres in view, and how large they are when the sheet has arrived. They get narrower
    /// first, then there are fewer in a row, and only where three have no room they get smaller as a whole.
    pub fn genre_cells(&mut self, ui: &mut Ui, n: usize) -> (Vec<(usize, Rect)>, Vec2) {
        let room = self.v.apple.room;
        let ends = room.ends(ui.available_width()).map(|w| genre_columns(w, GENRE_GAP));
        let size = ends.map(|(_, z)| vec2(z, GENRE_TILE.y * (z / GENRE_TILE.x).min(1.)));
        (self.grid_between(ui, n, ends.map(|e| e.0), size, Vec2::splat(GENRE_GAP)), room.target(size))
    }
    /// Rectangles of a grid that has these columns and sizes of a cell without the sheet, and next to it.
    fn grid_between(&mut self, ui: &mut Ui, n: usize, ends: [usize; 2], size: [Vec2; 2], gap: Vec2) -> Vec<(usize, Rect)> {
        let out = self.v.apple.room.out;
        let step = size.map(|s| s + gap);
        let high = [0, 1].map(|e| n.div_ceil(ends[e]) as f32 * step[e].y - gap.y);
        let a = row(ui, lerp(high[0], high[1], out).max(0.));
        if !self.v.rendering_old {
            // The uppermost line whose middle is in view, below the buttons of the page.
            let end = (out == 1.) as usize;
            let top = ((ui.clip.top() + TOP - a.top() - size[end].y * 0.5) / step[end].y).ceil().max(0.) as usize;
            let grids = &mut self.v.apple.grids;
            let at = grids.drawn;
            grids.drawn += 1;
            if out == 0. || out == 1. {
                let now = ends[end];
                // The same cell comes back to its place if nobody scrolled in between.
                let same = grids.all.get(at).filter(|k| k.n == n && k.cols == ends && k.first < n && k.first / now == top);
                let first = same.map_or(top.saturating_mul(now).min(n), |k| k.first);
                let kept = Kept { first, n, cols: ends, step: step.map(|s| s.y) };
                match grids.all.get_mut(at) {
                    Some(k) => *k = kept,
                    None => grids.all.push(kept),
                }
            }
        }
        (0..n)
            .map(|i| {
                let [shut, open] = [0, 1].map(|e| {
                    let at = cell(i, ends[e]);
                    vec2(at.x * step[e].x, at.y * step[e].y)
                });
                (i, sub(a, lerp(shut.x, open.x, out), lerp(shut.y, open.y, out), lerp(size[0].x, size[1].x, out), lerp(size[0].y, size[1].y, out)))
            })
            .filter(|(_, b)| b.intersects(&ui.clip))
            .collect()
    }
    /// Scrolls the area `id` along while the grids in it get longer or shorter with the sheet, so that the
    /// listener keeps looking at the same covers. Call it before the area is shown.
    pub fn keep_grids(&mut self, ui: &mut Ui, id: &'static str, route: &Route) {
        if !css::apple() || self.v.rendering_old {
            return;
        }
        let out = self.v.apple.room.out;
        let grids = &mut self.v.apple.grids;
        if grids.route.as_ref() != Some(route) {
            *grids = Grids { route: Some(route.clone()), out, ..Default::default() }
        }
        let was = std::mem::replace(&mut grids.out, out);
        // Those that are not on the page any more.
        if was == out {
            grids.all.truncate(grids.drawn)
        }
        grids.drawn = 0;
        let by: f32 = grids.all.iter().map(|k| k.y(out) - k.y(was)).sum();
        if by.abs() > 0.001 {
            let y = scroll_offset(ui, id).y + by;
            restore_scroll_offset(ui, id, vec2(0., y))
        }
    }
    /// Pages that are made here.
    pub fn place_apple(&mut self, ui: &mut Ui, place: Place) {
        ui.spacing = 0.;
        let find = self.v.apple.find.trim().to_owned();
        let order = self.card_order(place);
        let mut all = |place: &'static str, kinds: &[LibraryKind], order: Option<CardOrder>| self.shelf_for(ui.ctx, place, kinds, &find, LibrarySort::Added, order);
        let (title, items) = match place {
            Place::New => return self.new_apple(ui),
            Place::Radio => return self.radio_apple(ui),
            // That one needs the whole page, see `page_view`.
            Place::Artists => return,
            Place::Songs => return self.songs_apple(ui),
            Place::Added => (tr("Recently added"), all("added", &[LibraryKind::Album, LibraryKind::Playlist, LibraryKind::Show, LibraryKind::Audiobook], None)),
            Place::Albums => (tr("Albums"), all("albums", &[LibraryKind::Album], Some(order))),
            Place::Playlists => (tr("Playlists"), all("playlists", &[LibraryKind::Playlist, LibraryKind::Folder, LibraryKind::LikedSongs], Some(order))),
        };
        page_title(ui, title);
        if !self.pages.contains_key(&Route::library()) {
            return self.pending(ui, &Route::library());
        }
        if items.is_empty() && !find.is_empty() {
            state(ui, Icon::Search, tr("No results"), "", None);
            return;
        }
        if items.is_empty() {
            state(ui, Icon::Library, tr("Nothing here"), tr("What you save shows up on this page"), None);
            return;
        }
        self.covers(ui, &items, self.look.card)
    }
    /// The new releases of the artists one follows, and below them the shelves with new music that Spotify
    /// has on Home and in its music category.
    fn new_apple(&mut self, ui: &mut Ui) {
        const STALE: f64 = 1800.;
        let mine = Route::Home(WHATS_NEW.into());
        page_title(ui, tr("New"));
        if ui.ctx.time - self.v.apple.new_at > STALE {
            // What is there already stays until the answer comes.
            self.v.apple.new_at = ui.ctx.time;
            for r in [mine.clone(), Route::home()] {
                if !self.loading.contains_key(&r) {
                    self.reload(r)
                }
            }
        }
        let mut waits = None;
        let mut pages: Vec<(Route, Arc<Page>)> = Vec::new();
        for route in [Some(mine.clone()), Some(Route::home()), self.facet(MUSIC)].into_iter().flatten() {
            self.ensure(&route);
            match self.pages.get(&route).filter(|p| matches!(&***p, Page::Home(_))).cloned() {
                Some(page) => pages.push((route, page)),
                None => waits = waits.or(Some(route)),
            }
        }
        let shelves = shelves_at(pages.iter().map(|p| &*p.1), &NEW_MUSIC);
        let mut own: Rc<Vec<Card>> = Rc::default();
        if let Some((_, page)) = pages.iter().find(|p| p.0 == mine) {
            if let Page::Home(h) = &**page {
                own = remember(ui.ctx, Id::new("new-own"), Same(page.clone()), || h.sections.iter().flat_map(|s| s.cards.clone()).collect())
            }
        }
        if own.is_empty() && shelves.is_empty() {
            return match waits {
                Some(route) => self.pending(ui, &route),
                None => {
                    state(ui, Icon::Music, tr("Nothing in this category yet"), tr("Check back later"), None);
                }
            };
        }
        if !own.is_empty() {
            section_title(ui, tr("From artists you follow"));
            ui.space(6.);
            self.card_grid(ui, &own)
        }
        for s in &shelves {
            self.home_strip(ui, &s.title, &s.cards, Route::whole(s).map(|r| (r, s.total)));
        }
    }
    /// Below the songs of an album: more by its artist, and who their listeners play as well. The page is
    /// a little lighter there, down to its end.
    pub fn album_shelves(&mut self, ui: &mut Ui, a: &AlbumPage) {
        let Some(by) = a.artists.iter().find(|x| x.uri.starts_with("spotify:artist:")) else { return };
        let route = Route::item(&by.uri);
        // Asked for a little before it is in view.
        if ui.next_pos().y < ui.clip.bottom() + 600. {
            self.want(&route)
        }
        let Some(page) = self.pages.get(&route).cloned() else { return };
        let Page::Artist(p) = &*page else { return };
        let mut seen = HashSet::from([a.uri.as_str()]);
        let mut more = record_cards(p, p.albums.iter().chain(&p.singles).chain(&p.compilations).filter(|c| seen.insert(c.uri.as_str())));
        more.sort_by_key(|c| std::cmp::Reverse(year(&c.subtitle)));
        if more.is_empty() && p.related.is_empty() {
            return;
        }
        ui.space(24.);
        let ground = Rect { min: vec2(ui.clip.left(), ui.next_pos().y), max: ui.clip.max };
        if ground.height() > 0. {
            ui.painter().fill(ground, 0., Color::white(0.043))
        }
        self.home_strip(ui, &tf("More by {artist}", &[("artist", &by.name)]), &more, Some((Route::Records(by.uri.clone()), 0)));
        self.shelf_strip_to(ui, "Fans also like", None, &p.related, FACE, Some((Route::Shelf(by.uri.clone(), ArtistShelf::Related), 0)));
    }
    fn songs_apple(&mut self, ui: &mut Ui) {
        page_title(ui, tr("Liked Songs"));
        let key = Route::item(LIKED);
        self.ensure(&key);
        let Some(page) = self.pages.get(&key).cloned() else { return self.pending(ui, &key) };
        let Page::List(l) = &*page else { return };
        if l.tracks.is_empty() {
            state(ui, Icon::Note, tr("No songs here yet"), tr("Check back later"), None);
            return;
        }
        self.want_moods(&l.tracks);
        self.mood_chips(ui);
        let sort = self.playlist_sort_for(&l.uri, true);
        self.want_playlist_years(&l.tracks, sort);
        if self.playlist_years_loading(&l.tracks, sort) {
            ui.styled_text(tr("Loading…"), TextStyle::new(12.), muted_color());
        }
        let sorted = if sort.key == PlaylistSort::Year {
            self.ordered_songs(&l.tracks, sort)
        } else {
            remember(ui.ctx, Id::new("songs-sorted"), (Same(page.clone()), sort), || playlist_sort_order(&l.tracks, sort)).to_vec()
        };
        let order = self.in_mood(&l.tracks, sorted);
        let order = self.found_in_page(ui.ctx, &l.tracks, Some(&order)).unwrap_or(order);
        self.rows_apple(ui, Rows { name: item_title(&l.uri, &l.title), uri: &l.uri, tracks: &l.tracks, order: Some(&order), own: None, added_by: Some(&l.added_by), limit: usize::MAX, art: true })
    }
    /// The artists in a column of their own, and next to it all of them as a grid, or the records of
    /// the one that is picked with their songs. Both scroll by themselves. `a` is the page without the
    /// sidebar.
    pub fn artists_apple(&mut self, ui: &mut Ui, a: Rect) {
        ui.spacing = 0.;
        let left = artists_width(self.extra.artists_width, a.width());
        let list = rect(a.left(), a.top(), left, a.height());
        // It gets narrower with the sheet, as the page of an album does.
        let side = Rect { min: vec2(list.right() + 1., a.top()), max: vec2(a.right().min(self.v.apple.free), a.bottom()) };
        text(ui, sub(list, 16., TOOLS - 14., left - 32., 28.), tr("Artists"), 13.5, Weight::Semibold, Color::white(0.75));
        ui.painter().fill(rect(list.right(), a.top(), 1., a.height()), 0., Color::white(0.13));
        if !self.pages.contains_key(&Route::library()) {
            ui.in_rect("none", side.shrink2(vec2(PAD, 0.)), |ui| self.pending(ui, &Route::library()));
            return;
        }
        let who = self.shelf_for(ui.ctx, "artists", &[LibraryKind::Artist], &self.v.apple.find, LibrarySort::Name, None);
        if who.is_empty() {
            ui.in_rect("none", side.shrink2(vec2(PAD, 0.)), |ui| state(ui, Icon::User, tr("Nothing here"), tr("Follow an artist to see them here"), None));
            return;
        }
        if self.v.apple.artist != ALL && !who.iter().any(|i| i.uri == self.v.apple.artist) {
            self.v.apple.artist = ALL.into()
        }
        const LINE: f32 = 54.;
        ui.in_rect("who", Rect { min: vec2(list.left(), TOP - 7.), max: list.max }, |ui| {
            ScrollArea::new().id("who").fade(7., 0.).insets(6., BAR.1 + BAR_LIFT + 12.).show_rows(ui, LINE, who.len() + 1, |ui, range| {
                for n in range {
                    let b = row(ui, LINE).shrink2(vec2(10., 0.));
                    let i = n.checked_sub(1).map(|n| &who[n]);
                    let (uri, name) = i.map_or((ALL, tr("All artists")), |i| (&i.uri, &i.name));
                    if let Some(i) = i {
                        self.v.right_targets.push((b, Menu::library_item(i)))
                    }
                    let (r, h) = hit(ui, ("who", uri), b, name);
                    let on = uri == self.v.apple.artist;
                    let line = |d: &mut Self, ui: &mut Ui| {
                        ui.painter().fill(b, 9., if on { PICKED[d.v.apple.bright as usize] } else { Color::white(0.05 * h) });
                        match i {
                            Some(i) => d.cover(ui, sub(b, 7., 7., 40., 40.), &i.art, true, Icon::User),
                            None => ui.painter().icon(vec2(b.left() + 27., b.center().y), 25., Icon::Lyrics, if on { WHITE } else { accent_color() }),
                        }
                        text(ui, sub(b, 54., 0., b.width() - 62., LINE), name, 13., Weight::Medium, WHITE)
                    };
                    if on { on_color(ui, |ui| line(self, ui)) } else { line(self, ui) }
                    if r.clicked() && !on {
                        self.pick_artist(uri.into())
                    } else if let (true, Some(i)) = (r.secondary_clicked, i) {
                        self.popup(ui.ctx, Menu::library_item(i))
                    }
                }
            })
        });
        let one = self.v.apple.artist.clone();
        if one == ALL {
            let view = Rect { min: side.min + vec2(PAD, 0.), max: side.max - vec2(30., 0.) };
            ui.in_rect("faces", view, |ui| {
                self.keep_grids(ui, "faces", &Place::Artists.route());
                ScrollArea::new().id("faces").bar_inset(3. - 30.).insets(TOP, BAR.1 + BAR_LIFT + 24.).show(ui, |ui| {
                    ui.spacing = 0.;
                    self.faces_apple(ui, &who, a.right() - 30. - view.left())
                })
            });
            return;
        }
        // The records keep some room for themselves on the left.
        let side = Rect { min: side.min + vec2(PAD - 30., 0.), ..side };
        ui.in_rect(("records", &one), side, |ui| {
            ScrollArea::new().id("records").bar_inset(3.).insets(TOP, BAR.1 + BAR_LIFT + 24.).show(ui, |ui| {
                ui.spacing = 0.;
                if let Some(i) = who.iter().find(|i| i.uri == one) {
                    self.records_apple(ui, i, None)
                }
            })
        })
    }
    /// Shows another artist on the page of artists, from where "Back" leads to the one before.
    fn pick_artist(&mut self, uri: String) {
        self.v.past.push(self.route.clone());
        self.v.forward.clear();
        let before = std::mem::replace(&mut self.v.apple.artist, uri);
        self.v.apple.artists[0].push(before);
        self.v.apple.artists[1].clear()
    }
    /// Goes back to the artist that was picked before, or `forward` again, where the next page of the
    /// history, `to`, is the same page of artists. Returns whether it is.
    pub fn step_artist(&mut self, to: &Route, forward: bool) -> bool {
        if *to != self.route || Place::of(to) != Some(Place::Artists) {
            return false;
        }
        let state = &mut self.v.apple;
        if let Some(uri) = state.artists[forward as usize].pop() {
            let now = std::mem::replace(&mut state.artist, uri);
            state.artists[!forward as usize].push(now)
        }
        self.v.menu = None;
        true
    }
    /// The line next to the column of the artists. It is dragged, and a double click puts it back.
    pub fn artists_edge(&mut self, ui: &mut Ui, a: Rect) {
        let at = a.left() + artists_width(self.extra.artists_width, a.width());
        let r = ui.interact(ui.make_id("artists-edge"), rect(at - 5., a.top(), 11., a.height()), Sense::Drag);
        let h = ui.ctx.animate_bool(r.id.with("hover"), r.hovered || r.held, Tuning::SNAP).clamp(0., 1.);
        ui.painter().fill(rect(at, a.top(), 1., a.height()), 0., Color::white(0.4 * h));
        if r.hovered || r.held {
            ui.ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal
        }
        if r.double_clicked {
            self.extra.artists_width = 0.;
            ui.ctx.request_repaint()
        } else if let Some(p) = r.pointer.filter(|_| r.held && r.delta.x != 0.) {
            // Never 0, which is the usual width.
            self.extra.artists_width = artists_width((p.x - a.left()).max(1.), a.width());
            ui.ctx.request_repaint()
        }
        if r.released {
            self.save()
        }
    }
    /// How wide a part of the page of artists that is `w` wide now is without the sheet, and next to it.
    fn beside_artists(&self, ctx: &Context, w: f32) -> [f32; 2] {
        let given = (ctx.screen.right() - self.v.apple.free).max(0.);
        // In a narrow window the sheet lies on the page.
        let gives = if ctx.screen.width() - SIDE - self.v.apple.wide < PLAYER_MIN { 0. } else { self.v.apple.wide };
        [w + given, w + given - gives]
    }
    /// All artists as a grid, `whole` wide without the sheet. One that is clicked is picked in the column
    /// next to it.
    fn faces_apple(&mut self, ui: &mut Ui, who: &[LibraryItem], whole: f32) {
        page_title(ui, tr("All artists"));
        ui.space(14.);
        let gap = self.look.space;
        let cols = ((whole + gap) / (150. + gap)).round().max(2.) as usize;
        for (n, b) in self.grid_cells(ui, who.len(), whole, cols, vec2(gap, gap), |z| z + 32.) {
            let z = b.width();
            let i = &who[n];
            self.v.right_targets.push((b, Menu::library_item(i)));
            let (r, h) = hit(ui, ("face", &i.uri), b, &i.name);
            let down = press(ui, &r);
            let art = sub(b, 0., 0., z, z);
            self.cover(ui, art, &i.art, true, Icon::User);
            on_color(ui, |ui| ui.painter().fill(art, Corner::Capsule, Color::black(0.22 * h + 0.16 * down)));
            center(ui, sub(b, 0., z + 8., z, 20.), &i.name, 13., Weight::Medium, WHITE);
            if r.clicked() {
                self.pick_artist(i.uri.clone())
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::library_item(i))
            }
        }
    }
    /// All records of an artist, one below the other. What is out of view only takes its place, and is
    /// asked for when it comes near. With `whole` they are a page of their own with buttons for the kinds,
    /// and go as far as other pages do.
    fn records_apple(&mut self, ui: &mut Ui, i: &LibraryItem, whole: Option<&ArtistPage>) {
        let route = Route::item(&i.uri);
        let (edge, from) = (if whole.is_some() { 30. } else { 0. }, 30.);
        let w = ui.available_width() + 2. * edge;
        let wider = |a: Rect| Rect { min: a.min - vec2(edge, 0.), max: a.max + vec2(edge, 0.) };
        // The name stands where the title of Home does, see `page_title`.
        let head = wider(row(ui, if whole.is_some() { 71. } else { 79. }));
        let near = |ui: &Ui, a: Rect| a.expand(120.).intersects(&ui.clip);
        // The height of what is not there yet, as far as it was seen before.
        let known = |d: &Self, uri: &str, usual: f32| d.v.apple.tall.get(uri).copied().unwrap_or(usual);
        // All of it needs the artist, not only the head, or the records would go in the middle of them.
        let part = Rect { max: head.max + vec2(0., known(self, &i.uri, ARTIST_USUAL)), ..head };
        if whole.is_none() && near(ui, part) {
            self.want(&route)
        }
        let page = self.pages.get(&route).cloned();
        let artist = whole.or(match page.as_deref() {
            Some(Page::Artist(a)) => Some(a),
            _ => None,
        });
        if head.intersects(&ui.clip) {
            let end = head.right() - 45.;
            let line = sub(head, from, 15., w - from - 170., 40.);
            if link_text_ex(ui, ("name", &i.uri), line, &i.name, 32., Weight::Bold, WHITE).0 {
                self.go(route.clone())
            }
            let mid = line.center().y;
            if round(ui, ("more", &i.uri), vec2(end, mid), 25., Icon::Ellipsis, tr("More options"), false) {
                self.popup(ui.ctx, Menu::library_item(i))
            }
            if whole.is_some() && round(ui, ("order", &i.uri), vec2(end - 36., mid), 25., Icon::Decrease, tr("Sort"), false) {
                self.popup(ui.ctx, Menu::Sorting(Sorted::Records))
            }
            if let Some(a) = artist.filter(|a| whole.is_none() && !a.top_tracks.is_empty()) {
                let on = self.audio.is_context_active(&a.uri);
                let (icon, label) = self.shuffle_look(on);
                if round(ui, ("random", &i.uri), vec2(end - 36., mid), 25., icon, label, on && self.audio.shuffle) {
                    if on {
                        self.toggle_shuffle_active()
                    } else {
                        self.player.set_shuffle(true);
                        self.start(&a.name, &a.uri, &a.top_tracks, ui.ctx.frame as usize % a.top_tracks.len())
                    }
                }
                let playing = on && self.audio.is_on();
                if round(ui, ("play", &i.uri), vec2(end - 72., mid), 25., if playing { Icon::Pause } else { Icon::Play }, if playing { tr("Pause") } else { tr("Play") }, false) {
                    if on { self.toggle() } else { self.start(&a.name, &a.uri, &a.top_tracks, 0) }
                }
            }
        }
        let Some(a) = artist else {
            if self.errors.contains_key(&route) {
                return self.pending(ui, &route);
            }
            let rest = row(ui, known(self, &i.uri, ARTIST_USUAL));
            if rest.intersects(&ui.clip) && self.loading.contains_key(&route) {
                sized_spinner(ui, vec2(rest.center().x, rest.top() + 120.), 0.8, 13.)
            }
            return;
        };
        let records = if whole.is_some() {
            let mut kinds = kinds(a, ("All", a.albums.iter().chain(&a.singles).chain(&a.compilations).collect()));
            let order = self.record_order();
            let page = self.page_of(&Route::Records(i.uri.clone()), a);
            // Where each one goes, by kind.
            let sort = || -> Vec<Vec<usize>> { kinds.iter().map(|(_, cards)| records_in_order(a, cards, order)).collect() };
            let places = match page.clone() {
                Some(page) => remember(ui.ctx, Id::new(("records-sorted", &i.uri)), (page, order), sort),
                None => Rc::new(sort()),
            };
            for ((_, cards), places) in kinds.iter_mut().zip(&*places) {
                *cards = places.iter().map(|n| cards[*n]).collect()
            }
            if kinds.is_empty() {
                state(ui, Icon::Music, tr("Nothing in this category yet"), tr("Check back later"), None);
                return;
            }
            let (label, cards) = self.pick_kind(ui, Route::Records(i.uri.clone()), kinds);
            ui.space(28.);
            if self.extra.record_grid {
                let make = || cards.iter().map(|c| dated_record(a, c, None)).collect::<Vec<Card>>();
                let cards = match page {
                    Some(page) => remember(ui.ctx, Id::new(("records-grid", &i.uri)), (page, order, label), make),
                    None => Rc::new(make()),
                };
                return self.card_grid(ui, &cards);
            }
            cards
        } else {
            a.albums.iter().chain(&a.singles).chain(&a.compilations).collect()
        };
        let start = ui.next_pos().y;
        // In a narrow window the songs go below the cover, where their names have room. They go there as far
        // as the sheet is out, or little by little when the window gets narrower.
        let (ends, room) = (self.beside_artists(ui.ctx, w), self.v.apple.room);
        let below = [0, 1].map(|e| {
            let id = Id::new(("records-below", whole.is_some(), &i.uri, e));
            ui.ctx.animate_bool(id, ends[e] < RECORD_WIDE, SHEET).clamp(0., 1.)
        });
        let covers = {
            // A larger part of the page from about 700 on, and no step on the way there.
            let cover = |w: f32| (w * lerp(0.28, 0.362, ((w - 670.) / 60.).clamp(0., 1.))).clamp(150., 360.);
            // Next to the sheet the songs give way first, down to this width, and then the cover.
            const SONGS: f32 = 300.;
            let shut = cover(ends[0]);
            let open = shut.min(ends[1] - 120. - SONGS).max(cover(ends[1]));
            [lerp(shut, 104., below[0]).round(), lerp(open, 104., below[1]).round()]
        };
        let z = room.between(covers);
        // First down and then to the left, so that they are never on the cover. The way down is the longer
        // one, and the sheet already starts and stops softly.
        const DOWN: f32 = 0.6;
        let below = room.between(below);
        let slide = [(below - DOWN) / (1. - DOWN), below / DOWN].map(|t| t.clamp(0., 1.));
        let first = lerp(RECORD_HEAD, z + 12., slide[1]);
        // How much of a record is left for its songs at both ends.
        let taken = [0, 1].map(|e| if ends[e] < RECORD_WIDE { 44. } else { covers[e] + 100. });
        for c in records {
            let place = ui.next_pos();
            let b = rect(place.x - edge, place.y, w, known(self, &c.uri, z) + 44.);
            let route = Route::item(&c.uri);
            if near(ui, b) {
                self.want(&route)
            }
            let page = self.pages.get(&route).cloned();
            let record = match page.as_deref() {
                Some(Page::Album(a)) => Some(a),
                _ => None,
            };
            if let Some(r) = record {
                let songs = 46. * r.tracks.len() as f32 + disc_room(disc_starts(r.tracks.iter().map(|t| t.disc_number)).len());
                self.v.apple.tall.insert(c.uri.clone(), z.max(first + songs));
            }
            let tall = known(self, &c.uri, z);
            let b = wider(row(ui, tall + 44.));
            if b.intersects(&ui.clip) {
                let wide = [0, 1].map(|e| b.width() - room.between(ends) + ends[e] - taken[e]);
                self.record_apple(ui, b, z, (vec2(slide[0], first), wide), whole.is_none(), c, record)
            }
        }
        if whole.is_none() {
            self.v.apple.tall.insert(i.uri.clone(), ui.next_pos().y - start);
        }
    }
    /// A record with its cover on the left and its songs on the right. `songs.x` is how far those have gone
    /// to the left, which they do once they are below it, and `songs.y` where the first one is. `ends` is how
    /// wide they are without the sheet and next to it. `saves` gives it the button for the library, which the discography only has in the menu.
    #[allow(clippy::too_many_arguments)]
    fn record_apple(&mut self, ui: &mut Ui, b: Rect, z: f32, (songs, ends): (Vec2, [f32; 2]), saves: bool, c: &Card, p: Option<&AlbumPage>) {
        let art = sub(b, 30., 0., z, z);
        self.card(ui, ("record", &c.uri), art, c, self.card_target(c), (art, false), |d, ui, r, h| {
            let down = press(ui, r);
            d.cover(ui, art, &c.art, false, Icon::Music);
            on_color(ui, |ui| {
                ui.painter().fill(art, cover_radius(z), Color::black(0.22 * h + 0.16 * down));
                d.card_play(ui, r.id, sub(art, 12., z - 46., 34., 34.), c, h.max(d.plays(c)))
            })
        });
        let (x, end) = (30. + z + lerp(30., 16., songs.x), b.width() - 60.);
        let route = Route::item(&c.uri);
        if link_text_ex(ui, ("title", &c.uri), sub(b, x, 0., end - x - 70., 24.), item_title(&c.uri, &c.title), 18., Weight::Bold, WHITE).0 {
            self.go(route)
        }
        let when = p.map(|p| p.year.clone()).filter(|y| !y.is_empty()).or_else(|| year(&c.subtitle).map(|y| y.to_string())).unwrap_or_default();
        text(ui, sub(b, x, 27., end - x - 70., 18.), &when, 12., Weight::Medium, MUTED);
        let mid = b.top() + 24.;
        if round(ui, ("record-more", &c.uri), vec2(b.right() - 45., mid), 25., Icon::Ellipsis, tr("More options"), false) {
            self.popup(ui.ctx, self.card_target(c))
        }
        let saved = self.saved(&c.uri);
        if saves && round(ui, ("record-save", &c.uri), vec2(b.right() - 81., mid), 25., if saved { Icon::Check } else { Icon::Plus }, if saved { tr("Saved") } else { tr("Save") }, false) {
            let item = LibraryItem { name: c.title.clone(), uri: c.uri.clone(), kind: LibraryKind::Album, art: c.art.clone(), ..Default::default() };
            self.change(ui.ctx, Change::Save(item, !saved))
        }
        let Some(p) = p else {
            let route = Route::item(&c.uri);
            if let Some(why) = self.errors.get(&route).copied() {
                text(ui, sub(b, x, 54., end - x, 20.), why, 13., Weight::Regular, MUTED);
                if link_text_ex(ui, ("record-again", &c.uri), sub(b, x, 78., end - x, 20.), tr("Try again"), 13., Weight::Semibold, accent_color()).0 {
                    self.reload(route)
                }
            }
            return;
        };
        // The number of a song stands closer to the edge here than on the page of a record.
        let from = vec2(lerp(x - 14., 20., songs.x), songs.y);
        let songs = Rect { min: b.min + from, max: vec2(b.right() - lerp(54., 24., songs.x), b.bottom()) };
        ui.in_rect(("songs", &c.uri), songs, |ui| {
            ui.spacing = 0.;
            // The records of one artist have no use for the names, and their titles need the room.
            self.rows_ex(ui, Rows { name: &p.title, uri: &p.uri, tracks: &p.tracks, order: None, own: None, added_by: None, limit: usize::MAX, art: false }, false, Some(ends))
        })
    }
    /// Asks for a page that is shown as a part of another one, a few at a time while the listener
    /// scrolls through them. It stays as long as it is in view.
    pub fn want(&mut self, r: &Route) {
        self.v.apple.wants.push(r.clone());
        if self.loading.len() < 6 {
            self.ensure(r)
        }
    }
    /// Stations around the artists the listener knows, and the DJ where there is one.
    fn radio_apple(&mut self, ui: &mut Ui) {
        page_title(ui, tr("Radio"));
        self.ensure(&Route::home());
        let home = self.pages.get(&Route::home()).cloned();
        let sections = match home.as_deref() {
            Some(Page::Home(h)) => &h.sections[..],
            _ => &[],
        };
        let music = self.facet(MUSIC).and_then(|r| {
            self.ensure(&r);
            self.pages.get(&r).cloned()
        });
        let stations = shelves_at(home.as_deref().into_iter().chain(music.as_deref()), &STATIONS);
        let key = [&Route::library(), &Route::home()].map(|r| self.pages.get(r).cloned().map(Same));
        let who = remember(ui.ctx, Id::new("radio-artists"), key, || {
            let mine = library::filter(self.library().iter(), Some(2), "", LibrarySort::Recents);
            let near = sections.iter().flat_map(|s| &s.cards).filter(|c| c.kind == EntityKind::Artist);
            let mut seen = HashSet::new();
            mine.iter().map(library::item_card).chain(near.cloned()).filter(|c| seen.insert(c.uri.clone())).collect::<Vec<Card>>()
        });
        if self.dj_access == Some(true) {
            let a = row(ui, 90.);
            let (r, h) = hit(ui, "dj", a, tr("Spotify DJ"));
            let was = ui.ctx.set_negative(false);
            ui.painter().gradient(a, 12., BLUE.lerp(Color::WHITE, 0.08 * h), Color::hex(0x7a1fa8), vec2(1., 0.4));
            self.dj_sign(ui, r.id, Rect::from_center_size(vec2(a.left() + 46., a.center().y), Vec2::splat(52.)), h);
            text(ui, sub(a, 90., 22., a.width() - 108., 24.), tr("Spotify DJ"), 18., Weight::Bold, Color::WHITE);
            text(ui, sub(a, 90., 46., a.width() - 108., 20.), tr("A set mixed for you, with a voice between the songs"), 13., Weight::Regular, Color::white(0.8));
            ui.ctx.set_negative(was);
            if r.clicked() {
                self.toggle_dj(ui.ctx)
            }
            ui.space(24.)
        }
        for s in &stations {
            self.home_strip(ui, &s.title, &s.cards, Route::whole(s).map(|r| (r, s.total)));
        }
        if who.is_empty() && !stations.is_empty() {
            return;
        }
        if !stations.is_empty() {
            ui.space(22.)
        }
        if who.is_empty() {
            state(ui, Icon::Broadcast, tr("No stations yet"), tr("Follow an artist to see them here"), None);
            return;
        }
        section_title(ui, tr("Artist stations"));
        ui.space(6.);
        let gap = self.look.space;
        let w = self.grid_width(ui);
        let cols = ((w + gap) / (self.look.card + gap)).round().max(2.) as usize;
        for (n, b) in self.grid_cells(ui, who.len(), w, cols, vec2(gap, gap), |z| z) {
            let z = b.width();
            let c = &who[n];
            let label = tf("{name} Radio", &[("name", &c.title)]);
            self.v.right_targets.push((b, self.card_target(c)));
            let (r, h) = hit(ui, ("station", &c.uri), b, &label);
            let was = ui.ctx.set_negative(false);
            self.cover(ui, b, &c.art, false, Icon::User);
            let k = cover_radius(z);
            ui.painter().gradient(b, k, Color::black(0.05 + 0.1 * h), Color::black(0.78), vec2(0., 1.));
            ui.painter().icon(vec2(b.left() + 24., b.top() + 24.), 20., Icon::Broadcast, Color::white(0.92));
            text(ui, sub(b, 14., z - 50., z - 28., 22.), &c.title, 16., Weight::Bold, Color::WHITE);
            text(ui, sub(b, 14., z - 30., z - 28., 18.), tr("Station"), 12., Weight::Medium, Color::white(0.7));
            let on = self.v.radios.get(&c.uri).is_some_and(|list| self.audio.is_context_active(list));
            if on {
                bars(ui, vec2(b.right() - 24., b.top() + 24.), 15., self.audio.is_on())
            }
            ui.ctx.set_negative(was);
            if r.clicked() {
                self.open_radio(&c.uri)
            } else if r.secondary_clicked {
                self.popup(ui.ctx, self.card_target(c))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_again_by_their_route() {
        for (place, _) in Place::ALL {
            assert_eq!(Place::of(&place.route()), Some(place));
        }
        assert_eq!(Place::of(&Route::Cards("cards-1".into())), None);
        assert_eq!(Place::of(&Route::home()), None);
    }
    #[test]
    fn tools_of_a_page_share_its_top() {
        for page in [None, Some((false, true)), Some((true, true)), Some((false, false)), Some((true, false))] {
            for sort in [false, true] {
                let mut last = 0.;
                for room in 145..900 {
                    let room = room as f32;
                    let t = tool_places(room, true, sort, page);
                    // The symbol of the field fits at least, with all that is next to it.
                    assert!(t.field >= 36., "{page:?} {sort} {room}: {t:?}");
                    let (count, all) = (1. + sort as u8 as f32 + page.is_some() as u8 as f32, if sort { 36. } else { 0. } + if page.is_some() { t.wide() } else { 0. });
                    assert!(t.field + all + count * t.gap <= room + 0.01, "{page:?} {sort} {room}: {t:?}");
                    // It gets wider with the page, but for the steps where another button comes back.
                    assert!(t.field >= last || t.field < 80., "{page:?} {sort} {room}: {t:?}");
                    last = t.field
                }
            }
        }
        // The page of the picture from 25.12, where it was gone: 596 points, with only the list to sort.
        assert!(tool_places(541., true, true, None).field > 218.);
    }
    #[test]
    fn buttons_of_a_page_fit_next_to_its_cover() {
        for page in 390..900 {
            let page = page as f32;
            let w = page - cover_size(page) - 51.;
            for rounds in 0..=4 {
                for word in [28., 45., 70.] {
                    let (play, gap, _) = action_sizes(w, rounds, word);
                    assert!(play >= 36. && gap >= 4. && play + rounds as f32 * (36. + gap) <= w + 0.01, "{page}, {rounds}, {word}: {play} {gap}")
                }
            }
        }
    }
    #[test]
    fn shelves_are_told_apart_by_where_they_are() {
        let card = Card { uri: "spotify:playlist:p".into(), kind: EntityKind::Playlist, title: String::new(), subtitle: String::new(), art: ImageSet::default(), color: None, round: false, track: None };
        let page = |shelves: &[(&str, &str)]| {
            let sections = shelves.iter().map(|(uri, title)| HomeSection { uri: (*uri).into(), title: (*title).into(), cards: vec![card.clone()], ..Default::default() }).collect();
            Page::Home(HomeData { sections, ..Default::default() })
        };
        let home = page(&[("spotify:section:a", "Похоже на: piano instrumental: радио"), (NEW_MUSIC[1], "Это Новинки по пятницам!")]);
        let music = page(&[(NEW_MUSIC[1], "Again"), (NEW_MUSIC[2], "Новая музыка специально для тебя"), (STATIONS[0], "Рекомендуемые станции")]);
        let found = |places: &[&str]| shelves_at([&home, &music], places).iter().map(|s| s.title.clone()).collect::<Vec<_>>();
        assert_eq!(found(&NEW_MUSIC), ["Это Новинки по пятницам!", "Новая музыка специально для тебя"]);
        assert_eq!(found(&STATIONS), ["Рекомендуемые станции"], "not everything with a radio in its title");
    }
    #[test]
    fn single_cards_of_home_share_a_shelf() {
        let card = |uri: &str| Card { uri: uri.into(), kind: EntityKind::Album, title: String::new(), subtitle: String::new(), art: ImageSet::default(), color: None, round: false, track: None };
        let shelf = |title: &str, cards: &[&str]| HomeSection { title: title.into(), cards: cards.iter().map(|c| card(c)).collect(), ..Default::default() };
        let seen = |sections: &[HomeSection]| home_rows(sections, "Made for you").iter().map(|r| (r.title.to_string(), r.cards.iter().map(|c| c.uri.clone()).collect::<String>())).collect::<Vec<_>>();
        let rows = |r: &[(&str, &str)]| r.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let home = [shelf("Made for you", &["a"]), shelf("Jump back in", &["b", "c"]), shelf("More like Ода", &["d"]), shelf("Made for you", &["a"])];
        assert_eq!(seen(&home), rows(&[("Made for you", "ad"), ("Jump back in", "bc")]));
        // One alone keeps what it is recommended for.
        assert_eq!(seen(&home[1..3]), rows(&[("Jump back in", "bc"), ("More like Ода", "d")]));
    }
    #[test]
    fn years_are_read_from_what_spotify_says_about_a_record() {
        assert_eq!(year("2024 • Album"), Some(2024));
        assert_eq!(year("Single, 1999"), Some(1999));
        assert_eq!(year("12 songs"), None);
    }
    #[test]
    fn columns_stay_wide_enough() {
        assert_eq!(column_cuts([0.; 2], Columns::Dated, 900., 110.), [0.5, 0.845]);
        assert_eq!(column_cuts([0.; 2], Columns::List, 900., 110.), [0.6, 1.]);
        assert_eq!(column_cuts([0.; 2], Columns::Record, 900., 110.), [0.62, 1.]);
        assert_eq!(column_cuts([0.5, 1.], Columns::Plays, 900., 110.), [0.5, 0.86], "the title stays where an album had no more columns");
        // Every width that a window goes through.
        for free in (250..1600).map(|n| n as f32 + 0.37) {
            for words in [64., 98.3, 110.7, 140.] {
                column_cuts([0.99, 0.995], Columns::Plays, free, words);
            }
        }
        for free in [320., 700., 1400.] {
            for saved in [[0.01, 0.02], [0.99, 0.995], [0.9, 0.2], [f32::NAN, 0.5], [-1., 0.4]] {
                for kind in [Columns::Dated, Columns::List, Columns::Record, Columns::Plays] {
                    for words in [64., 110., 140.] {
                        let [a, b] = column_cuts(saved, kind, free, words);
                        let two = kind.two();
                        let (least, last) = ((COLUMN / free).min(0.3) - 1e-4, (words / free).min(0.4) - 1e-4);
                        assert!(a >= least && (two || b - a >= least && 1. - b >= last) && b <= 1., "{saved:?} in {free}: {a} {b}");
                        assert_eq!(column_cuts([a, b], kind, free, words), [a, b], "what was dragged stays");
                    }
                }
            }
        }
        // At a compact 3-column width, title and album compress cleanly to keep the third column visible.
        let [a, b] = column_cuts([0.; 2], Columns::Dated, 320., 118.);
        assert!(a * 320. >= 95. && (b - a) * 320. >= 95. && (1. - b) * 320. >= 117., "{a} {b}");
    }
    #[test]
    fn covers_without_room_move_down_and_the_others_fill_the_page() {
        // A window as wide as that of the listener, the usual one, and one with room for no more than one.
        for (whole, cols, left) in [(883., 4, 3), (1226., 6, 5), (400., 2, 1), (560., 2, 1)] {
            let z = (whole + 21.) / cols as f32 - 21.;
            let (n, size) = columns_beside(whole, 276., cols, z, 21.);
            assert_eq!(n, left, "{whole}");
            assert!((n as f32 * (size + 21.) - 21. - (whole - 276.)).abs() < 0.01, "{whole}: up to the sheet")
        }
        // Cell 12 is the first of the third line, and that of the fourth one next to the sheet.
        let kept = Kept { first: 12, n: 40, cols: [6, 4], step: [100., 110.] };
        assert_eq!([0., 0.5, 1.].map(|out| kept.y(out)), [200., 265., 330.]);
        // A grid above the view counts with all its lines.
        assert_eq!([0., 1.].map(|out| Kept { first: 40, ..kept }.y(out)), [700., 1100.]);
    }
    #[test]
    fn tiles_of_genres_get_fewer_before_they_get_smaller() {
        let (mut last, mut seen) = (6, Vec::new());
        for w in (300..2000).rev() {
            let (n, z) = genre_columns(w as f32, GENRE_GAP);
            assert!(n <= last && (n as f32 * (z + GENRE_GAP) - GENRE_GAP - w as f32).abs() < 0.01, "{w}: {n} of {z}");
            assert!(z >= GENRE_WISH || n == 3, "{w}: {n} of {z}");
            if n != last {
                seen.push(n)
            }
            last = n
        }
        assert_eq!(seen, [5, 4, 3]);
    }
    #[test]
    fn covers_grow_evenly_while_the_sheet_comes() {
        // Six covers in a row that become four next to the sheet, and a narrow page.
        for shut in [1226., 900.] {
            let ends = [shut, shut - 276.].map(|w| record_size(w, record_columns(w), 21.));
            let step = (ends[1] - ends[0]) / 100.;
            for n in 0..=100 {
                let room = Room { whole: shut, gives: 276., out: n as f32 / 100., opens: true };
                let size = room.at((shut - 276. * room.out).round(), |w| record_size(w, record_columns(w), 21.));
                assert!((size - ends[0] - step * n as f32).abs() < 0.01, "{shut}, step {n}: {size}");
            }
        }
    }
    #[test]
    fn plays_go_down_before_they_go_below_the_title() {
        assert_eq!(plays_way(0.), [0.; 2]);
        assert_eq!(plays_way(1.), [1.; 2]);
        let way: Vec<_> = (0..=100).map(|n| plays_way(n as f32 / 100.)).collect();
        for p in way.windows(2) {
            for n in 0..2 {
                assert!((0. ..0.03).contains(&(p[1][n] - p[0][n])), "{p:?}")
            }
        }
        assert!(way.iter().all(|[down, left]| *left < 0.1 || *down > 0.7));
    }
    #[test]
    fn discs_begin_where_their_number_changes() {
        assert_eq!(disc_starts([1, 1, 1].into_iter()), [0usize; 0], "one disc needs no line");
        assert_eq!(disc_starts([0, 0].into_iter()), [0usize; 0], "nor does an album without numbers");
        assert_eq!(disc_starts([1, 1, 2, 3, 3].into_iter()), [0, 2, 3]);
        // A search can leave out the first disc and songs in between.
        assert_eq!(disc_starts([2, 3].into_iter()), [0, 1]);
        assert_eq!([0, 1, 3].map(disc_room), [0., FIRST_DISC, FIRST_DISC + 2. * DISC]);
    }
    #[test]
    fn titles_tell_singles_apart() {
        let facts = |kind: &str| ReleaseFacts { kind: kind.into(), ..Default::default() };
        assert_eq!(record_title("trial", Some(&facts("Single"))), format!("trial - {}", tr("Single")));
        assert_eq!(record_title("Night EP", Some(&facts("EP"))), "Night EP");
        assert_eq!(record_title("Eve", Some(&facts("Album"))), "Eve");
        assert_eq!(record_title("Eve", None), "Eve");
    }
    #[test]
    fn loading_spinner_waits_for_one_second_stall() {
        let mut since = None;
        assert_eq!(stall_after(false, &mut since, 10.0, 1.0), (false, None));
        assert_eq!(since, None);
        // Starts loading at t = 10.0 -> no spinner, wakes once at +1.0s.
        assert_eq!(stall_after(true, &mut since, 10.0, 1.0), (false, Some(1.0)));
        assert_eq!(since, Some(10.0));
        // Still loading at t = 10.75 -> still hidden, remaining deadline 0.25s.
        let (stalled, wait) = stall_after(true, &mut since, 10.75, 1.0);
        assert!(!stalled);
        assert!((wait.unwrap() - 0.25).abs() < 1e-6);
        // At t = 11.0 -> stalled, show spinner, no more stall deadline needed.
        assert_eq!(stall_after(true, &mut since, 11.0, 1.0), (true, None));
        // Loading finishes -> resets cleanly.
        assert_eq!(stall_after(false, &mut since, 11.1, 1.0), (false, None));
        assert_eq!(since, None);
    }
    #[test]
    fn pages_stay_dark_enough_for_white_text() {
        for hex in [0xffffff, 0xffe000, 0x00ffcc, 0x000000, 0xff2020] {
            let c = page_color(hex, false);
            assert!((0.05..0.31).contains(&c.r.max(c.g).max(c.b)), "{hex:x}");
            // The light look has them brighter, and white still stands out five times.
            let bright = page_color(hex, true);
            assert!(luminance(bright) > luminance(c), "{hex:x}");
            assert!(1.05 / (luminance(bright) + 0.05) > 5., "{hex:x}");
        }
    }
}
