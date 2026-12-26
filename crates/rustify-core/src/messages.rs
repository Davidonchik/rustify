use crate::{client::ApiClient, error::SpotifyError, proto::*, spclient::SpClient};

const BASE: &str = "https://spclient.wg.spotify.com/speechless/v1";
const LONGEST: usize = 4096;

fn broken(what: &'static str) -> SpotifyError {
    SpotifyError::Io(std::io::Error::other(what))
}

fn is_user(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && name.len() <= 128 && !name.contains(|c: char| c.is_control() || c.is_whitespace() || "/?#\\:%".contains(c))
}

fn wrap(path: &[u32], body: Vec<u8>) -> Vec<u8> {
    path.iter().rev().fold(body, |inner, field| {
        let mut outer = Vec::new();
        field_bytes(&mut outer, *field, &inner);
        outer
    })
}

fn at<'a>(buf: &'a [u8], path: &[u32]) -> Result<Option<&'a [u8]>, SpotifyError> {
    let mut here = buf;
    for field in path {
        match first_bytes(&parse_fields(here)?, *field) {
            Some(inner) => here = inner,
            None => return Ok(None),
        }
    }
    Ok(Some(here))
}

fn chat_id(buf: &[u8], path: &[u32]) -> Result<Option<String>, SpotifyError> {
    Ok(at(buf, path)?.and_then(|id| std::str::from_utf8(id).ok()).filter(|id| !id.is_empty()).map(str::to_owned))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Latest {
    pub id: String,
    pub user: String,
    pub words: String,
    pub sent: u64,
    pub is_request: bool,
}

fn number(buf: &[u8], path: &[u32], field: u32) -> Result<u64, SpotifyError> {
    let Some(inner) = at(buf, path)? else { return Ok(0) };
    Ok(parse_fields(inner)?.iter().find(|f| f.num == field && f.wire == 0).map_or(0, |f| f.varint))
}

fn words(buf: &[u8], path: &[u32]) -> Result<String, SpotifyError> {
    Ok(at(buf, path)?.map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default())
}

fn last_messages(answer: &[u8]) -> Result<Vec<Latest>, SpotifyError> {
    let mut found = vec![];
    for row in parse_fields(answer)?.iter().filter(|f| f.num == 1 && f.wire == 2).map(|f| f.bytes) {
        let hidden = matches!(number(row, &[1, 4], 2)?, 3..=6) || matches!(number(row, &[1, 4], 3)?, 6 | 7);
        let Some(last) = at(row, &[2])?.filter(|_| !hidden) else { continue };
        let said = [&[8, 1, 1, 1][..], &[8, 1, 2, 1], &[8, 1, 3, 1]].iter().map(|path| words(last, path)).collect::<Result<Vec<_>, _>>()?;
        found.push(Latest {
            id: words(last, &[1, 1])?,
            user: words(last, &[6, 1])?,
            words: said.join(" ").trim().into(),
            sent: number(last, &[6, 2, 1], 1)?,
            is_request: number(row, &[1, 4, 9], 1)? != 0,
        })
    }
    found.retain(|m| !m.id.is_empty() && !m.user.is_empty() && !m.words.is_empty());
    Ok(found)
}

pub async fn latest(api: &ApiClient) -> Result<Vec<Latest>, SpotifyError> {
    let token = SpClient::new(api.clone()).client_token_cached().await?;
    let mut body = Vec::new();
    field_varint(&mut body, 1, 2);
    field_varint(&mut body, 2, 10);
    last_messages(&post(api, &token, "retrieve/chats-share-set/latest", body).await?)
}

fn lookup(user: &str) -> Vec<u8> {
    let mut body = Vec::new();
    field_string(&mut body, 1, user);
    field_varint(&mut body, 2, 1);
    body
}

fn known_chat(answer: &[u8], user: &str) -> Result<Option<String>, SpotifyError> {
    for person in parse_fields(answer)?.iter().filter(|f| f.num == 2 && f.wire == 2) {
        if at(person.bytes, &[1])? != Some(user.as_bytes()) {
            continue;
        }
        let Some(chats) = at(person.bytes, &[2])? else { continue };
        for chat in parse_fields(chats)?.iter().filter(|f| f.num == 1 && f.wire == 2) {
            if parse_fields(chat.bytes)?.iter().any(|f| f.num == 2 && f.wire == 0 && f.varint == 1) {
                if let Some(id) = chat_id(chat.bytes, &[1, 1])? {
                    return Ok(Some(id));
                }
            }
        }
    }
    Ok(None)
}

fn new_chat(user: &str) -> Vec<u8> {
    let mut body = Vec::new();
    field_varint(&mut body, 1, 1);
    field_string(&mut body, 2, user);
    wrap(&[1, 1, 8], body)
}

fn message(chat: &str, text: &str) -> Vec<u8> {
    let mut words = Vec::new();
    field_string(&mut words, 1, text);
    let mut body = Vec::new();
    field_string(&mut body, 1, chat);
    field_bytes(&mut body, 2, &wrap(&[1], words));
    wrap(&[1, 2, 1], body)
}

async fn post(api: &ApiClient, token: &str, route: &str, body: Vec<u8>) -> Result<Vec<u8>, SpotifyError> {
    const KIND: &str = "application/x-protobuf";
    let headers = [("client-token", token), ("Accept", KIND), ("Content-Type", KIND)];
    api.post_bytes_with_headers(&format!("{BASE}/{route}"), body, &headers).await
}

pub async fn send(api: &ApiClient, user: &str, text: &str) -> Result<(), SpotifyError> {
    if !is_user(user) || text.trim().is_empty() || text.len() > LONGEST {
        return Err(broken("messages: invalid recipient or text"));
    }
    let token = SpClient::new(api.clone()).client_token_cached().await?;
    let chat = match known_chat(&post(api, &token, "can-message-users", lookup(user)).await?, user)? {
        Some(chat) => chat,
        None => {
            let made = post(api, &token, "submit/request", new_chat(user)).await?;
            chat_id(&made, &[1, 1, 1])?.ok_or_else(|| broken("messages: no chat"))?
        }
    };
    post(api, &token, "submit/request", message(&chat, text)).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_names_its_chat_and_text() {
        assert_eq!(message("c", "hi"), [10, 15, 18, 13, 10, 11, 10, 1, b'c', 18, 6, 10, 4, 10, 2, b'h', b'i']);
        assert_eq!(new_chat("ann"), [10, 11, 10, 9, 66, 7, 8, 1, 18, 3, b'a', b'n', b'n']);
        assert_eq!(lookup("ann"), [10, 3, b'a', b'n', b'n', 16, 1]);
    }

    #[test]
    fn the_chat_of_two_is_found_among_the_others() {
        let chat = |id: &str, kind: u64| {
            let mut name = Vec::new();
            field_string(&mut name, 1, id);
            let mut chat = wrap(&[1], name);
            field_varint(&mut chat, 2, kind);
            chat
        };
        let person = |name: &str, chats: &[Vec<u8>]| {
            let mut list = Vec::new();
            chats.iter().for_each(|c| field_bytes(&mut list, 1, c));
            let mut person = Vec::new();
            field_string(&mut person, 1, name);
            field_bytes(&mut person, 2, &list);
            person
        };
        let mut answer = Vec::new();
        field_bytes(&mut answer, 2, &person("ben", &[chat("wrong", 1)]));
        field_bytes(&mut answer, 2, &person("ann", &[chat("group", 2), chat("right", 1)]));
        assert_eq!(known_chat(&answer, "ann").unwrap().as_deref(), Some("right"));
        assert_eq!(known_chat(&answer, "eve").unwrap(), None);
        assert_eq!(known_chat(&[], "ann").unwrap(), None);
        assert!(known_chat(&[18, 9, 1], "ann").is_err());
    }

    #[test]
    fn the_last_message_of_every_chat_is_read() {
        let text = |s: &str| {
            let mut b = Vec::new();
            field_string(&mut b, 1, s);
            b
        };
        let row = |id: &str, field: u32, said: &str, kind: u64| {
            let mut time = Vec::new();
            field_varint(&mut time, 1, 1_700_000_000);
            let mut who = text("ann");
            field_bytes(&mut who, 2, &wrap(&[1], time));
            let mut last = wrap(&[1], text(id));
            field_bytes(&mut last, 6, &who);
            field_bytes(&mut last, 8, &wrap(&[1, field], text(said)));
            let mut about = Vec::new();
            field_varint(&mut about, 2, kind);
            let mut row = wrap(&[1, 4], about);
            field_bytes(&mut row, 2, &last);
            row
        };
        let mut answer = Vec::new();
        for row in [row("a", 1, "come here", 0), row("b", 2, "spotify:socialsession:x", 0), row("c", 1, "hidden", 3), row("d", 1, "", 0)] {
            field_bytes(&mut answer, 1, &row);
        }
        let found = last_messages(&answer).unwrap();
        let short: Vec<_> = found.iter().map(|m| (m.id.as_str(), m.words.as_str())).collect();
        assert_eq!(short, [("a", "come here"), ("b", "spotify:socialsession:x")]);
        assert_eq!((found[0].user.as_str(), found[0].sent, found[0].is_request), ("ann", 1_700_000_000, false));
        assert!(last_messages(&[]).unwrap().is_empty() && last_messages(&[10, 9, 1]).is_err());
    }

    #[test]
    fn a_strange_name_gets_no_message() {
        for name in ["", ".", "..", "a/b", "a?b", "a%2Fb", "spotify:user:a", "a b", "a\n"] {
            assert!(!is_user(name), "{name:?}");
        }
        assert!(is_user("ann.31-x_y"));
    }
}
