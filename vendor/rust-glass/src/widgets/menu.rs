//! Menus, menu buttons, combo boxes and context menus.

use std::rc::Rc;

use crate::accessibility::Role;
use crate::animation::Tuning;
use crate::color::Color;
use crate::context::{Context, Cursor, Id, Order, Response, Sense};
use crate::geometry::{Rect, Vec2, vec2};
use crate::icon::Icon;
use crate::material::Glass;
use crate::text::{TextLayout, TextStyle, Weight};
use crate::ui::{Ui, Widget};
use crate::widgets::popup::{GAP, PAD, PopupFrom, popup, popup_at, popup_cover, popup_presence, popup_progress, popup_shown, widest};
use crate::widgets::press::PressEffect;
use crate::widgets::scroll::{ScrollArea, restore_scroll_offset};

/// Height of a [`MenuItem`].
const ITEM: f32 = 36.0;

/// Row inside a menu.
pub struct MenuItem<'a> {
    label: &'a str,
    icon: Option<Icon>,
    shortcut: &'a str,
    checked: bool,
    destructive: bool,
}

impl<'a> MenuItem<'a> {
    /// Creates a menu item.
    pub fn new(label: &'a str) -> Self {
        Self { label, icon: None, shortcut: "", checked: false, destructive: false }
    }
    /// Shows `icon` before the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Shows a keyboard shortcut at the end, such as `Ctrl N`. It is only a label.
    pub fn shortcut(mut self, shortcut: &'a str) -> Self {
        self.shortcut = shortcut;
        self
    }
    /// Shows a check mark when `checked`.
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
    /// Shows the item in red, for actions that delete something.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

impl Widget for MenuItem<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let w = ui.available_width();
        let mut r = ui.allocate_response(vec2(w, ITEM), Sense::Click);
        ui.focusable(r.id);
        if let Some(n) = ui.access(r.id, Role::MenuItem, r.rect) {
            n.label(self.label);
            if self.checked {
                n.selected(true);
            }
        }
        // Press on one item, slide, release on another. A press on anything else, such as the
        // scroll bar, picks nothing.
        let (origin, press) = (ui.ctx.input.press_origin, Id::new("menu-press"));
        if r.pressed {
            ui.ctx.set(press, Some(origin));
        }
        if ui.ctx.input.released
            && !ui.ctx.input.canceled
            && !ui.ctx.ghost
            && ui.enabled
            && ui.opacity > 0.6
            && ui.ctx.get::<Option<Vec2>>(press) == Some(origin)
            && ui.ctx.input.pointer.is_some_and(|p| {
                r.rect.intersect(ui.clip).contains(p) && (origin - p).length() > 12.0
            })
        {
            r.clicked = true;
        }
        let h = ui.ctx.animate_bool(r.id, r.hovered, Tuning::SNAP);
        let st = TextStyle::new(ui.ctx.theme.body_size).weight(Weight::Medium);
        let l = ui.layout_text(self.label, &st);
        let s = ui.layout_text(self.shortcut, &TextStyle::new(ui.ctx.theme.caption_size));
        let ends = 24.0 + if self.icon.is_some() { 30.0 } else { 0.0 } + if self.checked { 24.0 } else { 0.0 };
        let need = l.size.x + ends + if self.shortcut.is_empty() { 0.0 } else { s.size.x + 16.0 };
        let most = ui.ctx.get::<f32>(widest()).max(need.ceil());
        ui.ctx.set(widest(), most);
        let c = if self.destructive { Color::RED } else { ui.surface.text_color() };
        let (fill, sec) = (ui.surface.fill_color(), ui.surface.secondary_color());
        if r.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        let mut p = ui.painter();
        p.fill(r.rect, 14.0, fill.fade(h));
        let cy = r.rect.center().y;
        let mut x = r.rect.min.x + 12.0;
        if let Some(i) = self.icon {
            p.icon(vec2(x + 9.0, cy), 18.0, i, c);
            x += 30.0;
        }
        p.text(vec2(x, cy - l.size.y * 0.5), &l, c);
        let mut rx = r.rect.max.x - 12.0;
        if self.checked {
            p.icon(vec2(rx - 8.0, cy), 16.0, Icon::Check, c);
            rx -= 24.0;
        }
        p.text(vec2(rx - s.size.x, cy - s.size.y * 0.5), &s, sec);
        ui.focus_ring(r.id, r.rect, 14.0);
        r
    }
}

