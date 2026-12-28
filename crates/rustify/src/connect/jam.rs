use super::*;

const SOCIAL: &str = "https://spclient.wg.spotify.com/social-connect/v2";
const EVERY: Duration = Duration::from_secs(10);
const EVERY_AS_GUEST: Duration = Duration::from_secs(3);
const QUEUE: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JamMember {
    pub id: String,
    pub user: String,
    pub name: String,
    pub image: Option<String>,
    pub is_host: bool,
    pub is_self: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jam {
    pub id: String,
    pub token: String,
    pub is_host: bool,
    pub paused: Option<bool>,
    pub members: Vec<JamMember>,
}

impl JamMember {
    pub fn key(&self) -> &str {
        if self.user.is_empty() { &self.id } else { &self.user }
    }
    fn is(&self, who: &str) -> bool {
        let who = who.strip_prefix("spotify:user:").unwrap_or(who);
        !who.is_empty() && (who == self.user || who == self.id)
    }
}

impl Jam {
    pub fn me(&self) -> Option<&JamMember> {
        self.members.iter().find(|m| m.is_self)
    }
    pub fn member(&self, key: &str) -> Option<&JamMember> {
        self.members.iter().find(|m| m.is(key))
    }
    pub fn link(&self) -> String {
        format!("https://open.spotify.com/socialsession/{}", self.token)
    }
    pub fn host(&self) -> Option<&JamMember> {
        self.members.iter().find(|m| m.is_host)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ask {
    Look,
    Start,
    Peek(String),
    Join(String),
    Leave,
    Tell(Value),
}

#[derive(Default)]
pub(super) struct Guest {
    song: String,
    finished: u64,
    told: Vec<(String, Instant)>,
    skipped: Option<Instant>,
    follows: String,
    chosen: Option<Instant>,
    wants: Option<(String, Instant)>,
    held: Option<Value>,
    jam_paused: Option<bool>,
}

#[derive(Default)]
pub(super) struct Host {
    on: Option<bool>,
    since: Option<Instant>,
    told: Vec<(bool, Instant)>,
}

impl Host {
    const SETTLE: Duration = Duration::from_millis(250);
    const ECHO: Duration = Duration::from_secs(5);

    pub fn observe(&mut self, s: &PlayerState, has_guests: bool, now: Instant) -> Option<Value> {
        let on = s.is_on();
        if !has_guests || self.on.is_none() || self.on == Some(on) {
            self.on = Some(on);
            self.since = None;
            return None;
        }
        if now.saturating_duration_since(*self.since.get_or_insert(now)) < Self::SETTLE || !s.now_playing.as_ref().is_some_and(|t| state::item(&t.uri)) {
            return None;
        }
        self.on = Some(on);
        self.since = None;
        self.told.push((on, now));
        Some(json!({"endpoint": if on { "resume" } else { "pause" }}))
    }

    pub fn is_echo(&mut self, endpoint: &str, now: Instant) -> bool {
        self.told.retain(|(_, at)| now.saturating_duration_since(*at) < Self::ECHO);
        let on = match endpoint {
            "resume" => true,
            "pause" => false,
            _ => return false,
        };
        match self.told.iter().position(|(told, _)| *told == on) {
            Some(i) => {
                self.told.remove(i);
                true
            }
            None => false,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Order {
    Obey,
    Wait,
    Already,
}

impl Guest {
    const SETTLE: Duration = Duration::from_millis(250);
    const TOLD: Duration = Duration::from_secs(15);
    const SKIPPED: Duration = Duration::from_secs(3);
    const PATIENCE: Duration = Duration::from_secs(5);

    pub fn told(&mut self, song: &str, now: Instant) {
        self.chosen = None;
        if song.is_empty() {
            self.skipped = Some(now)
        } else {
            self.follows = song.into();
            self.told.push((song.into(), now))
        }
    }

    pub fn follows(&self, s: &PlayerState) -> bool {
        !self.follows.is_empty() && s.now_playing.as_ref().is_some_and(|t| t.uri == self.follows)
    }

    pub fn turned(&mut self, paused: Option<bool>) -> Option<bool> {
        let before = std::mem::replace(&mut self.jam_paused, paused);
        paused.filter(|paused| before.is_some_and(|before| before != *paused))
    }

    pub fn has(&self, song: &str, s: &PlayerState) -> bool {
        self.chosen.is_none() && self.wants.is_none() && song == self.follows && self.follows(s) && (s.is_playing() || s.paused)
    }

    pub fn weigh(&mut self, song: &str, command: &Value) -> Order {
        let wanted = match (&self.chosen, &self.wants) {
            (Some(_), _) => &self.song,
            (None, Some((song, _))) => song,
            (None, None) => return Order::Obey,
        };
        if song == wanted {
            self.follows = song.into();
            self.chosen = None;
            self.wants = None;
            self.held = None;
            Order::Already
        } else {
            self.held = Some(command.clone());
            Order::Wait
        }
    }

    pub fn overdue(&mut self, now: Instant) -> Option<Value> {
        self.wants.take_if(|(_, at)| now.saturating_duration_since(*at) >= Self::PATIENCE)?;
        self.held.take()
    }

    fn from_jam(&mut self, song: &str, now: Instant) -> bool {
        self.told.retain(|(_, at)| now.saturating_duration_since(*at) < Self::TOLD);
        match self.told.iter().rposition(|(told, _)| told == song) {
            Some(i) => {
                self.told.drain(..=i);
                true
            }
            None => false,
        }
    }

    pub fn observe(&mut self, s: &PlayerState, guest: bool, queue: &[Track], now: Instant) -> Option<Value> {
        let song = s.now_playing.as_ref().map_or("", |t| t.uri.as_str());
        let told = self.from_jam(song, now);
        if song != self.song {
            let skipped = self.skipped.take().is_some_and(|at| now.saturating_duration_since(at) < Self::SKIPPED);
            if skipped {
                self.follows = song.into()
            }
            self.chosen = (guest && !told && !skipped && self.finished == s.finished_serial).then_some(now);
            self.song = song.into();
            self.finished = s.finished_serial
        } else if s.is_playing() {
            self.finished = s.finished_serial
        }
        if !guest {
            self.chosen = None;
            self.wants = None;
            self.held = None
        }
        if !(s.is_playing() || s.audio_loading) || !state::item(song) {
            return None;
        }
        self.chosen.take_if(|at| now.saturating_duration_since(*at) >= Self::SETTLE)?;
        self.wants = Some((song.into(), now));
        self.follows = song.into();
        if queue.iter().any(|t| t.uri == song) {
            return Some(json!({"endpoint": "skip_next", "track": {"uri": song}}));
        }
        Some(play(s, song))
    }
}

#[derive(Default)]
pub(super) struct Shared {
    mine: Option<Vec<Track>>,
    given: Option<Arc<Vec<Track>>>,
}

impl Shared {
    pub fn forget(&mut self) {
        self.given = None
    }

    pub fn observe(&mut self, s: &PlayerState, queue: Option<&Arc<Vec<Track>>>) -> Option<Vec<Track>> {
        let Some(queue) = queue else {
            self.given = None;
            return self.mine.take();
        };
        if self.given.as_ref().is_some_and(|given| Arc::ptr_eq(given, queue)) {
            return None;
        }
        self.given = Some(queue.clone());
        if self.mine.is_none() {
            let own = s.upcoming.iter().filter(|u| matches!(u.source, rustify_player::UpcomingSource::UserQueue(_)));
            self.mine = Some(own.map(|u| u.track.clone()).collect())
        }
        let plays = |t: &Track| s.now_playing.as_ref().is_some_and(|now| now.uri == t.uri);
        let from = usize::from(queue.first().is_some_and(plays));
        Some(queue[from..].to_vec())
    }
}

pub(super) fn refill(player: &Player, songs: Vec<Track>) {
    player.send(PlayerCommand::ClearQueue);
    for song in songs {
        player.add_to_queue(song)
    }
}

pub(super) fn sender(body: &Value, jam: &Jam, own_device: bool) -> String {
    fn named<'a>(v: &Value, jam: &'a Jam) -> Option<&'a JamMember> {
        match v {
            Value::String(s) => jam.member(s),
            Value::Array(all) => all.iter().find_map(|v| named(v, jam)),
            Value::Object(all) => all.values().find_map(|v| named(v, jam)),
            _ => None,
        }
    }
    let mut guests = jam.members.iter().filter(|m| !m.is_self);
    let who = if own_device {
        jam.me()
    } else {
        named(body, jam).or_else(|| guests.next().filter(|_| guests.next().is_none()))
    };
    who.map_or(String::new(), |m| m.key().into())
}

#[derive(Debug, Default, PartialEq)]
struct Queued {
    uri: String,
    by: Option<String>,
}

fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![number << 3 | 2];
    let mut n = bytes.len();
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7
    }
    out.push(n as u8);
    out.extend_from_slice(bytes);
    out
}

fn queue_request(jam: &Jam) -> Vec<u8> {
    let list = field(1, format!("spotify:list:jam-list:{}", jam.id).as_bytes());
    let mut one = field(1, &list);
    one.extend(field(2, &field(4, &[8, 1])));
    field(1, &one)
}

fn number(bytes: &mut &[u8]) -> Option<u64> {
    let mut n = 0;
    for shift in (0..64).step_by(7) {
        let (first, rest) = bytes.split_first()?;
        *bytes = rest;
        n |= u64::from(first & 0x7f) << shift;
        if first & 0x80 == 0 {
            return Some(n);
        }
    }
    None
}

fn parts(mut bytes: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut out = vec![];
    while !bytes.is_empty() {
        let tag = number(&mut bytes)?;
        let skip = match tag & 7 {
            0 => {
                number(&mut bytes)?;
                continue;
            }
            1 => 8,
            2 => number(&mut bytes)? as usize,
            5 => 4,
            _ => return None,
        };
        if tag >> 3 == 0 || skip > bytes.len() {
            return None;
        }
        let (part, rest) = bytes.split_at(skip);
        if tag & 7 == 2 {
            out.push((tag >> 3, part))
        }
        bytes = rest
    }
    Some(out)
}

fn adder(bytes: &[u8], jam: &Jam, deep: usize) -> Option<String> {
    if let Some(member) = std::str::from_utf8(bytes).ok().and_then(|s| jam.member(s)) {
        return Some(member.key().into());
    }
    if deep == 0 {
        return None;
    }
    parts(bytes)?.iter().find_map(|(_, part)| adder(part, jam, deep - 1))
}

fn read_queue(bytes: &[u8], jam: &Jam, deep: usize, out: &mut Vec<Queued>) {
    let Some(parts) = parts(bytes) else { return };
    let words: Vec<&str> = parts.iter().map(|(_, part)| std::str::from_utf8(part).unwrap_or_default()).collect();
    if let Some(at) = words.iter().position(|w| state::item(w)) {
        let is_mark = parts[at].0 == 2 && parts.iter().any(|(n, _)| *n == 1);
        if !is_mark {
            out.push(Queued { uri: words[at].into(), by: adder(bytes, jam, 5) })
        }
        return;
    }
    if deep > 0 {
        for (_, part) in parts {
            read_queue(part, jam, deep - 1, out)
        }
    }
}

fn play(s: &PlayerState, song: &str) -> Value {
    let shared = ["spotify:album:", "spotify:playlist:", "spotify:artist:", "spotify:show:"];
    let context = if shared.iter().any(|kind| s.context_uri.starts_with(kind)) && !s.suggested.contains(song) {
        s.context_uri.as_str()
    } else {
        song
    };
    json!({
        "endpoint": "play",
        "context": {"uri": context, "url": format!("context://{context}")},
        "options": {"skip_to": {"track_uri": song}, "seek_to": s.position_ms, "initially_paused": false},
    })
}

fn safe(s: &str) -> Option<&str> {
    (!s.is_empty() && s.len() <= 128 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))).then_some(s)
}

