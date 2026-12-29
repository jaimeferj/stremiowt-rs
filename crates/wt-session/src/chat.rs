//! Chat, and the search behind the page's GIF button.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use regex::Regex;
use reqwest::StatusCode;
use tokio::time::Instant;
use tracing::warn;
use wt_ports::{ChatLine, SessionEvent};
use wt_protocol::page::{Gif, Gifs};
use wt_protocol::text::{cut_utf16, escape_url, len_utf16};
use wt_protocol::{Msg, Value, json, page, room};

use crate::core::Core;

/// UTF-16 units.
const MAX_TEXT: usize = 300;
const MAX_GIF_URL: usize = 400;
const MIN_GAP: Duration = Duration::from_millis(700);

/// Only ours: what others send is shown as it came.
const SHORTCUTS: [(&str, &str); 18] = [
    (":feu:", "🔥"),
    (":fire:", "🔥"),
    (":mdr:", "😂"),
    (":lol:", "😂"),
    (":coeur:", "❤️"),
    (":heart:", "❤️"),
    (":mort:", "💀"),
    (":skull:", "💀"),
    (":bravo:", "👏"),
    (":clap:", "👏"),
    (":ok:", "👌"),
    (":pop:", "🍿"),
    (":peur:", "😱"),
    (":triste:", "😢"),
    (":ouf:", "😮‍💨"),
    (":cool:", "😎"),
    (":wow:", "😮"),
    (":pleure:", "😭"),
];

fn apply_shortcuts(text: &str) -> String {
    SHORTCUTS
        .iter()
        .fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

/// Giphy's and Tenor's image servers only: any other site would learn the address of everyone who sees the image.
/// `\n?`: in .NET, `$` also matches before a last line break.
static ALLOWED_GIF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)^https://(media\d?\.giphy\.com|i\.giphy\.com|media\.tenor\.com|c\.tenor\.com)/[^\s"'<>]+\n?$"#)
        .expect("a fixed pattern")
});
static GIPHY_PAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https?://(www\.)?giphy\.com/(gifs|stickers)/(?:[\w-]*-)?(\w+)/?(\?[^\n]*)?$")
        .expect("a fixed pattern")
});

fn is_allowed_gif(url: &str) -> bool {
    len_utf16(url) < MAX_GIF_URL && ALLOWED_GIF.is_match(url)
}

/// The image behind a pasted link to Giphy's site, or the link itself when it is an image we accept.
pub(crate) fn gif_from_link(text: &str) -> Option<String> {
    let text = text.trim();
    if let Some(page) = GIPHY_PAGE.captures(text) {
        return Some(format!(
            "https://media.giphy.com/media/{}/giphy.gif",
            &page[3]
        ));
    }
    is_allowed_gif(text).then(|| text.to_owned())
}

/// `None` when nothing is left to show.
fn sanitize(text: &str, gif: Option<&str>) -> Option<(String, Option<String>)> {
    let text = text.replace(['\r', '\n'], " ");
    let text = cut_utf16(text.trim(), MAX_TEXT);
    let gif = gif.filter(|g| is_allowed_gif(g)).map(str::to_owned);
    (!text.is_empty() || gif.is_some()).then_some((text, gif))
}

impl Core {
    pub fn send_chat(&self, text: &str, gif: Option<&str>) -> bool {
        let Some((text, gif)) = sanitize(&apply_shortcuts(text), gif) else {
            return false;
        };
        {
            let now = Instant::now();
            let last = &mut self.state().last_chat;
            if last.is_some_and(|last| now - last < MIN_GAP) {
                return false;
            }
            *last = Some(now);
        }
        self.post(&room::chat(&text, gif.as_deref()));
        self.show_chat(ChatLine {
            from: self.name.clone(),
            text,
            gif,
            mine: true,
            system: false,
        });
        true
    }

    pub fn on_chat(&self, msg: &Msg) {
        if let Some((text, gif)) = sanitize(msg.str("text").unwrap_or(""), msg.str("gif")) {
            self.show_chat(ChatLine {
                from: msg.from_name().to_owned(),
                text,
                gif,
                mine: false,
                system: false,
            });
        }
    }

    /// Our own words, seen by nobody else.
    pub fn notice(&self, text: String) {
        self.show_chat(ChatLine {
            from: "StremioWT".to_owned(),
            text,
            gif: None,
            mine: false,
            system: true,
        });
    }

    fn show_chat(&self, line: ChatLine) {
        let me = self.texts.t("toi");
        let from = if line.mine { &me } else { &line.from };
        let msg = page::chat(from, line.mine, &line.text, line.gif.as_deref());
        self.emit(SessionEvent::Chat(line));
        self.to_page(&msg);
    }

