//! Finding songs in a playlist or an album: what the typed words mean, and the field for them where a look
//! has no line of tools above the page. Apple Music has one, see `tools_apple`.
use super::*;
use rust_glass::{geometry::lerp, widgets::text_edit::select_all};

/// The button, and the height of the field it opens into.
const SIDE: f32 = 34.;
/// The widest field, and what it needs next to the other controls. With less it has a line of its own.
const FIELD: f32 = 260.;
const LEAST: f32 = 170.;

/// Letters that are found by typing those before them.
const MARKED: [(&str, &str); 36] = [
    ("a", "àáâãäåāăąǎạảấầẩẫậắằẳẵặ"),
    ("ae", "æ"),
    ("c", "çćĉċč"),
    ("d", "ďđð"),
    ("e", "èéêëēĕėęěẹẻẽếềểễệ"),
    ("g", "ĝğġģ"),
    ("h", "ĥħ"),
    ("i", "ìíîïĩīĭįıǐịỉ"),
    ("j", "ĵ"),
    ("k", "ķ"),
    ("l", "ĺļľŀł"),
    ("n", "ñńņňŋ"),
    ("o", "òóôõöøōŏőơǒọỏốồổỗộớờởỡợ"),
    ("oe", "œ"),
    ("r", "ŕŗř"),
    ("s", "śŝşšș"),
    ("ss", "ß"),
    ("t", "ţťŧț"),
    ("th", "þ"),
    ("u", "ùúûüũūŭůűųưǔụủứừửữự"),
    ("w", "ŵ"),
    ("y", "ýÿŷỳỵỷỹ"),
    ("z", "źżž"),
    ("е", "ёѐ"),
    ("и", "йѝ"),
    ("і", "ї"),
    ("г", "ґѓ"),
    ("к", "ќ"),
    ("α", "ά"),
    ("ε", "έ"),
    ("η", "ή"),
    ("ι", "ίϊΐ"),
    ("ο", "ό"),
    ("υ", "ύϋΰ"),
    ("ω", "ώ"),
    ("σ", "ς"),
];
/// Text in small letters without accents and signs, so that "beyonce" finds "Beyoncé" and "dont" "Don’t".
fn plain(small: &str) -> String {
    let mut out = String::with_capacity(small.len());
    for c in small.chars() {
        if c.is_ascii_alphanumeric() || c.is_whitespace() {
            out.push(c)
        } else if !c.is_ascii() && c.is_alphanumeric() {
            match MARKED.iter().find(|(_, marked)| marked.contains(c)) {
                Some((letters, _)) => out.push_str(letters),
                None => out.push(c),
            }
        }
    }
    out
}

struct Word {
    /// As it was typed, for names that are made of signs.
    typed: String,
    plain: String,
    /// What is between the signs in it: "queen-jazz" are two words, and "AC/DC" can be one as well.
    parts: Vec<String>,
}
/// What is typed to find songs. A song fits when each word is somewhere in its title, its artists or its
/// album, so "artist - song", "song artist" and a few letters of each find the same one.
pub struct Words(Vec<Word>);
impl Words {
    pub fn new(typed: &str) -> Self {
        let typed = typed.to_lowercase();
        // Alone these only stand between a name and the next.
        let words = typed.split_whitespace().filter(|w| !w.chars().all(|c| "-–—|·•".contains(c)));
        Self(
            words
                .map(|w| Word {
                    typed: w.to_owned(),
                    plain: plain(w),
                    parts: w.split(|c: char| c.is_ascii_punctuation() || "–—·•".contains(c)).map(plain).filter(|p| !p.is_empty()).collect(),
                })
                .collect(),
        )
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// `by` is who added the song, where that tells songs apart.
    pub fn fit(&self, t: &Track, by: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        // No word goes over from one into the next.
        let small = [t.title.as_str(), &t.artist_names, t.album.as_ref().map_or("", |a| &a.name), by].join("\n").to_lowercase();
        let text = plain(&small);
        let has = |s: &String| !s.is_empty() && text.contains(s.as_str());
        self.0.iter().all(|w| small.contains(&w.typed) || has(&w.plain) || w.parts.len() > 1 && w.parts.iter().all(has))
    }
}

/// What can be found on a page, as the hint of the field for it. Empty where there is no such field.
pub fn find_hint(place: Option<apple::Place>, page: Option<&Page>) -> &'static str {
    use apple::Place;
    // Only Apple Music has places, and its field is there before the songs are.
    let apple = css::apple();
    match (place.filter(|_| apple), page) {
        (Some(Place::Artists), _) => tr("Find in artists"),
        (Some(Place::Albums), _) => tr("Find in albums"),
        (Some(Place::Playlists), _) => tr("Find in playlists"),
        (Some(Place::Songs), _) => tr("Find in songs"),
        (_, Some(Page::Album(a))) if apple || !a.tracks.is_empty() => tr("Find in album"),
        (_, Some(Page::List(l))) if apple || !l.tracks.is_empty() => tr("Find in playlist"),
        (_, Some(Page::Show(s, _))) if apple && s.show.is_podcast => tr("Find in podcast"),
        _ => "",
    }
}