fn host_name(v: &Value) -> Option<String> {
    let mut v = v.clone();
    for key in ["session_id", "join_session_token"] {
        v[key] = json!("x");
    }
    parse(&v)?.host().map(|h| h.name.clone()).filter(|name| !name.is_empty())
}

pub(super) fn parse(v: &Value) -> Option<Jam> {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_owned();
    let owner = text(&v["session_owner_id"]);
    let mut members: Vec<_> = v["session_members"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let id = text(&m["id"]);
            let name = [&m["display_name"], &m["username"]].into_iter().map(text).find(|s| !s.is_empty());
            JamMember {
                user: text(&m["username"]),
                name: name.unwrap_or_default(),
                image: m["image_url"].as_str().filter(|u| u.starts_with("https://")).map(str::to_owned),
                is_host: !id.is_empty() && id == owner,
                is_self: m["is_current_user"].as_bool().unwrap_or(false),
                id,
            }
        })
        .collect();
    members.sort_by_key(|m| !m.is_host);
    Some(Jam {
        id: safe(v["session_id"].as_str()?)?.into(),
        token: safe(v["join_session_token"].as_str()?)?.into(),
        is_host: v["is_session_owner"].as_bool().unwrap_or_else(|| members.iter().any(|m| m.is_host && m.is_self)),
        paused: v["is_jam_paused"].as_bool().or_else(|| v["isJamPaused"].as_bool()),
        members,
    })
}

