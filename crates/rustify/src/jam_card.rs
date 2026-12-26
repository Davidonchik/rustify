use super::*;
use connect::jam::{is_link, leads_to, Jam};
use rust_glass::geometry::smoothstep;
use rustify_core::catalog::{ImageSet, ImageSource};

const SIDE: f32 = 16.;
const GAP: f32 = 12.;
const BUTTON: f32 = 38.;
const PERSON: f32 = 44.;
const FACE: f32 = 36.;
const FACE_GAP: f32 = 6.;
const FACE_LINES: usize = 2;
const KNOWN: usize = 12;
const INVITED: Duration = Duration::from_secs(3);
const CODE: f32 = 156.;
const CODE_CORNER: f32 = 14.;
const GATHERS: f32 = 1.3;
const SCATTERS: f32 = 1.9;

#[derive(Clone)]
struct Standing {
    link: String,
    a: Rect,
    clip: Rect,
    frame: u64,
    since: f64,
}
#[derive(Clone)]
struct Scattered {
    link: String,
    a: Rect,
    clip: Rect,
    at: f64,
}

fn code(link: &str) -> Option<(Vec<(i32, i32, i32)>, i32)> {
    let qr = qrcodegen::QrCode::encode_text(link, qrcodegen::QrCodeEcc::Medium).ok()?;
    let mut runs = vec![];
    for y in 0..qr.size() {
        let mut x = 0;
        while x < qr.size() {
            let from = x;
            while qr.get_module(x, y) {
                x += 1
            }
            if x > from {
                runs.push((from, y, x - from))
            }
            x += 1
        }
    }
    Some((runs, qr.size()))
}
fn from_zero(ctx: &mut Context, id: Id, tuning: Tuning) -> f32 {
    if ctx.try_get::<Spring>(id).is_none() {
        ctx.set(id, Spring::new(0.))
    }
    ctx.animate(id, 1., tuning)
}
fn picture(url: &Option<String>) -> ImageSet {
    ImageSet { sources: url.iter().map(|url| ImageSource { url: url.clone(), width: None, height: None }).collect() }
}
fn pick_friends(recent: &[JamFriend], known: &[JamFriend], here: &[connect::jam::JamMember]) -> Vec<JamFriend> {
    let mut picked: Vec<JamFriend> = vec![];
    for f in recent.iter().chain(known) {
        let same = |user: &str, name: &str| user == f.user || name == f.name;
        if !f.name.is_empty() && !f.user.is_empty() && !here.iter().any(|m| same(&m.user, &m.name)) && !picked.iter().any(|p| same(&p.user, &p.name)) {
            picked.push(f.clone())
        }
    }
    picked
}
fn faces_in(w: f32) -> usize {
    (((w + FACE_GAP) / (FACE + FACE_GAP)).floor() as usize).max(1)
}
fn face_places(w: f32, extra: &[f32]) -> Vec<(f32, f32)> {
    let taken: f32 = extra.iter().map(|x| FACE + x).sum();
    let gap = if extra.len() > 1 { FACE_GAP.min((w - taken) / (extra.len() - 1) as f32) } else { 0. };
    let mut at = 0.;
    extra
        .iter()
        .map(|x| {
            let place = (at, FACE + x);
            at += FACE + x + gap;
            place
        })
        .collect()
}
fn chance(x: i32, y: i32, n: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ n.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.
}
fn gathered(x: i32, y: i32, size: i32, t: f32) -> f32 {
    let far = (x + y) as f32 / (2 * size) as f32;
    let late = 0.3 * far + 0.25 * chance(x, y, 1);
    1. - (1. - ((t - late) / 0.7).clamp(0., 1.)).powi(3)
}
fn scattered(along: f32, down: f32, x: i32, y: i32, t: f32) -> f32 {
    let late = 0.6 * along + 0.1 * down + 0.15 * chance(x, y, 2);
    ((t - late) / (0.65 + 0.35 * chance(x, y, 3))).clamp(0., 1.)
}
fn code_grid(a: Rect, size: i32, ppp: f32) -> (Vec2, f32) {
    let one = (a.width() * ppp / (size + 8) as f32).floor().max(1.) / ppp;
    let at = a.center() - Vec2::splat(one * size as f32 * 0.5);
    (vec2((at.x * ppp).round() / ppp, (at.y * ppp).round() / ppp), one)
}
fn in_plate(a: Rect, p: Vec2) -> bool {
    let d = p - a.center();
    let x = (d.x.abs() - a.width() * 0.5 + CODE_CORNER).max(0.);
    let y = (d.y.abs() - a.height() * 0.5 + CODE_CORNER).max(0.);
    a.contains(p) && x * x + y * y <= CODE_CORNER * CODE_CORNER
}
fn draw_code(ui: &mut Ui, a: Rect, link: &str) {
    let id = ui.make_id("jam-code");
    let code = remember(ui.ctx, id, link.to_owned(), || code(link));
    let Some((runs, size)) = code.as_ref() else { return };
    let (now, frame) = (ui.ctx.time, ui.ctx.frame);
    let since = ui.ctx.try_get::<Standing>(id).filter(|s| s.link == link && s.frame + 1 >= frame).map_or(now, |s| s.since);
    ui.ctx.set(id, Standing { link: link.into(), a, clip: ui.clip, frame, since });
    let t = if ui.ctx.theme.reduce_motion { GATHERS } else { (now - since) as f32 };
    let (at, one) = code_grid(a, *size, ui.ctx.pixels_per_point);
    if t >= GATHERS {
        ui.painter().fill(a, CODE_CORNER, Color::white(1.));
        for (x, y, n) in runs {
            ui.painter().fill(rect(at.x + *x as f32 * one, at.y + *y as f32 * one, *n as f32 * one, one), 0., Color::black(1.))
        }
        return;
    }
    ui.ctx.request_repaint();
    let tone = accent_color();
    let mut paint = ui.painter();
    paint.fill(a, CODE_CORNER, Color::white(smoothstep(0., 0.5, t)));
    for (from, y, n) in runs {
        for x in *from..from + n {
            let p = gathered(x, *y, *size, t);
            if p <= 0. {
                continue;
            }
            let left = 1. - p;
            let (sin, cos) = (chance(x, *y, 4) * std::f32::consts::TAU + left * 1.6).sin_cos();
            let away = vec2(cos, sin) * (left * (30. + 90. * chance(x, *y, 5)));
            let dot = rect(at.x + x as f32 * one, at.y + *y as f32 * one, one, one).translate(away);
            let color = tone.lerp(Color::BLACK, smoothstep(0.7, 1., p)).fade((p * 2.5).min(1.));
            paint.turned(left * 3., |paint| paint.fill(dot, 0., color))
        }
    }
}
fn scatter_code(ui: &mut Ui, gone: bool) {
    let id = ui.make_id("jam-code");
    let (now, frame) = (ui.ctx.time, ui.ctx.frame);
    if !gone {
        ui.ctx.take::<Option<Scattered>>(id);
        return;
    }
    if let Some(s) = ui.ctx.try_get::<Standing>(id).filter(|s| s.frame + 1 == frame && !ui.ctx.theme.reduce_motion) {
        ui.ctx.set(id, Some(Scattered { link: s.link, a: s.a, clip: s.clip, at: now }))
    }
    let Some(s) = ui.ctx.try_get::<Option<Scattered>>(id).flatten() else { return };
    let t = (now - s.at) as f32;
    let code = remember(ui.ctx, id, s.link.clone(), || code(&s.link));
    let Some((runs, size)) = code.as_ref().as_ref().filter(|_| t < SCATTERS).map(|(runs, size)| (runs, *size)) else {
        ui.ctx.take::<Option<Scattered>>(id);
        return;
    };
    ui.ctx.request_repaint();
    let ppp = ui.ctx.pixels_per_point;
    let (at, one) = code_grid(s.a, size, ppp);
    let edge = ((at.x - s.a.left()).max(at.y - s.a.top()) / one).ceil() as i32;
    let wide = size + 2 * edge;
    let mut dark = vec![false; (size * size) as usize];
    for (x, y, n) in runs {
        dark[(y * size + x) as usize..(y * size + x + n) as usize].fill(true)
    }
    let to_left = s.a.center().x > ui.ctx.screen.center().x;
    let wind = if to_left { -1. } else { 1. };
    let layer = ui.ctx.layer(id.with("sand"), Order::Popover);
    let mut paint = ui.ctx.painter(layer, Rect::EVERYTHING);
    let (mut plate, mut dots, mut flying) = (vec![], vec![], vec![]);
    for y in -edge..size + edge {
        let (mut white, mut ink) = (None, None);
        for x in -edge..size + edge {
            let cell = rect(at.x + x as f32 * one, at.y + y as f32 * one, one, one).intersect(s.a);
            let seen = cell.is_positive() && in_plate(s.a, cell.center()) && s.clip.contains(cell.center());
            let black = (0..size).contains(&x) && (0..size).contains(&y) && dark[(y * size + x) as usize];
            let along = (x + edge) as f32 / wide as f32;
            let along = if to_left { along } else { 1. - along };
            let p = scattered(along, (y + edge) as f32 / wide as f32, x, y, t);
            let still = seen && p <= 0.;
            for (run, runs, rests) in [(&mut white, &mut plate, still), (&mut ink, &mut dots, still && black)] {
                match run {
                    Some(r) if rests => *r = Rect { max: cell.max, ..*r },
                    _ => runs.extend(std::mem::replace(run, rests.then_some(cell))),
                }
            }
            if seen && p > 0. && p < 1. {
                flying.push((cell, x, y, p, black))
            }
        }
        plate.extend(white);
        dots.extend(ink)
    }
    let seam = 1. / ppp;
    for r in plate {
        paint.fill(Rect { max: r.max + vec2(0., seam), ..r }.intersect(s.a), 0., Color::WHITE)
    }
    for r in dots {
        paint.fill(r, 0., Color::BLACK)
    }
    for (cell, x, y, p, black) in flying {
        let far = p.powf(1.7) * (150. + 230. * chance(x, y, 6));
        let sway = (p * 7. + y as f32 * 0.22 + chance(x, y, 7) * 2.).sin() * 16. * p;
        let rise = p * (34. - 95. * chance(x, y, 8));
        let z = 1. - 0.6 * p;
        let dot = cell.translate(vec2(wind * far, sway + rise)).scale_from_center(z, z);
        let color = if black { Color::BLACK } else { Color::WHITE }.fade((1. - p).powf(1.3));
        paint.turned(wind * p * (2. + 5. * chance(x, y, 9)), |paint| paint.fill(dot, 0., color))
    }
}