/// `text` in one line of `width`: a little smaller where it is too long, and cut off after that.
fn fitted(ui: &mut Ui, text: &str, style: TextStyle, width: f32) -> Rc<TextLayout> {
    let whole = ui.layout_text(text, &style);
    if whole.size.x <= width {
        return whole;
    }
    let small = TextStyle { size: (style.size * width / whole.size.x).max(style.size * 0.84), ..style };
    let whole = ui.layout_text(text, &small);
    if whole.size.x <= width + 0.5 {
        return whole;
    }
    let mut cut: Vec<char> = text.chars().collect();
    loop {
        cut.pop();
        let l = ui.layout_text(&format!("{}…", cut.iter().collect::<String>().trim_end()), &small);
        if l.size.x <= width || cut.is_empty() {
            return l;
        }
    }
}

/// A button that opens a menu. Its glass grows into the menu, and the menu
/// flows back into the button when it closes.
pub struct MenuButton<'a> {
    label: &'a str,
    icon: Option<Icon>,
    chevron: bool,
    width: f32,
    min_width: f32,
    over: Option<f32>,
}

impl<'a> MenuButton<'a> {
    /// Creates a menu button. Leave `label` empty for an icon only button.
    pub fn new(label: &'a str) -> Self {
        Self { label, icon: None, chevron: false, width: 230.0, min_width: 0.0, over: None }
    }
    /// Shows `icon` before the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Shows an up and down chevron at the end, as on a combo box.
    pub fn chevron(mut self) -> Self {
        self.chevron = true;
        self
    }
    /// Sets the width of the menu. The default is 230.
    pub fn menu_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    /// Makes the button at least `width` points wide. Its label then starts
    /// at the left.
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }
    /// Opens the menu so that what is `y` points below its top comes over the button, as far as the
    /// window has room for that.
    pub fn over(mut self, y: f32) -> Self {
        self.over = Some(y);
        self
    }

    /// Shows the button, and the menu items drawn by `f` while it is open.
    /// Close the menu with [`Context::set_popup`](crate::Context::set_popup)
    /// on the returned id when an item is clicked.
    pub fn show(self, ui: &mut Ui, f: impl FnOnce(&mut Ui)) -> Response {
        let st = TextStyle::new(ui.ctx.theme.body_size).weight(Weight::Semibold);
        // One that shows a choice keeps to its width.
        let l = if self.chevron { fitted(ui, self.label, st, self.min_width.max(80.0) - 48.0) } else { ui.layout_text(self.label, &st) };
        let h = ui.ctx.theme.control_height;
        let has_text = !self.label.is_empty();
        let iw = if self.icon.is_some() { 17.0 } else { 0.0 };
        let gap = if has_text && self.icon.is_some() { 7.0 } else { 0.0 };
        let cw = if self.chevron { 18.0 } else { 0.0 };
        let w = if has_text { (l.size.x + iw + gap + cw + 30.0).max(self.min_width) } else { h };
        let r = ui.allocate_response(vec2(w, h), Sense::Click);
        ui.focusable(r.id);
        if r.hovered {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if r.clicked && !ui.ctx.popup_open(r.id) {
            ui.ctx.set_popup(r.id, true);
        }
        let open = ui.ctx.popup_open(r.id);
        let role = if self.chevron { Role::ComboBox } else { Role::Button };
        if let Some(n) = ui.access(r.id, role, r.rect) {
            n.label(if has_text { self.label } else { self.icon.map_or("Menu", Icon::name) }).expanded(open);
        }
        let t = popup_progress(ui.ctx, r.id);
        let shown = popup_shown(ui.ctx, r.id);
        let gel = PressEffect::update(ui.ctx, &r, 1.0);
        let fade = 1.0 - popup_presence(t);
        let mut s = ui.surface;
        let corner = ui.ctx.theme.control_corner;
        // The glass of the button becomes the menu: while the menu is shown
        // the popup draws it, starting from the shape and look of the button.
        // A button drawn as a fill on glass is lifted into the glass of the
        // menu as it sets off, and comes back as the menu lands.
        let from = if ui.surface.is_glass() {
            let c = s.fill_color();
            let lifted = 1.0 - popup_cover(ui.ctx, r.id);
            ui.painter().fill(gel.rect, corner, c.fade(lifted * (1.0 + 0.5 * gel.hover)));
            PopupFrom::Fill { rect: gel.rect, corner }
        } else {
            let mut g = Glass::new(gel.rect, corner, ui.ctx.theme.regular);
            let a = ui.ctx.prepare_glass(r.id, &mut g, true);
            s = a.surface();
            gel.apply(&mut g);
            if !shown {
                ui.painter().glass(&g);
            }
            PopupFrom::Glass { rect: gel.rect, corner, material: g.material, darkness: a.darkness, glow: g.glow }
        };
        ui.focus_ring(r.id, gel.rect, corner);
        let width = self.width.max(gel.rect.width());
        let at = self.over.map(|y| {
            let right = r.rect.center().x > ui.ctx.screen.center().x;
            vec2(if right { r.rect.max.x - width } else { r.rect.min.x }, r.rect.center().y - y)
        });
        popup_at(ui.ctx, r.id, from, at, width, f);

        // The label sits on the glass. While the menu has the glass, the
        // label is drawn on top of it, so it stays sharp as the menu flows
        // back into the button, as on iOS.
        let c = s.text_color().fade(fade);
        let content = l.size.x + iw + gap + cw;
        let k = gel.scale;
        let mut x = if self.min_width > 0.0 && has_text {
            gel.rect.min.x + 15.0
        } else {
            gel.rect.center().x - content * k * 0.5
        };
        let cy = gel.rect.center().y;
        let sec = s.secondary_color().fade(fade);
        let mut p = if shown {
            let (clip, mask, opacity) = (ui.clip, ui.mask, ui.opacity);
            let layer = ui.ctx.layer(r.id.with("popup"), Order::Popup);
            let mut p = ui.ctx.painter(layer, clip);
            p.mask = mask;
            p.opacity = opacity;
            p
        } else {
            ui.painter()
        };
        if let Some(i) = self.icon {
            p.icon(vec2(x + iw * k * 0.5, cy), 17.0 * k, i, c);
            x += (iw + gap) * k;
        }
        if has_text {
            p.text_centered(Rect::from_center_size(vec2(x + l.size.x * k * 0.5, cy), l.size), &l, c, k);
        }
        if self.chevron {
            p.icon(vec2(gel.rect.max.x - 18.0, cy), 15.0, Icon::ChevronsUpDown, sec);
        }
        r
    }
}