fn token_in(s: &str) -> Option<&str> {
    s.match_indices("socialsession").find_map(|(at, word)| {
        let rest = &s[at + word.len()..];
        let rest = ["/", ":", "%2F", "%2f", "%3A", "%3a"].iter().find_map(|sign| rest.strip_prefix(sign))?;
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').unwrap_or(rest.len());
        safe(&rest[..end])
    })
}

#[derive(Debug, PartialEq)]
enum Invite {
    Token(String),
    Short(reqwest::Url),
}

fn invite(link: &str) -> Option<Invite> {
    let link = link.trim();
    if link.starts_with("spotify:socialsession:") {
        return Some(Invite::Token(token_in(link)?.into()));
    }
    let url = if link.contains("://") { link.to_owned() } else { format!("https://{link}") };
    let url = reqwest::Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    match url.host_str()? {
        "open.spotify.com" => Some(Invite::Token(token_in(url.path())?.into())),
        "spotify.link" => {
            let code = safe(url.path().trim_matches('/'))?;
            Some(Invite::Short(reqwest::Url::parse(&format!("https://spotify.link/{code}")).ok()?))
        }
        _ => None,
    }
}
pub fn is_link(link: &str) -> bool {
    invite(link).is_some()
}
pub fn leads_to(link: &str, jam: &Jam) -> bool {
    matches!(invite(link), Some(Invite::Token(token)) if token == jam.token)
}

fn spotify_link(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && matches!(url.host_str(), Some("spotify.link" | "spotify.app.link" | "open.spotify.com"))
}

async fn follow(url: reqwest::Url) -> Result<String> {
    const LIMIT: usize = 1024 * 1024;
    const NO_JAM: &str = "This is not a link to a Jam.";
    let http = rustify_core::proxy::client_builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::custom(|next| {
            if next.previous().len() < 5 && spotify_link(next.url()) { next.follow() } else { next.stop() }
        }))
        .build()
        .map_err(|_| "HTTP unavailable")?;
    let mut page = http.get(url).send().await.map_err(|_| "Connect unavailable")?;
    if let Some(token) = token_in(page.url().as_str()) {
        return Ok(token.into());
    }
    if let Some(token) = page.headers().get("location").and_then(|l| l.to_str().ok()).and_then(token_in) {
        return Ok(token.into());
    }
    let mut body = Vec::new();
    while let Some(part) = page.chunk().await.map_err(|_| "Incomplete response")? {
        body.extend_from_slice(&part);
        if body.len() > LIMIT {
            break;
        }
    }
    token_in(&String::from_utf8_lossy(&body)).map(str::to_owned).ok_or(NO_JAM)
}

impl Client {
    async fn social(&self, method: reqwest::Method, path: &str) -> Result<(u16, Value)> {
        self.social_with(method, path, &json!({})).await
    }

    async fn social_with(&self, method: reqwest::Method, path: &str, body: &Value) -> Result<(u16, Value)> {
        let token = self.session.token().await.map_err(|_| "Sign in again")?;
        let mut request = self
            .http
            .request(method.clone(), format!("{SOCIAL}/{path}"))
            .bearer_auth(&token)
            .header("X-Spotify-Connection-Id", &self.connection)
            .header("Accept", "application/json");
        if method == reqwest::Method::POST {
            request = request.json(body);
        }
        let resp = request.send().await.map_err(|e| if e.is_timeout() { "Connect request timed out" } else { "Connect unavailable" })?;
        let status = resp.status().as_u16();
        if !matches!(status, 200..=299 | 404) {
            diagnostic("Jam HTTP", status as u64);
        }
        match status {
            401 => {
                let _ = self.session.refresh_after_unauthorized(&token).await;
                Err("Refreshing session")
            }
            429 => Err("Rate limited"),
            500.. => Err("Connect request failed"),
            _ => Ok((status, resp.json().await.unwrap_or_default())),
        }
    }

