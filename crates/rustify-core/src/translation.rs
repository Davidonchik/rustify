//! What lyrics mean in another language, from Google Translate. Spotify has that for its phone apps only.

use crate::client::ApiClient;
use crate::error::SpotifyError;
use crate::lyrics::AGENT;
use crate::lyrics_timing::key;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// More bytes than any song has.
const MOST: usize = 30_000;

/// A line without line breaks in it.
fn one(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The lines that have words, each of them once.
fn text(lines: &[String]) -> String {
    let (mut out, mut seen) = (String::new(), HashSet::new());
    for line in lines.iter().map(|l| one(l)) {
        if key(&line).is_empty() || out.len() + line.len() >= MOST || seen.contains(&line) {
            continue;
        }
        if !out.is_empty() {
            out.push('\n')
        }
        out.push_str(&line);
        seen.insert(line);
    }
    out
}

/// What each of the `lines` means, by the answer to their `text`. With another number of lines nobody
/// knows which belong together.
fn meanings(lines: &[String], answer: &Value) -> Option<Vec<String>> {
    let (text, answer) = (text(lines), answer[0][0].as_str()?);
    if text.lines().count() != answer.split('\n').count() {
        return None;
    }
    let known: HashMap<&str, &str> = text.lines().zip(answer.split('\n')).collect();
    let meaning = |line: &String| {
        let line = one(line);
        // What says the same again is of no use.
        known.get(line.as_str()).filter(|m| key(m) != key(&line)).map_or(String::new(), |m| m.trim().to_owned())
    };
    Some(lines.iter().map(meaning).collect())
}

async fn ask(api: &ApiClient, url: &str, lines: &[String]) -> Result<Vec<String>, SpotifyError> {
    let text = text(lines);
    if text.is_empty() {
        return Ok(vec![String::new(); lines.len()]);
    }
    let answer = api.post_public_form(url, AGENT, &[("q", &text)]).await?;
    meanings(lines, &answer).ok_or_else(|| SpotifyError::Status { status: 200, body: "the translation has other lines".into() })
}

/// Translates lyrics into `language`, line by line. A line without words, or one that says the same in
/// that language, stays empty.
pub async fn translate(api: &ApiClient, lines: &[String], language: &str) -> Result<Vec<String>, SpotifyError> {
    ask(api, &format!("https://translate.googleapis.com/translate_a/t?client=gtx&sl=auto&tl={language}"), lines).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};

    fn lines(all: &[&str]) -> Vec<String> {
        all.iter().map(|l| l.to_string()).collect()
    }

    #[test]
    fn every_line_gets_its_own_meaning() {
        let song = lines(&["Buenas noches, luna", "♪", "Vuelve", "", " Vuelve", "Oh, oh", "Hasta\nmañana"]);
        assert_eq!(text(&song), "Buenas noches, luna\nVuelve\nOh, oh\nHasta mañana");
        let answer = json!([["Good night, moon\nCome back\nOh oh!\n See you tomorrow ", "es"]]);
        let expected = ["Good night, moon", "", "Come back", "", "Come back", "", "See you tomorrow"];
        assert_eq!(meanings(&song, &answer), Some(lines(&expected)));
    }

    #[test]
    fn an_answer_with_other_lines_is_none() {
        let song = lines(&["Uno", "Dos"]);
        for answer in [json!(null), json!([]), json!({"error": 1}), json!([[1, "es"]]), json!([["One", "es"]]), json!([["One\nTwo\nThree", "es"]])] {
            assert_eq!(meanings(&song, &answer), None, "{answer}");
        }
    }

    #[test]
    fn a_text_longer_than_any_song_is_not_sent_whole() {
        let long: Vec<String> = (0..2048).map(|n| format!("{n} {}", "la ".repeat(150))).collect();
        assert!((MOST / 2..=MOST).contains(&text(&long).len()));
    }

    /// Answers one request with `body`, and says what was asked.
    fn server(body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
            let mut asked = String::new();
            let whole = |asked: &str| {
                let (head, form) = asked.split_once("\r\n\r\n")?;
                let length = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.parse::<usize>().ok())?;
                (form.len() >= length).then_some(())
            };
            while whole(&asked).is_none() {
                let mut buf = [0; 4096];
                let n = s.read(&mut buf).expect("the whole form");
                assert!(n > 0, "the form ends too early: {asked}");
                asked.push_str(std::str::from_utf8(&buf[..n]).unwrap())
            }
            write!(s, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
            asked
        });
        (url, asked)
    }

    #[tokio::test]
    async fn only_the_words_leave_the_program() {
        let api = ApiClient::new("a-token-of-spotify");
        let (url, asked) = server(r#"[["Good night & more\nCome back","es"]]"#);
        assert_eq!(ask(&api, &url, &lines(&["Buenas noches & más", "Vuelve"])).await.unwrap(), ["Good night & more", "Come back"]);
        let asked = asked.join().unwrap();
        assert!(asked.starts_with("POST ") && asked.ends_with("\r\n\r\nq=Buenas+noches+%26+m%C3%A1s%0AVuelve"), "{asked}");
        let asked = asked.to_lowercase();
        assert!(["a-token-of-spotify", "authorization", "cookie", "spotify-app", "accept-language"].iter().all(|s| !asked.contains(s)), "{asked}");
        assert!(asked.contains("user-agent: rustify/"));

        // Nobody is asked about a song without words, and another answer is an error.
        assert_eq!(ask(&api, "http://127.0.0.1:1/", &lines(&["♪", ""])).await.unwrap(), ["", ""]);
        assert!(ask(&api, &server(r#"[["Good night","es"]]"#).0, &lines(&["Uno", "Dos"])).await.is_err());
    }

    #[tokio::test]
    #[ignore = "Asks Google Translate"]
    async fn live_translation() {
        let song = lines(&["Buenas noches, luna", "♪", "Te espero \"allí\" & <aquí>", "Buenas noches, luna"]);
        for language in ["en-US", "bg-BG", "he-IL", "zh-TW"] {
            let found = translate(&ApiClient::new(""), &song, language).await.unwrap();
            println!("{language}: {found:?}");
            assert!(!found[0].is_empty() && found[1].is_empty() && !found[2].is_empty() && found[3] == found[0]);
        }
        assert_eq!(translate(&ApiClient::new(""), &song, "es-ES").await.unwrap(), [""; 4], "it is in Spanish already");
    }
}
