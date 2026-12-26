use super::*;

const SOCIAL: &str = "https://spclient.wg.spotify.com/social-connect/v2";
const EVERY: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JamMember {
    pub id: String,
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
        let token = self.session.token().await.map_err(|_| "Sign in again")?;
        let mut request = self
            .http
            .request(method.clone(), format!("{SOCIAL}/{path}"))
            .bearer_auth(&token)
            .header("X-Spotify-Connection-Id", &self.connection)
            .header("Accept", "application/json");
        if method == reqwest::Method::POST {
            request = request.json(&json!({}));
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
}

pub(super) fn is_news(uri: &str) -> bool {
    uri.starts_with("hm://social-connect/") || uri.starts_with("social-connect/")
}

pub(super) async fn work(client: Client, view: watch::Sender<ConnectState>, mut asked: tokio::sync::mpsc::UnboundedReceiver<Ask>) {
    loop {
        let joined = view.borrow().jam.is_some();
        let ask = tokio::select! {
            ask = asked.recv() => match ask {
                Some(ask) => ask,
                None => return,
            },
            _ = tokio::time::sleep(EVERY), if joined => Ask::Look,
        };
        if let Ask::Peek(link) = &ask {
            let host = tokio::time::timeout(Duration::from_secs(5), client.peek_jam(link)).await;
            let host = host.ok().and_then(Result::ok).flatten();
            view.send_modify(|s| s.jam_offer = host.map(|host| (link.clone(), host)));
            continue;
        }
        let before = view.borrow().jam.clone();
        let quiet = ask == Ask::Look;
        if !quiet {
            view.send_modify(|s| s.jam_busy = true)
        }
        let answer = match (&ask, &before) {
            (Ask::Look | Ask::Peek(_), _) => client.jam().await,
            (Ask::Start, _) => client.start_jam().await,
            (Ask::Join(link), _) => client.join_jam(link).await,
            (Ask::Leave, Some(jam)) => client.leave_jam(jam).await,
            (Ask::Leave, None) => Ok(None),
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
            "session_id": "00ff", "join_session_token": "Tok-en_1", "session_owner_id": "b", "is_session_owner": false,
            "session_members": [
                {"id": "a", "display_name": "Ann", "is_current_user": true, "image_url": "http://plain.example/a"},
                {"id": "b", "display_name": " ", "username": "ben", "image_url": "https://i.scdn.co/image/b"},
            ],
        });
        let jam = parse(&v).unwrap();
        assert_eq!(jam.link(), "https://open.spotify.com/socialsession/Tok-en_1");
        assert!(!jam.is_host);
        assert_eq!(jam.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["ben", "Ann"]);
        assert_eq!(jam.host().map(|m| m.id.as_str()), Some("b"));
        assert!(jam.members[1].is_self && jam.members[1].image.is_none() && jam.members[0].image.is_some());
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