    async fn jam(&self) -> Result<Option<Jam>> {
        match self.social(reqwest::Method::GET, &format!("sessions/current?local_device_id={}", self.id)).await? {
            (200..=299, v) => Ok(parse(&v)),
            (404, _) => Ok(None),
            _ => Err("Connect request failed"),
        }
    }

    async fn start_jam(&self) -> Result<Option<Jam>> {
        let path = format!("sessions/current_or_new?activate=true&local_device_id={}&type=REMOTE", self.id);
        match self.social(reqwest::Method::GET, &path).await? {
            (200..=299, v) => parse(&v).map(Some).ok_or("Connect request failed"),
            _ => Err("Spotify didn’t let you start a Jam."),
        }
    }

    async fn token(link: &str) -> Result<String> {
        match invite(link).ok_or("This is not a link to a Jam.")? {
            Invite::Token(token) => Ok(token),
            Invite::Short(url) => follow(url).await,
        }
    }

    async fn peek_jam(&self, link: &str) -> Result<Option<String>> {
        let token = Self::token(link).await?;
        match self.social(reqwest::Method::GET, &format!("sessions/info/{token}")).await? {
            (200..=299, v) => Ok(host_name(&v)),
            _ => Ok(None),
        }
    }

    async fn join_jam(&self, link: &str) -> Result<Option<Jam>> {
        let token = Self::token(link).await?;
        let path = format!(
            "sessions/join/{token}?playback_control=listen_and_control&join_type=deeplinking&join_attempt_id={}&local_device_id={}",
            Uuid::new_v4(),
            self.id
        );
        match self.social(reqwest::Method::POST, &path).await? {
            (200..=299, v) => match parse(&v) {
                Some(jam) => Ok(Some(jam)),
                None => self.jam().await,
            },
            (404 | 410, _) => Err("This Jam has ended."),
            _ => Err("Spotify didn’t let you into this Jam."),
        }
    }

    async fn leave_jam(&self, jam: &Jam) -> Result<Option<Jam>> {
        let answer = if jam.is_host {
            self.social(reqwest::Method::DELETE, &format!("sessions/{}", jam.id)).await?
        } else {
            self.social(reqwest::Method::POST, &format!("sessions/{}/leave", jam.id)).await?
        };
        if matches!(answer.0, 200..=299 | 404) { Ok(None) } else { Err("Connect request failed") }
    }

    async fn jam_queue(&self, jam: &Jam) -> Result<Vec<Queued>> {
        const LISTS: &str = "https://spclient.wg.spotify.com/playlist/spotify.list.v1.ListReadService/GetLists";
        let token = self.session.token().await.map_err(|_| "Sign in again")?;
        let request = self.http.post(LISTS).bearer_auth(&token).header("Content-Type", "application/x-protobuf").header("Accept", "application/x-protobuf");
        let resp = request.body(queue_request(jam)).send().await.map_err(|_| "Connect unavailable")?;
        if !resp.status().is_success() {
            diagnostic("Jam queue HTTP", resp.status().as_u16() as u64);
            return Err("Connect request failed");
        }
        let bytes = resp.bytes().await.map_err(|_| "Incomplete response")?;
        let mut songs = vec![];
        read_queue(&bytes, jam, 8, &mut songs);
        songs.truncate(QUEUE);
        Ok(songs)
    }

    async fn tell_jam(&self, jam: &Jam, command: &Value) -> Result<()> {
        let path = format!("sessions/{}/commands/from/{}", jam.id, self.id);
        let (status, answer) = self.social_with(reqwest::Method::POST, &path, &json!({"command": command})).await?;
        if matches!(status, 200..=299) && answer["status"] != "DEVICE_NOT_FOUND" {
            diagnostic(&format!("Sent to the Jam: {}", command["endpoint"].as_str().unwrap_or_default()), status as u64);
            return Ok(());
        }
        let sent = self.send_command(&format!("social-connect-{}", jam.id), command).await;
        diagnostic(if sent.is_ok() { "Sent to the device of the Jam" } else { "Refused by the Jam" }, status as u64);
        sent
    }
}

pub(super) fn is_jam_device(id: &str) -> bool {
    id.starts_with("social-connect-")
}

pub(super) fn is_news(uri: &str) -> bool {
    uri.starts_with("hm://social-connect/") || uri.starts_with("social-connect/")
}

async fn songs(jobs: &Jobs, uris: &[String]) -> Vec<Track> {
    let known = |uri: &String| jobs.tracks.lock().ok().and_then(|all| all.get(uri).cloned());
    let missing: Vec<String> = uris.iter().filter(|uri| known(uri).is_none()).cloned().collect();
    let loaded = if missing.is_empty() { vec![] } else { rustify_core::catalog::load_tracks(&jobs.api, &missing).await };
    if let Ok(mut all) = jobs.tracks.lock() {
        all.extend(loaded.iter().map(|t| (t.uri.clone(), t.clone())))
    }
    uris.iter().filter_map(|uri| loaded.iter().find(|t| t.uri == *uri).cloned().or_else(|| known(uri))).filter(Track::is_playable).collect()
}

#[derive(Default)]
struct Watched {
    jam: String,
    seen: bool,
    failed: u32,
    rounds: u32,
}