/// A button that shows the selected option and opens a menu of all options, with the selected one where
/// the button was. Another click in the same place changes nothing.
pub struct ComboBox<'a> {
    selected: &'a mut usize,
    options: &'a [&'a str],
    width: f32,
    max_height: Option<f32>,
}

impl<'a> ComboBox<'a> {
    /// Creates a combo box that sets `selected` to the index of the chosen
    /// option.
    pub fn new(selected: &'a mut usize, options: &'a [&'a str]) -> Self {
        Self { selected, options, width: 180.0, max_height: None }
    }
    /// Sets the width of the button and its menu. The default is 180.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    /// Caps the height of the option list; longer lists scroll inside it and
    /// open at the selected option.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Shows the combo box. Returns `true` when the selection changed.
    pub fn show(self, ui: &mut Ui) -> bool {
        let now = (*self.selected).min(self.options.len().saturating_sub(1));
        let label = self.options.get(now).copied().unwrap_or("");
        let mut pick = None;
        let row = ITEM + GAP;
        let all = self.options.len() as f32 * row - GAP;
        let max_height = self.max_height.filter(|height| *height < all);
        let start = max_height.map_or(0.0, |height| (now as f32 * row - (height - ITEM) * 0.5).min(all - height).max(0.0));
        // The menu keeps its place until it is gone, also when something else was chosen.
        let placed = ui.make_id("combo-placed");
        let before = ui.ctx.get::<Option<f32>>(placed);
        let over = before.unwrap_or(PAD + now as f32 * row - start + ITEM * 0.5);
        // With the check mark, wherever that is.
        let st = TextStyle::new(ui.ctx.theme.body_size).weight(Weight::Medium);
        let longest = self.options.iter().map(|o| ui.layout_text(o, &st).size.x).fold(0.0, f32::max);
        let width = (longest.ceil() + 48.0 + 2.0 * PAD).max(self.width).min(ui.ctx.screen.width() - 16.0);
        let r =
            MenuButton::new(label).chevron().min_width(self.width).menu_width(width).over(over).show(ui, |ui| {
                ui.ctx.set(placed, Some(over));
                let mut draw = |ui: &mut Ui| {
                    for (i, o) in self.options.iter().enumerate() {
                        if ui.add(MenuItem::new(o).checked(i == now)).clicked {
                            pick = Some(i);
                        }
                    }
                };
                if let Some(height) = max_height {
                    if before.is_none() {
                        restore_scroll_offset(ui, "combo-options", vec2(0.0, start));
                    }
                    ScrollArea::new()
                        .id("combo-options")
                        .height(height)
                        .bar_inset(2.0)
                        .fade(8.0, 12.0)
                        .show(ui, |ui| draw(ui));
                } else {
                    draw(ui);
                }
            });
        if !popup_shown(ui.ctx, r.id) {
            ui.ctx.set(placed, None::<f32>);
        }
        if let Some(i) = pick {
            ui.ctx.set_popup(r.id, false);
            *self.selected = i;
            return i != now;
        }
        false
    }
}

/// Menu on secondary click, forming at the pointer.
pub fn context_menu(ctx: &mut Context, target: &Response, width: f32, f: impl FnOnce(&mut Ui)) {
    let id = target.id.with("ctx");
    if target.secondary_clicked {
        let p = ctx.pointer_or(target.rect.center());
        ctx.set(id, p);
        ctx.set_popup(id, true);
    }
    let at: Vec2 = ctx.get(id);
    popup(ctx, id, PopupFrom::Point(at), width, f);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Event, Key};
    use crate::widgets::panel::region;

