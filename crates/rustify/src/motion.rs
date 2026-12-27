//! What moves at a pace of its own in the Music version. The others keep the numbers they always had, which
//! are those at the call sites.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// One page goes over into the next.
    Page,
    /// The panel on the right, and the page that makes room for it.
    Panel,
    /// The lines of the lyrics.
    Lyrics,
    /// Menus and lists.
    Menus,
    /// A cover appears once it has loaded.
    Covers,
    /// Rows of covers follow the wheel and the arrows.
    Shelves,
}

/// How many times as fast as in the other versions. What is large glides, and menus are there quickly.
pub fn speed(m: Move) -> f32 {
    if !css::apple() {
        return 1.;
    }
    match m {
        Move::Page => 1.5,
        Move::Panel => 0.8,
        Move::Lyrics => 0.75,
        Move::Menus => 1.25,
        Move::Covers => 0.7,
        Move::Shelves => 0.5,
    }
}
/// [`speed`] for what counts in the time of a frame.
pub fn rate(m: Move) -> f64 {
    speed(m).into()
}
/// How long something takes that takes `base` seconds in the other versions.
pub fn secs(m: Move, base: f64) -> f64 {
    base / rate(m)
}
pub fn tune(m: Move, base: Tuning) -> Tuning {
    base.paced(speed(m))
}

#[test]
fn only_music_has_a_pace_of_its_own() {
    for skin in [Skin::Glass, Skin::Spotify] {
        css::set_skin(skin);
        for m in [Move::Page, Move::Panel, Move::Lyrics, Move::Menus, Move::Covers, Move::Shelves] {
            assert_eq!((secs(m, 0.26), tune(m, Tuning::SMOOTH)), (0.26, Tuning::SMOOTH), "{m:?} in {skin:?}")
        }
    }
    css::set_skin(Skin::Apple);
    assert_eq!((secs(Move::Shelves, 0.3), tune(Move::Shelves, Tuning::new(0.17, 1.))), (0.6, Tuning::new(0.34, 1.)));
    css::set_skin(Skin::Glass)
}