impl Watched {
    async fn look(&mut self, client: &Client, view: &watch::Sender<ConnectState>, jobs: &Jobs) {
        let Some(jam) = view.borrow().jam.clone().filter(|jam| !jam.is_host) else { return };
        if self.jam != jam.id {
            *self = Self { jam: jam.id.clone(), ..Default::default() }
        }
        self.rounds += 1;
        if self.failed > 2 && self.rounds % 10 != 0 {
            return;
        }
        let queue = match client.jam_queue(&jam).await {
            Ok(queue) => queue,
            Err(_) => {
                self.failed += 1;
                return;
            }
        };
        self.failed = 0;
        if queue.is_empty() && !self.seen {
            return;
        }
        if !std::mem::replace(&mut self.seen, true) {
            diagnostic("Songs in the queue of the Jam", queue.len() as u64);
            diagnostic("Songs with who added them", queue.iter().filter(|q| q.by.is_some()).count() as u64)
        }
        let uris: Vec<String> = queue.iter().map(|q| q.uri.clone()).collect();
        let same = view.borrow().jam_queue.as_ref().is_some_and(|old| old.iter().map(|t| &t.uri).eq(&uris));
        let tracks = if same { None } else { Some(songs(jobs, &uris).await) };
        let added: Vec<(String, String)> = queue.into_iter().filter_map(|q| Some((q.uri, q.by?))).collect();
        let news = added.iter().any(|(uri, by)| view.borrow().jam_added.get(uri) != Some(by));
        if tracks.is_none() && !news {
            return;
        }
        view.send_modify(|s| {
            if s.jam.as_ref().is_some_and(|now| now.id == jam.id) {
                s.jam_added.extend(added);
                if let Some(tracks) = tracks {
                    s.jam_queue = Some(Arc::new(tracks))
                }
            }
        })
    }
}

async fn tell(client: &Client, view: &watch::Sender<ConnectState>, jobs: &Jobs, jam: &Jam, command: &Value) {
    let mut done = client.tell_jam(jam, command).await;
    let adds = matches!(command["endpoint"].as_str(), Some("add_to_queue" | "play_as_next_in_queue"));
    if done.is_err() && command["endpoint"] == "play_as_next_in_queue" {
        done = client.tell_jam(jam, &json!({"endpoint": "add_to_queue", "track": command["track"]})).await
    }
    match done {
        Err(e) if !jam.is_host => set_error(view, e),
        Ok(()) if adds => {
            let uri = command["track"]["uri"].as_str().unwrap_or_default().to_owned();
            let track = songs(jobs, std::slice::from_ref(&uri)).await.pop();
            view.send_modify(|s| {
                if !s.jam.as_ref().is_some_and(|now| now.id == jam.id) {
                    return;
                }
                if let Some(me) = jam.me() {
                    s.jam_added.insert(uri, me.key().into());
                }
                if let Some(track) = track {
                    let mut queue = s.jam_queue.as_ref().map_or(vec![], |q| q.to_vec());
                    let at = if command["endpoint"] == "add_to_queue" { queue.iter().rposition(|t| s.jam_added.contains_key(&t.uri)).map_or(0, |i| i + 1) } else { 0 };
                    queue.insert(at, track);
                    s.jam_queue = Some(Arc::new(queue))
                }
            })
        }
        _ => {}
    }
}

pub(super) async fn work(client: Client, view: watch::Sender<ConnectState>, jobs: Jobs, asked: tokio::sync::mpsc::UnboundedReceiver<Ask>) {
    let queue = async {
        let mut watched = Watched::default();
        loop {
            watched.look(&client, &view, &jobs).await;
            tokio::time::sleep(EVERY_AS_GUEST).await
        }
    };
    tokio::select! {
        _ = answer(&client, &view, &jobs, asked) => {}
        () = queue => {}
    }
}

async fn answer(client: &Client, view: &watch::Sender<ConnectState>, jobs: &Jobs, mut asked: tokio::sync::mpsc::UnboundedReceiver<Ask>) {
    loop {
        let every = view.borrow().jam.as_ref().map(|jam| if jam.is_host { EVERY } else { EVERY_AS_GUEST });
        let ask = tokio::select! {
            ask = asked.recv() => match ask {
                Some(ask) => ask,
                None => return,
            },
            _ = tokio::time::sleep(every.unwrap_or(EVERY)), if every.is_some() => Ask::Look,
        };
        if let Ask::Peek(link) = &ask {
            let host = tokio::time::timeout(Duration::from_secs(5), client.peek_jam(link)).await;
            let host = host.ok().and_then(Result::ok).flatten();
            view.send_modify(|s| s.jam_offer = host.map(|host| (link.clone(), host)));
            continue;
        }
        let before = view.borrow().jam.clone();
        if let Ask::Tell(command) = &ask {
            if let Some(jam) = &before {
                tell(client, view, jobs, jam, command).await
            }
            continue;
        }
        let quiet = ask == Ask::Look;
        if !quiet {
            view.send_modify(|s| s.jam_busy = true)
        }
        let answer = match (&ask, &before) {
            (Ask::Look | Ask::Peek(_), _) => client.jam().await,
            (Ask::Start, _) => client.start_jam().await,
            (Ask::Join(link), _) => client.join_jam(link).await,
            (Ask::Leave, Some(jam)) => client.leave_jam(jam).await,
            (Ask::Leave, None) | (Ask::Tell(_), _) => Ok(None),
        };
        if !view.borrow().enabled {
            view.send_modify(|s| s.jam_busy = false);
            continue;
        }
        let ended = quiet && before.is_some() && matches!(answer, Ok(None));
        match answer {
            Ok(jam) => {
                if quiet && jam == before {
                    continue;
                }
                let paused = |jam: &Option<Jam>| jam.as_ref().and_then(|jam| jam.paused);
                if paused(&jam) != paused(&before) {
                    diagnostic("The Jam is paused", paused(&jam).map_or(2, u64::from))
                }
                view.send_modify(|s| {
                    if s.jam.as_ref().map(|jam| &jam.id) != jam.as_ref().map(|jam| &jam.id) {
                        s.jam_queue = None;
                        s.jam_added.clear()
                    }
                    s.jam = jam;
                    s.jam_busy = false
                });
                if ended {
                    set_error(view, "This Jam has ended.")
                }
            }
            Err(e) if quiet => diagnostic(e, 0),
            Err(e) => {
                view.send_modify(|s| s.jam_busy = false);
                set_error(view, e)
            }
        }
    }
}