    #[test]
    fn only_a_press_on_an_item_picks_the_one_it_ends_on() {
        let names: Vec<String> = (0..12).map(|i| format!("Item {i}")).collect();
        let options: Vec<&str> = names.iter().map(String::as_str).collect();
        let (mut ctx, mut selected) = (Context::new(), 0);
        ctx.set_accessibility(true);
        let mut frames = |ctx: &mut Context, events: &[Event]| {
            for ev in events {
                ctx.begin_frame(vec2(400.0, 400.0), 1.0, ctx.time + 1.0 / 60.0, std::slice::from_ref(ev));
                region(ctx, "page", crate::geometry::rect(0.0, 0.0, 400.0, 400.0), |ui| {
                    ComboBox::new(&mut selected, &options).max_height(180.0).show(ui);
                });
                ctx.end_frame();
            }
            selected
        };
        let at = |ctx: &Context, label: &str| ctx.access_nodes().iter().rfind(|n| n.label == label).unwrap().rect;
        let rest = vec![Event::Focus(true); 90];
        frames(&mut ctx, &rest);
        frames(&mut ctx, &[Event::PointerMoved(vec2(60.0, 15.0)), Event::PointerDown, Event::PointerUp]);
        frames(&mut ctx, &rest);
        let (first, third) = (at(&ctx, "Item 0"), at(&ctx, "Item 2"));

        // Drag the scroll bar and let go of it over an item.
        let bar = vec2(first.max.x - 3.0, first.min.y + 12.0);
        let pull = Event::PointerMoved(bar + vec2(0.0, 30.0));
        frames(&mut ctx, &[Event::PointerMoved(bar), Event::PointerDown, pull.clone(), pull]);
        assert!(at(&ctx, "Item 0").min.y < first.min.y - 1.0, "the list scrolls");
        assert_eq!(frames(&mut ctx, &[Event::PointerMoved(third.center()), Event::PointerUp]), 0);
        assert!(ctx.access_nodes().iter().any(|n| n.label == "Item 2"), "and stays open");

        // From one item to another.
        frames(&mut ctx, &[Event::PointerMoved(bar + vec2(0.0, 30.0)), Event::Scroll(vec2(0.0, 900.0))]);
        frames(&mut ctx, &rest);
        let slide = [Event::PointerMoved(first.center()), Event::PointerDown, Event::PointerMoved(third.center()), Event::PointerUp];
        assert_eq!(frames(&mut ctx, &slide), 2);
    }