impl Desk {
    /// Another page starts without what was looked for on the last one. Returns whether it is another one.
    pub fn find_follows(&mut self) -> bool {
        let v = &mut self.v.apple;
        if v.find_on.as_ref() == Some(&self.route) {
            return false;
        }
        // The page that is left keeps its songs while it goes.
        v.find_was = std::mem::take(&mut v.find);
        (v.find_asked, v.find_focus, v.loved) = (false, false, false);
        v.find_on = Some(self.route.clone());
        true
    }
    /// Opens the field of this page with the keyboard in it. Returns whether the page has one.
    pub fn find_here(&mut self, ctx: &mut Context) -> bool {
        self.find_follows();
        let page = self.pages.get(&self.route).cloned();
        // Without songs that page has no field.
        let files = matches!(page.as_deref(), Some(Page::Files(ts)) if !ts.is_empty()) && self.v.files_tab == 0;
        if !files && find_hint(apple::Place::of(&self.route), page.as_deref()).is_empty() {
            return false;
        }
        // The big player lies over the page, and so do the lyrics in the Spotify version.
        (self.v.expanded, self.v.fullscreen) = (false, false);
        if css::spotify() && self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
        (self.v.search_history_open, self.v.suggest_open) = (false, false);
        self.dj_close();
        (self.v.apple.find_asked, self.v.apple.find_focus) = (true, true);
        ctx.request_repaint();
        true
    }
    /// Shows all songs again.
    pub fn close_find(&mut self, ctx: &mut Context) {
        let v = &mut self.v.apple;
        v.find.clear();
        v.find_asked = false;
        if std::mem::take(&mut v.find_typing) {
            ctx.set_focus(None)
        }
    }
    /// Gives the keyboard to the field `id` if it was asked for, and selects what is in it. One that scrolls
    /// with the page has its `top` there.
    pub fn find_focused(&mut self, ctx: &mut Context, id: Id, top: Option<f32>) -> bool {
        let sent = !self.v.rendering_old && std::mem::take(&mut self.v.apple.find_focus);
        if sent {
            ctx.set_focus(Some(id));
            select_all(ctx, id);
            self.v.apple.find_top = top;
            ctx.request_repaint()
        }
        sent
    }
    /// How far a page has to be scrolled for the field that was just opened, when that is above what is seen or
    /// so far down that no song would fit below it. The page is scrolled by `at`, and seen from `top` on.
    pub fn find_scroll(&mut self, at: f32, top: f32, height: f32) -> Option<f32> {
        let y = self.v.apple.find_top.take()? - top;
        (y < 0. || y > height * 0.5).then_some((at + y - 12.).max(0.))
    }
    /// The button for that field at the end of `free`, a part of a line that has other controls. The field
    /// grows out of it, or comes below where that is too narrow.
    pub fn find_tool(&mut self, ui: &mut Ui, p: &Page, free: Rect) {
        let hint = find_hint(None, Some(p));
        if hint.is_empty() {
            return;
        }
        let old = self.v.rendering_old;
        let asked = if old { !self.v.apple.find_was.is_empty() } else { self.v.apple.find_asked };
        let beside = free.width() >= LEAST;
        let open = ui.ctx.animate_bool(ui.make_id("find-open"), asked && beside, Tuning::new(0.3, 1.)).clamp(0., 1.);
        let whole = if beside { free.width().min(FIELD) } else { ui.available_width().min(FIELD) };
        let w = lerp(SIDE, whole, open);
        let a = rect(free.right() - w, free.center().y - SIDE * 0.5, w, SIDE);
        if beside && (asked || open > 0.01) {
            return self.find_field(ui, a, whole, hint);
        }
        if free.width() >= SIDE && icon(ui, "find", a, Icon::Search, hint, asked) {
            if asked { self.close_find(ui.ctx) } else { self.find_here(ui.ctx); }
        }
        if asked {
            let line = row(ui, SIDE + 8.);
            self.find_field(ui, sub(line, 0., 2., whole, SIDE), whole, hint)
        }
    }
    /// The field itself, which is `whole` points wide once it is open.
    fn find_field(&mut self, ui: &mut Ui, a: Rect, whole: f32, hint: &str) {
        let old = self.v.rendering_old;
        let mut text = if old { self.v.apple.find_was.clone() } else { std::mem::take(&mut self.v.apple.find) };
        let usual = std::mem::replace(&mut ui.ctx.theme.control_height, a.height());
        let short = ui.ctx.measure(hint, ui.ctx.theme.body_size, Weight::Regular).x + 54. > whole;
        let r = ui.in_rect("find-field", a, |ui| ui.add(TextEdit::new(&mut text).search().hint(if short { tr("Search") } else { hint }).width(a.width())));
        ui.ctx.theme.control_height = usual;
        ui.ctx.access_label(r.id, hint);
        if old {
            return;
        }
        self.v.apple.find = text;
        let sent = self.find_focused(ui.ctx, r.id, Some(a.top()));
        // The button that clears it gives the keyboard back to it within this frame.
        let typing = r.focused || ui.ctx.has_focus(r.id);
        self.v.editing |= typing;
        self.v.apple.find_typing = typing;
        // It stays open for as long as it does something.
        self.v.apple.find_asked = sent || typing || !self.v.apple.find.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artists: &str, album: &str) -> Track {
        Track { title: title.into(), artist_names: artists.into(), album: Some(AlbumRef { name: album.into(), ..Default::default() }), ..Default::default() }
    }
    fn finds(typed: &str, t: &Track) -> bool {
        Words::new(typed).fit(t, "")
    }
    #[test]
    fn a_song_is_found_by_its_names_in_any_order() {
        let t = song("Get Lucky (feat. Pharrell Williams)", "Daft Punk, Pharrell Williams, Nile Rodgers", "Random Access Memories");
        for typed in [
            "get lucky",
            "daft punk",
            "random access",
            "Daft Punk - Get Lucky",
            "Get Lucky - Daft Punk",
            "daft punk – get lucky",
            "daft punk-get lucky",
            "get lucky random access memories",
            "memories daft lucky",
            "nile daft",
            "daf luc",
            "  LUCKY  ",
            "daft punk -",
            "feat pharrell",
        ] {
            assert!(finds(typed, &t), "{typed:?}")
        }
        for typed in ["daft punk - one more time", "lucky dafty", "luckydaft", "memoriesx"] {
            assert!(!finds(typed, &t), "{typed:?}")
        }
    }
    #[test]
    fn accents_and_signs_need_not_be_typed() {
        for (typed, title, artist) in [
            ("beyonce", "Halo", "Beyoncé"),
            ("beyoncé halo", "Halo", "Beyoncé"),
            ("sigur ros", "Hoppípolla", "Sigur Rós"),
            ("dont stop", "Don’t Stop", "Fleetwood Mac"),
            ("don't stop", "Don’t Stop", "Fleetwood Mac"),
            ("acdc", "Thunderstruck", "AC/DC"),
            ("ac/dc", "Thunderstruck", "AC/DC"),
            ("ac dc", "Thunderstruck", "AC/DC"),
            ("strasse", "Straße", "Mia"),
            ("ежик", "Ёжик", "Кто-то"),
            ("雨宿り", "雨宿り", "雨宿り"),
            // An accent that is a character of its own.
            ("cafe", "Cafe\u{301}", "Mia"),
        ] {
            assert!(finds(typed, &song(title, artist, "")), "{typed:?}")
        }
    }
    #[test]
    fn signs_are_words_when_a_name_is_made_of_them() {
        let t = song("÷", "Ed Sheeran", "÷ (Deluxe)");
        assert!(finds("÷", &t) && finds("sheeran ÷", &t));
        assert!(!finds("÷", &song("Shape of You", "Ed Sheeran", "")));
        assert!(!finds("???", &t));
    }
    #[test]
    fn nothing_typed_hides_nothing() {
        for typed in ["", "   ", "-", " – "] {
            assert!(Words::new(typed).is_empty() && finds(typed, &Track::default()), "{typed:?}")
        }
    }
    #[test]
    fn a_shared_playlist_is_searched_by_who_added_a_song() {
        let t = song("Halo", "Beyoncé", "");
        assert!(Words::new("halo georgia").fit(&t, "Georgia") && !Words::new("halo georgia").fit(&t, "Sam"));
    }
}