    /// The page contacts no server itself. A new search ends the one before, which then never answers.
    pub fn search_gifs(self: &Arc<Self>, msg: &Msg) {
        let older = self.state().gif_search.take();
        if let Some(older) = older {
            older.abort();
        }
        let id = msg.get("id").cloned().unwrap_or(Value::Int(0));
        let query = msg.str("q").unwrap_or("").trim().to_owned();
        let core = self.clone();
        let search = self.begin(async move {
            let outcome = match &core.gif_server {
                None => Gifs::Off,
                Some(server) => core.find_gifs(server, &query).await,
            };
            core.to_page(&page::gifs(id, outcome));
        });
        self.state().gif_search = search;
    }

    async fn find_gifs(&self, server: &str, query: &str) -> Gifs {
        let url = format!(
            "{server}?q={}&lang={}",
            escape_url(query),
            self.texts.lang()
        );
        let answer = async {
            let answer = self.http.get(&url).send().await?;
            Ok::<_, reqwest::Error>((answer.status(), answer.text().await?))
        };
        let body = match answer.await {
            Ok((StatusCode::SERVICE_UNAVAILABLE, _)) => return Gifs::Off,
            Ok((_, body)) => body,
            Err(e) => {
                warn!("GIF search: {}", e.without_url());
                return Gifs::Error;
            }
        };
        let Ok(Some(answer)) = json::parse_msg(&body) else {
            return Gifs::Error;
        };
        let found = answer.arr("results").unwrap_or_default().iter();
        Gifs::Results(
            found
                .filter_map(|g| {
                    let g = g.as_obj()?;
                    let gif = g.str("gif").filter(|url| is_allowed_gif(url))?;
                    let preview = g.str("preview").filter(|url| is_allowed_gif(url));
                    Some(Gif {
                        gif: gif.to_owned(),
                        preview: preview.unwrap_or(gif).to_owned(),
                    })
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The original's ChatTests.

    #[test]
    fn accepts_giphy_and_tenor_images() {
        for url in [
            "https://media.giphy.com/media/abc123/giphy.gif",
            "https://media2.giphy.com/media/abc123/200.gif",
            "https://i.giphy.com/abc123.gif",
            "https://media.tenor.com/xyz/tenor.gif",
            "HTTPS://C.TENOR.COM/xyz/tenor.gif",
            "https://media.tenor.com/xyz/tenor.gif\n",
        ] {
            assert!(is_allowed_gif(url), "{url}");
        }
    }

    #[test]
    fn rejects_other_images() {
        let long = format!("https://i.giphy.com/{}", "a".repeat(380));
        for url in [
            "http://media.giphy.com/media/abc/giphy.gif",
            "https://evil.example.com/x.gif",
            "https://media.giphy.com.evil.com/x.gif",
            "https://media.giphy.com/a\"onerror=\"x",
            "https://media22.giphy.com/x.gif",
            "https://media.giphy.com/",
            "https://i.giphy.com/a.gif\n\n",
            long.as_str(),
            "",
        ] {
            assert!(!is_allowed_gif(url), "{url}");
        }
        assert!(is_allowed_gif(&long[..399]));
    }

    #[test]
    fn converts_a_giphy_page_to_its_image() {
        let image = Some("https://media.giphy.com/media/JIX9t2j0ZTN9S/giphy.gif".to_owned());
        for link in [
            "https://giphy.com/gifs/funny-cat-JIX9t2j0ZTN9S",
            "http://www.giphy.com/stickers/JIX9t2j0ZTN9S/",
            "  https://giphy.com/gifs/JIX9t2j0ZTN9S?utm=a b  ",
        ] {
            assert_eq!(gif_from_link(link), image, "{link}");
        }
        let image = "https://i.giphy.com/abc123.gif";
        assert_eq!(gif_from_link(image).as_deref(), Some(image));
        assert_eq!(gif_from_link("look https://giphy.com/gifs/abc"), None);
        assert_eq!(gif_from_link(""), None);
    }

    #[test]
    fn text_is_flattened_and_cut() {
        let long = format!("ligne 1\r\nligne 2{}", "a".repeat(400));
        let (text, _) = sanitize(&long, None).unwrap();
        assert_eq!(len_utf16(&text), MAX_TEXT);
        assert!(text.starts_with("ligne 1  ligne 2aaa"));
        // 😂 is two units: the 300th is half of one.
        let (text, _) = sanitize(&format!("a{}", "😂".repeat(200)), None).unwrap();
        assert_eq!(text, format!("a{}\u{fffd}", "😂".repeat(149)));
    }

    #[test]
    fn a_forbidden_gif_is_dropped_and_the_text_stays() {
        assert_eq!(
            sanitize("salut", Some("https://evil.example.com/x.gif")),
            Some(("salut".to_owned(), None))
        );
    }

    #[test]
    fn nothing_left_is_no_message() {
        assert_eq!(sanitize("  \r\n ", None), None);
        assert_eq!(sanitize("", Some("nope")), None);
        assert!(sanitize("", Some("https://i.giphy.com/a.gif")).is_some());
    }

    #[test]
    fn shortcuts_become_emotes() {
        assert_eq!(
            apply_shortcuts("trop bien :feu: :mdr::ouf:"),
            "trop bien 🔥 😂😮‍💨"
        );
    }
}