    #[test]
    fn a_long_list_opens_at_what_is_selected() {
        let names: Vec<String> = (0..40).map(|i| format!("Item {i}")).collect();
        let options: Vec<&str> = names.iter().map(String::as_str).collect();
        let (mut ctx, mut selected) = (Context::new(), 0);
        ctx.set_accessibility(true);
        for want in [0, 20, 39] {
            selected = want;
            let mut frames = |ctx: &mut Context, events: &[Event]| {
                for ev in events {
                    ctx.begin_frame(vec2(400.0, 400.0), 1.0, ctx.time + 1.0 / 60.0, std::slice::from_ref(ev));
                    region(ctx, "page", crate::geometry::rect(0.0, 0.0, 400.0, 400.0), |ui| {
                        ComboBox::new(&mut selected, &options).max_height(180.0).show(ui);
                    });
                    ctx.end_frame();
                }
            };
            let rest = vec![Event::Focus(true); 90];
            frames(&mut ctx, &rest);
            frames(&mut ctx, &[Event::PointerMoved(vec2(60.0, 15.0)), Event::PointerDown, Event::PointerUp]);
            frames(&mut ctx, &rest);
            let at = |ctx: &Context, i: usize| {
                let label = format!("Item {i}");
                ctx.access_nodes().iter().rfind(|n| n.role == Role::MenuItem && n.label == label).unwrap().rect
            };
            let (row, first) = (at(&ctx, want), at(&ctx, 0));
            assert!(row.min.y > 0.0 && row.max.y < 240.0, "{want}: {row:?}");
            // The wheel moves it from there, and it stays where the hand left it.
            frames(&mut ctx, &[Event::PointerMoved(row.center()), Event::Scroll(vec2(0.0, if want == 0 { -72.0 } else { 72.0 }))]);
            frames(&mut ctx, &rest);
            assert!((at(&ctx, 0).min.y - first.min.y).abs() > 40.0, "{want}: the list scrolls");
            frames(&mut ctx, &[Event::Key(Key::Escape)]);
            frames(&mut ctx, &rest);
        }
    }

    #[test]
    fn a_second_click_in_the_same_place_changes_nothing() {
        let names: Vec<String> = (0..40).map(|i| format!("Item {i}")).collect();
        for (count, want) in [(3, 0), (3, 2), (40, 1), (40, 20), (40, 39)] {
            let options: Vec<&str> = names.iter().take(count).map(String::as_str).collect();
            let (mut ctx, mut selected) = (Context::new(), want);
            ctx.set_accessibility(true);
            let button = crate::geometry::rect(100.0, 380.0, 180.0, 32.0);
            let mut frames = |ctx: &mut Context, events: &[Event]| {
                for ev in events {
                    ctx.begin_frame(vec2(400.0, 800.0), 1.0, ctx.time + 1.0 / 60.0, std::slice::from_ref(ev));
                    region(ctx, "page", button, |ui| {
                        ComboBox::new(&mut selected, &options).max_height(260.0).show(ui);
                    });
                    ctx.end_frame();
                }
                selected
            };
            let rest = vec![Event::Focus(true); 90];
            let click = [Event::PointerMoved(button.center()), Event::PointerDown, Event::PointerUp];
            frames(&mut ctx, &rest);
            frames(&mut ctx, &click);
            frames(&mut ctx, &rest);
            let rows: Vec<_> = ctx.access_nodes().iter().filter(|n| n.role == Role::MenuItem).map(|n| (n.label.clone(), n.rect)).collect();
            let row = rows.iter().find(|r| r.0 == options[want]).unwrap().1;
            assert!((row.center().y - button.min.y - ctx.theme.control_height * 0.5).abs() < 1.0, "{want} of {count}: {row:?}");
            assert_eq!(frames(&mut ctx, &click), want, "{want} of {count}");
            frames(&mut ctx, &rest);
            assert!(!ctx.access_nodes().iter().any(|n| n.role == Role::MenuItem), "and it closes");
        }
    }

