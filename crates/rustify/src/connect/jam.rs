use super::*;

const SOCIAL: &str = "https://spclient.wg.spotify.com/social-connect/v2";
const EVERY: Duration = Duration::from_secs(10);
const EVERY_AS_GUEST: Duration = Duration::from_secs(3);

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

impl Jam {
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

    pub fn observe(&mut self, s: &PlayerState, guest: bool, now: Instant) -> Option<Value> {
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
        Some(play(s, song))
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

pub(super) async fn work(client: Client, view: watch::Sender<ConnectState>, mut asked: tokio::sync::mpsc::UnboundedReceiver<Ask>) {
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
                match client.tell_jam(jam, command).await {
                    Err(e) if !jam.is_host => set_error(&view, e),
                    _ => {}
                }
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
                    s.jam = jam;
                    s.jam_busy = false
                });
                if ended {
                    set_error(&view, "This Jam has ended.")
                }
            }
            Err(e) if quiet => diagnostic(e, 0),
            Err(e) => {
                view.send_modify(|s| s.jam_busy = false);
                set_error(&view, e)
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
        assert_eq!(g.observe(&plays(ONE, 1, 0), false, ms(0)), None);
        assert_eq!(g.observe(&plays(TWO, 2, 0), true, ms(250)), None);
        let told = g.observe(&plays(TWO, 2, 0), true, ms(500)).unwrap();
        assert_eq!(told["endpoint"], "play");
        assert_eq!(told["context"]["uri"], ALBUM);
        assert_eq!(told["options"]["skip_to"]["track_uri"], TWO);
        assert_eq!(g.observe(&plays(TWO, 2, 0), true, ms(1000)), None);

        let mut own = plays(ONE, 3, 0);
        own.context_uri = "spotify:collection:tracks".into();
        g.observe(&own, true, ms(2000));
        assert_eq!(g.observe(&own, true, ms(2500)).unwrap()["context"]["uri"], ONE);
    }

    #[test]
    fn a_guest_sends_only_the_last_of_quick_skips() {
        let ms = steps();
        let mut g = Guest::default();
        g.told(ONE, ms(0));
        g.observe(&plays(ONE, 2, 0), true, ms(100));
        assert_eq!(g.observe(&plays(TWO, 3, 0), true, ms(300)), None);
        assert_eq!(g.observe(&plays(ONE, 4, 0), true, ms(500)), None);
        assert_eq!(g.observe(&plays(ONE, 4, 0), true, ms(700)), None);
        assert_eq!(g.observe(&plays(ONE, 4, 0), true, ms(800)).unwrap()["options"]["skip_to"]["track_uri"], ONE);
    }

    #[test]
    fn a_guest_sends_nothing_the_jam_or_the_end_of_a_song_changed() {
        let ms = steps();
        let mut g = Guest::default();
        g.observe(&plays(ONE, 1, 0), false, ms(0));
        g.told(TWO, ms(100));
        g.observe(&plays(ONE, 2, 0), true, ms(200));
        g.observe(&plays(TWO, 3, 0), true, ms(4500));
        assert_eq!(g.observe(&plays(TWO, 3, 0), true, ms(6000)), None);
        assert!(g.follows(&plays(TWO, 3, 0)) && !g.follows(&plays(ONE, 3, 0)));

        g.observe(&plays(ONE, 3, 1), true, ms(7000));
        assert_eq!(g.observe(&plays(ONE, 3, 1), true, ms(8000)), None);

        let waits = PlayerState { playing: false, audio_loading: true, ..plays(ONE, 3, 2) };
        g.observe(&waits, true, ms(9000));
        g.observe(&plays(TWO, 4, 2), true, ms(10000));
        assert_eq!(g.observe(&plays(TWO, 4, 2), true, ms(11000)), None);

        g.told("", ms(12000));
        g.observe(&plays(ONE, 5, 2), true, ms(12200));
        assert_eq!(g.observe(&plays(ONE, 5, 2), true, ms(13000)), None);

        g.observe(&plays(TWO, 6, 2), false, ms(14000));
        assert_eq!(g.observe(&plays(TWO, 6, 2), true, ms(15000)), None);
    }

    #[test]
    fn the_song_before_does_not_come_back_while_the_jam_catches_up() {
        let ms = steps();
        let (old, new) = (json!({"endpoint": "old"}), json!({"endpoint": "new"}));
        let mut g = Guest::default();
        assert_eq!(g.weigh(ONE, &old), Order::Obey);
        g.told(ONE, ms(0));
        g.observe(&plays(ONE, 1, 0), true, ms(100));
        g.observe(&plays(TWO, 2, 0), true, ms(1000));
        assert_eq!(g.weigh(ONE, &old), Order::Wait);
        assert!(g.observe(&plays(TWO, 2, 0), true, ms(1300)).is_some());
        assert_eq!(g.weigh(ONE, &old), Order::Wait);
        assert_eq!(g.overdue(ms(2000)), None);
        assert_eq!(g.weigh(TWO, &new), Order::Already);
        assert_eq!(g.overdue(ms(9000)), None);
        assert_eq!(g.weigh(ONE, &old), Order::Obey);

        g.told(ONE, ms(10000));
        g.observe(&plays(ONE, 3, 0), true, ms(10100));
        g.observe(&plays(TWO, 4, 0), true, ms(11000));
        g.observe(&plays(TWO, 4, 0), true, ms(11300));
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
        g.observe(&plays(ONE, 1, 0), true, ms(100));
        assert!(g.has(ONE, &plays(ONE, 1, 0)) && !g.has(TWO, &plays(ONE, 1, 0)));
        assert!(!g.has(ONE, &PlayerState { playing: false, ..plays(ONE, 1, 0) }));
        g.observe(&plays(TWO, 2, 0), true, ms(1000));
        assert!(!g.has(ONE, &plays(TWO, 2, 0)));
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