impl Receiver {
    fn ask_jam(&self, ask: Ask) {
        let _ = self.commands.send(Request::Jam(ask));
    }
    pub fn start_jam(&self) {
        self.ask_jam(Ask::Start)
    }
    pub fn join_jam(&self, link: &str) {
        self.ask_jam(Ask::Join(link.into()))
    }
    pub fn peek_jam(&self, link: &str) {
        self.ask_jam(Ask::Peek(link.into()))
    }
    pub fn leave_jam(&self) {
        self.ask_jam(Ask::Leave)
    }
    pub fn queue_in_jam(&self, uri: &str, next: bool) {
        let endpoint = if next { "play_as_next_in_queue" } else { "add_to_queue" };
        self.ask_jam(Ask::Tell(json!({"endpoint": endpoint, "track": {"uri": uri}})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_becomes_a_jam_with_its_host_first() {
        let v = json!({
            "session_id": "00ff", "join_session_token": "Tok-en_1", "session_owner_id": "b", "is_session_owner": false, "is_jam_paused": true,
            "session_members": [
                {"id": "a", "display_name": "Ann", "is_current_user": true, "image_url": "http://plain.example/a"},
                {"id": "b", "display_name": " ", "username": "ben", "image_url": "https://i.scdn.co/image/b"},
            ],
        });
        let jam = parse(&v).unwrap();
        assert_eq!(jam.link(), "https://open.spotify.com/socialsession/Tok-en_1");
        assert!(!jam.is_host && jam.paused == Some(true));
        assert_eq!(jam.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["ben", "Ann"]);
        assert_eq!(jam.host().map(|m| (m.id.as_str(), m.user.as_str())), Some(("b", "ben")));
        assert!(jam.members[1].is_self && jam.members[1].image.is_none() && jam.members[0].image.is_some());
    }

    const ONE: &str = "spotify:track:3zOYmiNOuyDL0ClxJcEJ0T";
    const TWO: &str = "spotify:track:4zOYmiNOuyDL0ClxJcEJ0T";
    const ALBUM: &str = "spotify:album:3zOYmiNOuyDL0ClxJcEJ0T";

    fn plays(uri: &str, generation: u64, finished: u64) -> PlayerState {
        PlayerState {
            now_playing: Some(Track { uri: uri.into(), ..Default::default() }),
            context_uri: ALBUM.into(),
            playing: true,
            playback_generation: generation,
            finished_serial: finished,
            ..Default::default()
        }
    }

    fn steps() -> impl Fn(u64) -> Instant {
        let at = Instant::now();
        move |ms| at + Duration::from_millis(ms)
    }

    #[test]
    fn a_guest_tells_the_jam_which_song_they_chose() {
        let ms = steps();
        let mut g = Guest::default();
        assert_eq!(g.observe(&plays(ONE, 1, 0), false, &[], ms(0)), None);
        assert_eq!(g.observe(&plays(TWO, 2, 0), true, &[], ms(250)), None);
        let told = g.observe(&plays(TWO, 2, 0), true, &[], ms(500)).unwrap();
        assert_eq!(told["endpoint"], "play");
        assert_eq!(told["context"]["uri"], ALBUM);
        assert_eq!(told["options"]["skip_to"]["track_uri"], TWO);
        assert_eq!(g.observe(&plays(TWO, 2, 0), true, &[], ms(1000)), None);

        let mut own = plays(ONE, 3, 0);
        own.context_uri = "spotify:collection:tracks".into();
        g.observe(&own, true, &[], ms(2000));
        assert_eq!(g.observe(&own, true, &[], ms(2500)).unwrap()["context"]["uri"], ONE);
    }

    #[test]
    fn a_guest_sends_only_the_last_of_quick_skips() {
        let ms = steps();
        let mut g = Guest::default();
        g.told(ONE, ms(0));
        g.observe(&plays(ONE, 2, 0), true, &[], ms(100));
        assert_eq!(g.observe(&plays(TWO, 3, 0), true, &[], ms(300)), None);
        assert_eq!(g.observe(&plays(ONE, 4, 0), true, &[], ms(500)), None);
        assert_eq!(g.observe(&plays(ONE, 4, 0), true, &[], ms(700)), None);
        assert_eq!(g.observe(&plays(ONE, 4, 0), true, &[], ms(800)).unwrap()["options"]["skip_to"]["track_uri"], ONE);
    }

    #[test]
    fn a_guest_sends_nothing_the_jam_or_the_end_of_a_song_changed() {
        let ms = steps();
        let mut g = Guest::default();
        g.observe(&plays(ONE, 1, 0), false, &[], ms(0));
        g.told(TWO, ms(100));
        g.observe(&plays(ONE, 2, 0), true, &[], ms(200));
        g.observe(&plays(TWO, 3, 0), true, &[], ms(4500));
        assert_eq!(g.observe(&plays(TWO, 3, 0), true, &[], ms(6000)), None);
        assert!(g.follows(&plays(TWO, 3, 0)) && !g.follows(&plays(ONE, 3, 0)));

        g.observe(&plays(ONE, 3, 1), true, &[], ms(7000));
        assert_eq!(g.observe(&plays(ONE, 3, 1), true, &[], ms(8000)), None);

        let waits = PlayerState { playing: false, audio_loading: true, ..plays(ONE, 3, 2) };
        g.observe(&waits, true, &[], ms(9000));
        g.observe(&plays(TWO, 4, 2), true, &[], ms(10000));
        assert_eq!(g.observe(&plays(TWO, 4, 2), true, &[], ms(11000)), None);

        g.told("", ms(12000));
        g.observe(&plays(ONE, 5, 2), true, &[], ms(12200));
        assert_eq!(g.observe(&plays(ONE, 5, 2), true, &[], ms(13000)), None);

        g.observe(&plays(TWO, 6, 2), false, &[], ms(14000));
        assert_eq!(g.observe(&plays(TWO, 6, 2), true, &[], ms(15000)), None);
    }

    #[test]
    fn the_song_before_does_not_come_back_while_the_jam_catches_up() {
        let ms = steps();
        let (old, new) = (json!({"endpoint": "old"}), json!({"endpoint": "new"}));
        let mut g = Guest::default();
        assert_eq!(g.weigh(ONE, &old), Order::Obey);
        g.told(ONE, ms(0));
        g.observe(&plays(ONE, 1, 0), true, &[], ms(100));
        g.observe(&plays(TWO, 2, 0), true, &[], ms(1000));
        assert_eq!(g.weigh(ONE, &old), Order::Wait);
        assert!(g.observe(&plays(TWO, 2, 0), true, &[], ms(1300)).is_some());
        assert_eq!(g.weigh(ONE, &old), Order::Wait);
        assert_eq!(g.overdue(ms(2000)), None);
        assert_eq!(g.weigh(TWO, &new), Order::Already);
        assert_eq!(g.overdue(ms(9000)), None);
        assert_eq!(g.weigh(ONE, &old), Order::Obey);

        g.told(ONE, ms(10000));
        g.observe(&plays(ONE, 3, 0), true, &[], ms(10100));
        g.observe(&plays(TWO, 4, 0), true, &[], ms(11000));
        g.observe(&plays(TWO, 4, 0), true, &[], ms(11300));
        assert_eq!(g.weigh(ONE, &old), Order::Wait);
        assert_eq!(g.overdue(ms(16400)), Some(old.clone()));
        assert_eq!(g.weigh(ONE, &old), Order::Obey);
    }

    #[test]
    fn a_host_tells_the_jam_of_a_pause_once_and_knows_its_echo() {
        let ms = steps();
        let on = plays(ONE, 1, 0);
        let off = PlayerState { paused: true, ..plays(ONE, 1, 0) };
        let loads = PlayerState { playing: false, audio_loading: true, ..plays(TWO, 2, 0) };
        let mut h = Host::default();
        assert_eq!(h.observe(&on, true, ms(0)), None);
        assert_eq!(h.observe(&loads, true, ms(500)), None);
        assert_eq!(h.observe(&off, true, ms(1000)), None);
        assert_eq!(h.observe(&off, true, ms(1250)).unwrap()["endpoint"], "pause");
        assert_eq!(h.observe(&off, true, ms(1500)), None);
        assert!(!h.is_echo("resume", ms(1500)) && !h.is_echo("seek_to", ms(1500)));
        assert!(h.is_echo("pause", ms(1500)) && !h.is_echo("pause", ms(1600)));
        h.observe(&on, true, ms(2000));
        assert_eq!(h.observe(&on, true, ms(2250)).unwrap()["endpoint"], "resume");
        assert!(!h.is_echo("resume", ms(8000)));
        assert_eq!(h.observe(&off, false, ms(9000)), None);
        assert_eq!(h.observe(&off, true, ms(9500)), None);
    }

    #[test]
    fn a_guest_stops_and_starts_when_the_jam_does() {
        let ms = steps();
        let mut g = Guest::default();
        assert_eq!(g.turned(None), None);
        assert_eq!(g.turned(Some(true)), None);
        assert_eq!(g.turned(Some(false)), Some(false));
        assert_eq!(g.turned(Some(false)), None);
        assert_eq!(g.turned(Some(true)), Some(true));

        g.told(ONE, ms(0));
        g.observe(&plays(ONE, 1, 0), true, &[], ms(100));
        assert!(g.has(ONE, &plays(ONE, 1, 0)) && !g.has(TWO, &plays(ONE, 1, 0)));
        assert!(!g.has(ONE, &PlayerState { playing: false, ..plays(ONE, 1, 0) }));
        g.observe(&plays(TWO, 2, 0), true, &[], ms(1000));
        assert!(!g.has(ONE, &plays(TWO, 2, 0)));
    }

    fn people(n: usize) -> Jam {
        let person = |i: usize| JamMember { id: format!("id{i}"), user: format!("user{i}"), is_host: i == 0, is_self: i == 0, ..Default::default() };
        Jam { id: "00ff".into(), token: "t".into(), is_host: true, members: (0..n).map(person).collect(), ..Default::default() }
    }

    #[test]
    fn the_queue_of_a_jam_is_read_with_who_added_a_song() {
        let jam = people(3);
        let mark = |k: &str, v: &str| field(2, &[field(1, k.as_bytes()), field(2, v.as_bytes())].concat());
        let song = |uri: &str, marks: Vec<u8>| field(3, &[field(1, uri.as_bytes()), marks].concat());
        let list = [
            field(1, b"spotify:list:jam-list:00ff"),
            mark("started_with", TWO),
            song(ONE, mark("some_key", "spotify:user:user2")),
            song(TWO, mark("track", ONE)),
            song("spotify:ad:1", vec![]),
        ]
        .concat();
        let mut songs = vec![];
        read_queue(&field(1, &field(2, &list)), &jam, 8, &mut songs);
        assert_eq!(songs, [Queued { uri: ONE.into(), by: Some("user2".into()) }, Queued { uri: TWO.into(), by: None }]);

        for broken in [&list[..list.len() - 3], &[0xff; 12][..], b"plain words", &[]] {
            songs.clear();
            read_queue(broken, &jam, 8, &mut songs);
            assert!(songs.is_empty());
        }
        let long = vec![7; 300];
        assert_eq!(parts(&field(2, &long)), Some(vec![(2, &long[..])]));
        assert_eq!(queue_request(&jam), [&[0x0a, 0x24, 0x0a, 0x1c, 0x0a, 0x1a][..], b"spotify:list:jam-list:00ff", &[0x12, 0x04, 0x22, 0x02, 0x08, 0x01][..]].concat());
    }

    #[test]
    fn a_song_is_marked_with_its_sender_only_when_that_is_sure() {
        let plain = json!({"command": {"endpoint": "add_to_queue"}, "sent_by_device_id": "x"});
        let named = json!({"command": {"logging_params": {"ids": ["a", "user2"]}}});
        assert_eq!(sender(&plain, &people(2), false), "user1");
        assert_eq!(sender(&plain, &people(3), false), "");
        assert_eq!(sender(&named, &people(3), false), "user2");
        assert_eq!(sender(&plain, &people(3), true), "user0");
    }

    #[test]
    fn a_guest_has_the_queue_of_the_jam_and_then_their_own_again() {
        let track = |uri: &str| Track { uri: uri.into(), ..Default::default() };
        let uris = |songs: Option<Vec<Track>>| songs.map(|all| all.into_iter().map(|t| t.uri).collect::<Vec<_>>());
        let mut s = plays(ONE, 1, 0);
        s.upcoming = Arc::new(vec![rustify_player::UpcomingItem { source: rustify_player::UpcomingSource::UserQueue(0), track: track("mine") }]);
        let mut shared = Shared::default();
        assert_eq!(uris(shared.observe(&s, None)), None);
        let queue = Arc::new(vec![track(ONE), track(TWO)]);
        assert_eq!(uris(shared.observe(&s, Some(&queue))), Some(vec![TWO.into()]));
        assert_eq!(uris(shared.observe(&s, Some(&queue))), None);
        shared.forget();
        assert_eq!(uris(shared.observe(&s, Some(&queue))), Some(vec![TWO.into()]));
        assert_eq!(uris(shared.observe(&s, None)), Some(vec!["mine".into()]));
        assert_eq!(uris(shared.observe(&s, None)), None);

        let ms = steps();
        let mut g = Guest::default();
        g.observe(&plays(ONE, 1, 0), false, &queue, ms(0));
        g.observe(&plays(TWO, 2, 0), true, &queue, ms(250));
        assert_eq!(g.observe(&plays(TWO, 2, 0), true, &queue, ms(500)), Some(json!({"endpoint": "skip_next", "track": {"uri": TWO}})));
    }

    #[test]
    fn a_strange_session_is_none() {
        for v in [
            json!({}),
            json!({"session_id": "a"}),
            json!({"session_id": "a/../b", "join_session_token": "t"}),
            json!({"session_id": "a", "join_session_token": "t?x=1"}),
        ] {
            assert_eq!(parse(&v), None, "{v}");
        }
        assert!(parse(&json!({"session_id": "a", "join_session_token": "t"})).is_some());
    }

    #[test]
    fn links_of_a_jam_are_known() {
        let token = |s: &str| match invite(s) {
            Some(Invite::Token(t)) => Some(t),
            _ => None,
        };
        for s in [
            "https://open.spotify.com/socialsession/abcDEF123",
            " open.spotify.com/socialsession/abcDEF123?si=1&pi=2 ",
            "https://open.spotify.com/intl-pl/socialsession/abcDEF123/",
            "spotify:socialsession:abcDEF123",
        ] {
            assert_eq!(token(s).as_deref(), Some("abcDEF123"), "{s}");
        }
        let short = Invite::Short("https://spotify.link/Ab12".parse().unwrap());
        assert_eq!(invite("http://spotify.link/Ab12?x=y"), Some(short));
        for s in [
            "",
            "abcDEF123",
            "https://open.spotify.com/track/abcDEF123",
            "https://open.spotify.com/socialsession/",
            "https://example.com/socialsession/abcDEF123",
            "https://open.spotify.com.example.com/socialsession/abcDEF123",
            "https://open.spotify.com@example.com/socialsession/abcDEF123",
            "https://spotify.link/a/b",
            "file:///socialsession/abcDEF123",
        ] {
            assert!(!is_link(s), "{s}");
        }
    }

    #[test]
    fn the_page_of_a_short_link_names_the_jam() {
        for page in [
            r#"<a href="https://open.spotify.com/socialsession/Tok1?si=x">"#,
            r#"content="spotify:socialsession:Tok1""#,
            "u=https%3A%2F%2Fopen.spotify.com%2Fsocialsession%2FTok1%3Fsi",
            "app_destination=socialsession&url=/socialsession/Tok1",
        ] {
            assert_eq!(token_in(page), Some("Tok1"), "{page}");
        }
        assert_eq!(token_in("app_destination=socialsession"), None);
        assert!(!spotify_link(&"https://example.com/".parse().unwrap()));
        assert!(!spotify_link(&"http://spotify.link/a".parse().unwrap()));
    }

    #[test]
    fn news_of_a_jam_is_told_from_the_rest() {
        assert!(is_news("hm://social-connect/v2/session_update"));
        assert!(!is_news("hm://connect-state/v1/cluster"));
    }
}