    #[test]
    fn a_combo_box_and_its_menu_are_one_piece_of_glass() {
        let (mut ctx, mut selected) = (Context::new(), 0);
        let mut frame = |ctx: &mut Context, ev: &[Event]| {
            ctx.begin_frame(vec2(400.0, 400.0), 1.0, ctx.time + 1.0 / 120.0, ev);
            region(ctx, "page", crate::geometry::rect(0.0, 0.0, 400.0, 400.0), |ui| {
                ComboBox::new(&mut selected, &["One", "Two", "Three"]).show(ui);
            });
            ctx.end_frame();
            // What only blurs an overlay that forms is painted as glass too.
            let glass = ctx.paint.data.glasses.iter().filter(|g| g.inner_amount > 0.0);
            glass.map(|g| (ctx.paint.data.gshapes[g.shape_start as usize].half, g.opacity)).collect::<Vec<_>>()
        };
        let rest = frame(&mut ctx, &[]);
        assert_eq!(rest.len(), 1);
        let shut = rest[0].0;
        for ev in [Event::PointerMoved(vec2(60.0, 15.0)), Event::PointerDown, Event::PointerUp] {
            frame(&mut ctx, &[ev]);
        }
        let mut tallest: f32 = 0.0;
        for n in 0..240 {
            let press = if n == 120 { vec![Event::Key(Key::Escape)] } else { vec![] };
            let glass = frame(&mut ctx, &press);
            assert!(glass.len() == 1 && glass[0].1 > 0.99, "frame {n}: {glass:?}");
            tallest = tallest.max(glass[0].0[1] * 2.0);
        }
        assert!(tallest > 110.0, "it opens");
        assert_eq!(frame(&mut ctx, &[])[0].0, shut, "and is the same button again");
        assert!(!ctx.wants_repaint());
    }

    #[test]
    fn a_closing_combo_box_does_not_react() {
        for (escape, want) in [(false, 1), (true, 0)] {
            let (mut ctx, mut selected) = (Context::new(), 0);
            ctx.set_accessibility(true);
            let mut frame = |ctx: &mut Context, ev: &[Event]| {
                ctx.begin_frame(vec2(400.0, 400.0), 1.0, ctx.time + 1.0 / 60.0, ev);
                region(ctx, "page", crate::geometry::rect(0.0, 0.0, 400.0, 400.0), |ui| {
                    ComboBox::new(&mut selected, &["One", "Two"]).show(ui);
                });
                ctx.end_frame();
            };
            frame(&mut ctx, &[]);
            for ev in [Event::PointerMoved(vec2(60.0, 15.0)), Event::PointerDown, Event::PointerUp] {
                frame(&mut ctx, &[ev]);
            }
            for _ in 0..90 {
                frame(&mut ctx, &[]);
            }
            let two = ctx.access_nodes().iter().find(|n| n.label == "Two").unwrap().rect.center();
            frame(&mut ctx, &[Event::PointerMoved(two)]);
            if escape {
                frame(&mut ctx, &[Event::Key(Key::Escape)]);
            }
            for ev in [Event::PointerDown, Event::PointerUp] {
                frame(&mut ctx, &[ev]);
            }
            assert_eq!(selected, want, "escape: {escape}");
        }
    }
}