impl Desk {
    pub fn follow_link(&mut self, ctx: &mut Context, link: String) {
        if !is_link(&link) {
            self.v.menu = None;
            self.v.menu_exit = None;
            return self.open(ctx, &link);
        }
        if self.v.connect.jam.as_ref().is_some_and(|jam| leads_to(&link, jam)) {
            self.v.pane = Pane::Connect;
            return;
        }
        self.v.jam_peeked = false;
        self.popup(ctx, menus::Menu::JoinJam(link))
    }
    pub fn heeds(&self, call: &links::Call) -> bool {
        let known = self.extra.jam_people.iter().chain(self.v.jam_friends.iter().flatten()).any(|f| f.user == call.user);
        let here = self.v.connect.jam.as_ref().is_some_and(|jam| leads_to(&call.link, jam) || jam.members.iter().any(|m| m.user == call.user));
        (known || !call.is_request) && !here
    }
    pub fn accept_jam(&mut self, link: String) {
        if self.extra.no_connect {
            self.sync_devices(true)
        }
        self.v.jam_join = Some((link, Instant::now()));
        self.v.pane = Pane::Connect
    }
    fn remember_jam(&mut self) {
        let Some(jam) = &self.v.connect.jam else { return };
        let known = &self.extra.jam_people;
        let mut all: Vec<JamFriend> = jam
            .members
            .iter()
            .filter(|m| !m.is_self && !m.user.is_empty() && !m.name.is_empty())
            .map(|m| JamFriend { user: m.user.clone(), name: m.name.clone(), image: m.image.clone() })
            .collect();
        if all.iter().all(|f| known.contains(f)) {
            return;
        }
        all.extend(known.iter().filter(|k| !k.user.is_empty() && !jam.members.iter().any(|m| m.user == k.user)).cloned());
        all.truncate(KNOWN);
        self.extra.jam_people = all;
        self.save()
    }
    fn hand_out(&mut self, friend: JamFriend, jam: &Jam) {
        self.v.jam_sending = Some(friend.user.clone());
        self.jobs.invite_to_jam(friend, jam.link())
    }
    pub fn jam_invited(&mut self, ctx: &mut Context, friend: JamFriend, link: String, sent: bool) {
        self.v.jam_sending = None;
        if sent {
            ctx.toast(Some(Icon::Check), tf("Invitation sent to {name}.", &[("name", &friend.name)]));
            self.v.jam_invited = Some((friend.user, Instant::now()))
        } else {
            ctx.copy_text(link);
            ctx.toast(Some(Icon::Warning), tr("Couldn’t send the invitation. The link is copied instead."))
        }
        ctx.request_repaint()
    }
    fn invite_friend(&mut self, friend: JamFriend) {
        let just_sent = self.v.jam_invited.as_ref().is_some_and(|(user, at)| *user == friend.user && at.elapsed() < INVITED);
        if just_sent || self.v.jam_sending.is_some() || self.v.jam_waits.is_some() {
            return;
        }
        match self.v.connect.jam.clone() {
            Some(jam) => self.hand_out(friend, &jam),
            None => {
                self.connect.start_jam();
                self.v.jam_waits = Some((friend, Instant::now()))
            }
        }
    }
    fn find_friends(&mut self) {
        if self.v.jam_friends.is_some() || self.jobs.user.is_empty() {
            return;
        }
        let me = Route::User(format!("spotify:user:{}", self.jobs.user));
        self.ensure(&me);
        if let Some(Page::User(p)) = self.pages.get(&me).map(AsRef::as_ref) {
            let people = p.following_list.iter().chain(&p.followers_list);
            self.v.jam_friends = Some(
                people
                    .filter_map(|c| {
                        let id = c.uri.strip_prefix("spotify:user:")?;
                        Some(JamFriend { user: id.into(), name: c.title.clone(), image: c.art.pick(80) })
                    })
                    .collect(),
            )
        }
    }
    fn friends_height(friends: usize, w: f32) -> f32 {
        let lines = friends.div_ceil(faces_in(w)).min(FACE_LINES);
        if lines == 0 { 0. } else { 26. + lines as f32 * (FACE + 8.) }
    }
    fn friends_row(&mut self, ui: &mut Ui, a: Rect, friends: &[JamFriend], busy: bool) {
        text_snug(ui, sub(a, 0., 0., a.width(), 20.), tr("Invite friends"), 12.5, Weight::Semibold, muted_color());
        let mut chosen = None;
        for (n, line) in friends.chunks(faces_in(a.width())).take(FACE_LINES).enumerate() {
            let b = sub(a, 0., 26. + n as f32 * (FACE + 8.), a.width(), FACE);
            let room = b.width() - FACE - (line.len() - 1) as f32 * FACE * 0.55 - 18.;
            let ids: Vec<Id> = line.iter().map(|f| ui.make_id(("jam-friend", &f.user))).collect();
            let open: Vec<f32> = ids.iter().map(|id| ui.ctx.try_get::<Spring>(id.with("open")).map_or(0., |s| s.value.max(0.))).collect();
            let words: Vec<f32> = line.iter().map(|f| ui.ctx.measure(&f.name, 13.5, Weight::Semibold).x.min(room.max(0.)) + 18.).collect();
            let extra: Vec<f32> = open.iter().zip(&words).map(|(t, w)| t * w).collect();
            let places = face_places(b.width(), &extra);
            let mut order: Vec<usize> = (0..line.len()).collect();
            order.sort_by(|a, b| open[*a].total_cmp(&open[*b]));
            for i in order {
                let f = &line[i];
                let c = sub(b, places[i].0, 0., places[i].1, FACE);
                let (r, _) = hit(ui, ("jam-friend", &f.user), c, &f.name);
                let wide = r.hovered || r.held || ui.ctx.shows_focus(r.id);
                ui.ctx.animate_bool(ids[i].with("open"), wide, Tuning::new(0.36, 0.82));
                let press = ui.ctx.animate_bool(ids[i].with("press"), r.held, Tuning::PRESS);
                let born = from_zero(ui.ctx, ids[i].with("born"), Tuning::new(0.42 + 0.05 * i as f32, 0.72));
                let sent = self.v.jam_invited.as_ref().is_some_and(|(user, at)| *user == f.user && at.elapsed() < INVITED);
                let sent = ui.ctx.animate_bool(ids[i].with("sent"), sent, Tuning::BOUNCY);
                let k = born.max(0.) * (1. - 0.06 * press);
                let shape = c.scale_from_center(k, k);
                let t = open[i].min(1.);
                if t > 0.01 {
                    ui.painter().fill(shape, FACE * 0.5, accent_color().fade(t));
                }
                let face = Rect::from_center_size(vec2(c.left() + FACE * 0.5, c.center().y), Vec2::splat(FACE * k));
                self.cover(ui, face, &picture(&f.image), true, Icon::User);
                let waits = self.v.jam_waits.as_ref().is_some_and(|(w, _)| w.user == f.user);
                if waits || self.v.jam_sending.as_ref() == Some(&f.user) {
                    ui.painter().fill(face, face.width() * 0.5, Color::black(0.55));
                    spinner(ui, face.center(), 0.7)
                }
                if sent > 0.01 {
                    ui.painter().fill(face, face.width() * 0.5, accent_color().fade(sent.min(1.)));
                    ui.painter().icon(face.center(), 17. * sent, Icon::Check, ink_color())
                }
                if t > 0.05 {
                    let usual = ui.opacity;
                    ui.opacity *= smoothstep(0.35, 1., t);
                    text(ui, sub(c, FACE + 8., 0., (c.width() - FACE - 14.).max(0.), FACE), &f.name, 13.5, Weight::Semibold, ink_color());
                    ui.opacity = usual
                }
                if r.clicked() && !busy {
                    chosen = Some(f.clone())
                }
            }
        }
        if let Some(friend) = chosen {
            self.invite_friend(friend)
        }
        if let Some((_, at)) = &self.v.jam_invited {
            if at.elapsed() < INVITED {
                ui.ctx.request_repaint_after(INVITED - at.elapsed())
            } else {
                self.v.jam_invited = None
            }
        }
    }
    pub fn pump_jam(&mut self, ctx: &mut Context) {
        self.remember_jam();
        if let Some((friend, since)) = self.v.jam_waits.take() {
            match self.v.connect.jam.clone() {
                Some(jam) => self.hand_out(friend, &jam),
                None if since.elapsed() < Duration::from_secs(20) => self.v.jam_waits = Some((friend, since)),
                None => {}
            }
        }
        let ready = self.v.connect.enabled && self.v.connect.connected;
        if let Some(menus::Menu::JoinJam(link)) = &self.v.menu {
            if ready && !self.v.jam_peeked {
                self.connect.peek_jam(link);
                self.v.jam_peeked = true
            }
        }
        let Some((_, since)) = &self.v.jam_join else { return };
        if ready {
            if let Some((link, _)) = self.v.jam_join.take() {
                self.connect.join_jam(&link)
            }
        } else if since.elapsed() > Duration::from_secs(30) {
            self.v.jam_join = None;
            ctx.toast(Some(Icon::Warning), tr("Couldn't reach Spotify Connect. Check your connection."))
        }
    }
    pub fn jam_card(&mut self, ui: &mut Ui, snap: &connect::ConnectState) {
        scatter_code(ui, snap.jam.is_none());
        if snap.jam.is_none() && !snap.connected {
            return;
        }
        self.find_friends();
        let here = snap.jam.as_ref().map_or(&[][..], |jam| &jam.members);
        let known = self.v.jam_friends.as_deref().unwrap_or_default();
        let friends = pick_friends(&self.extra.jam_people, known, here);
        let id = ui.make_id("jam-in");
        let t = ui.ctx.animate_bool(id, snap.jam.is_some(), Tuning::new(0.5, 1.));
        let shown = smoothstep(0.25, 1., if snap.jam.is_some() { t } else { 1. - t });
        let usual = (ui.opacity, ui.clip);
        match &snap.jam {
            Some(jam) => self.jam_joined(ui, snap, jam, &friends, shown),
            None => self.jam_invite(ui, snap, &friends, shown),
        }
        (ui.opacity, ui.clip) = usual;
    }
    fn jam_plate(ui: &mut Ui, h: f32, shown: f32) -> Rect {
        let id = ui.make_id("jam-height");
        let h = ui.ctx.animate(id, h, Tuning::new(0.46, 0.9)).round();
        let a = row(ui, h);
        if css::apple() {
            apple_devices::plate(ui, a, 0.)
        } else {
            card(ui, "jam", a, 22., 0.)
        }
        ui.clip = ui.clip.intersect(a);
        ui.opacity *= shown;
        a.translate(vec2(0., ((1. - shown) * 16.).round()))
    }
    fn jam_words(ui: &mut Ui, a: Rect, title: &str, words: &std::rc::Rc<rust_glass::text::TextLayout>) -> f32 {
        text(ui, sub(a, SIDE, 12., a.width() - 2. * SIDE, 24.), title, 15.5, Weight::Semibold, text_color());
        ui.painter().text(vec2(a.left() + SIDE, a.top() + 38.), words, muted_color());
        38. + words.size.y + GAP
    }
    fn jam_invite(&mut self, ui: &mut Ui, snap: &connect::ConnectState, friends: &[JamFriend], shown: f32) {
        let style = TextStyle::new(13.).wrap(ui.available_width() - 2. * SIDE);
        let words = ui.layout_text(tr("Listen to the same music as your friends."), &style);
        let people = Self::friends_height(friends.len(), ui.available_width() - 2. * SIDE);
        let people = if people > 0. { people + 6. } else { 0. };
        let a = Self::jam_plate(ui, 38. + words.size.y + GAP + 2. * BUTTON + 10. + people + SIDE, shown);
        let y = Self::jam_words(ui, a, "Jam", &words);
        let w = a.width() - 2. * SIDE;
        let start = sub(a, SIDE, y, w, BUTTON);
        if snap.jam_busy {
            spinner(ui, start.center(), 1.)
        } else if button(ui, "jam-start", start, tr("Start a Jam"), None, 14., Tone::Main, true) {
            self.connect.start_jam()
        }
        let join = button_width(ui, tr("Join"), 13., 28., 0.).min(w * 0.5);
        let line = sub(a, SIDE, y + BUTTON + 10., w, BUTTON);
        let field = sub(line, 0., 0., w - join - 8., BUTTON);
        let theme = &mut ui.ctx.theme;
        let usual = (std::mem::replace(&mut theme.control_height, BUTTON), std::mem::replace(&mut theme.body_size, 14.));
        let typed = ui.in_rect("jam-link", field, |ui| ui.add(TextEdit::new(&mut self.v.jam_link).hint(tr("Paste a Jam link")).width(field.width())));
        (ui.ctx.theme.control_height, ui.ctx.theme.body_size) = usual;
        ui.ctx.access_label(typed.id, tr("Paste a Jam link"));
        self.v.editing |= typed.focused;
        if people > 0. {
            self.friends_row(ui, sub(line, 0., BUTTON + 14., w, people), friends, snap.jam_busy)
        }
        let pressed = button(ui, "jam-join", sub(line, w - join, 0., join, BUTTON), tr("Join"), None, 13., Tone::Main, false);
        if pressed && !snap.jam_busy {
            if is_link(&self.v.jam_link) {
                self.connect.join_jam(&std::mem::take(&mut self.v.jam_link))
            } else {
                ui.ctx.toast(Some(Icon::Info), tr("This is not a link to a Jam."))
            }
        }
    }
    fn jam_joined(&mut self, ui: &mut Ui, snap: &connect::ConnectState, jam: &Jam, friends: &[JamFriend], shown: f32) {
        let style = TextStyle::new(13.).wrap(ui.available_width() - 2. * SIDE);
        let words = ui.layout_text(tr("Friends can scan the code or open the link."), &style);
        let people = jam.members.len() as f32 * PERSON;
        let invite = Self::friends_height(friends.len(), ui.available_width() - 2. * SIDE);
        let a = Self::jam_plate(ui, 38. + words.size.y + GAP + CODE + GAP + BUTTON + 8. + people + invite + 8. + BUTTON + SIDE, shown);
        let title = match jam.host().filter(|h| !h.name.is_empty()) {
            Some(host) => tf("{name}’s Jam", &[("name", &host.name)]),
            None => "Jam".into(),
        };
        let mut y = Self::jam_words(ui, a, &title, &words);
        let w = a.width() - 2. * SIDE;
        let link = jam.link();
        draw_code(ui, sub(a, ((a.width() - CODE) * 0.5).round(), y, CODE, CODE), &link);
        y += CODE + GAP;
        if button(ui, "jam-copy", sub(a, SIDE, y, w, BUTTON), tr("Copy link"), Some(Icon::Copy), 14., Tone::Main, true) {
            ui.ctx.copy_text(link);
            ui.ctx.toast(Some(Icon::Copy), tr("Link copied"))
        }
        y += BUTTON + 8.;
        for person in &jam.members {
            let b = sub(a, SIDE, y, w, PERSON);
            y += PERSON;
            let id = ui.make_id(("jam-person", &jam.id, &person.id));
            let born = from_zero(ui.ctx, id, Tuning::BOUNCY).max(0.);
            let usual = ui.opacity;
            ui.opacity *= born.min(1.);
            let b = b.translate(vec2((1. - born) * 18., 0.));
            self.cover(ui, sub(b, 0., 6., 32., 32.).scale_from_center(born, born), &picture(&person.image), true, Icon::User);
            let name = if person.name.is_empty() { tr("You") } else { &person.name };
            let host = if person.is_host { tr("Host|Jam") } else { "" };
            let end = if host.is_empty() { 0. } else { ui.ctx.measure(host, 12.5, Weight::Medium).x.min(w * 0.4) + 8. };
            text(ui, sub(b, 42., 0., w - 42. - end, PERSON), name, 14., Weight::Semibold, if person.is_self { accent_color() } else { text_color() });
            if !host.is_empty() {
                right(ui, sub(b, w - end, 0., end, PERSON), host, 12.5, Weight::Medium, muted_color())
            }
            ui.opacity = usual
        }
        if invite > 0. {
            self.friends_row(ui, sub(a, SIDE, y + 4., w, invite), friends, snap.jam_busy);
            y += invite
        }
        y += 8.;
        let leave = sub(a, SIDE, y, w, BUTTON);
        if snap.jam_busy {
            spinner(ui, leave.center(), 1.)
        } else if button(ui, "jam-leave", leave, if jam.is_host { tr("End Jam") } else { tr("Leave Jam") }, None, 14., Tone::Danger, false) {
            self.connect.leave_jam()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_of_the_last_jams_come_first_and_only_once() {
        let friend = |id: &str| JamFriend { user: id.into(), name: id.to_uppercase(), image: None };
        let here = [connect::jam::JamMember { user: "b".into(), name: "B".into(), ..Default::default() }];
        let picked = pick_friends(&[friend("c"), friend("b")], &[friend("a"), friend("c"), JamFriend { name: "No user".into(), ..Default::default() }], &here);
        assert_eq!(picked, [friend("c"), friend("a")]);
    }

    #[test]
    fn a_face_stays_under_the_pointer_while_its_name_opens() {
        let w = 240.;
        let n = faces_in(w);
        for i in 0..n {
            let at = i as f32 * (FACE + FACE_GAP);
            for step in 0..=10 {
                let mut extra = vec![0.; n];
                extra[i] = 90. * step as f32 / 10.;
                let places = face_places(w, &extra);
                let (x, wide) = places[i];
                assert!(x <= at + 0.01 && x + wide >= at + FACE * 0.8, "{i} {step}: {x} {wide}");
                assert!(places.iter().all(|(x, wide)| x + wide <= w + 0.01));
            }
        }
    }

    #[test]
    fn every_grain_of_a_code_lands_and_every_one_flies_away() {
        for y in -6..46 {
            for x in -6..46 {
                let (along, down) = ((x + 6) as f32 / 52., (y + 6) as f32 / 52.);
                assert_eq!(scattered(along, down, x, y, 0.), 0.);
                assert_eq!(scattered(along, down, x, y, SCATTERS), 1.);
                if (0..40).contains(&x) && (0..40).contains(&y) {
                    assert_eq!(gathered(x, y, 40, 0.), 0.);
                    assert_eq!(gathered(x, y, 40, GATHERS), 1.)
                }
            }
        }
    }

    #[test]
    fn a_code_has_its_three_corners() {
        let (runs, size) = code("https://open.spotify.com/socialsession/abcDEF123").unwrap();
        for (x, y) in [(0, 0), (size - 7, 0), (0, size - 7)] {
            assert!(runs.contains(&(x, y, 7)), "{x} {y}");
        }
        assert!(runs.iter().all(|(x, y, n)| *n > 0 && x + n <= size && *y < size));
    }
}
