//! Chat both ways, and the GIF search.

use wt_ports::{ChatLine, SessionEvent};

use crate::harness::*;

const GIF: &str = "https://media.giphy.com/media/abc123/giphy.gif";

fn line(from: &str, mine: bool, text: &str, gif: Option<&str>) -> SessionEvent {
    SessionEvent::Chat(ChatLine {
        from: from.to_owned(),
        text: text.to_owned(),
        gif: gif.map(str::to_owned),
        mine,
        system: false,
    })
}

#[tokio::test(start_paused = true)]
async fn what_we_say_reaches_the_room_our_page_and_the_window() {
    let mut me = Someone::guest().await;
    assert!(me.session.send_chat("  salut :feu:\n", None));
    let raw = now(me.server.posts.recv()).await.unwrap().body;
    assert_eq!(
        raw,
        r#"{"type":"chat","text":"salut \uD83D\uDD25","gif":null}"#
    );
    assert_eq!(
        me.shown().await,
        r#"{"type":"chat","from":"toi","mine":true,"text":"salut 🔥","gif":null}"#
    );
    assert_eq!(me.news().await, line("Invite", true, "salut 🔥", None));
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn one_message_every_700_ms() {
    let mut me = Someone::guest().await;
    assert!(!me.session.send_chat("  \n ", None), "nothing to say");
    assert!(me.session.send_chat("un", None));
    assert!(!me.session.send_chat("deux", None));
    pass(secs(0.6)).await;
    assert!(!me.session.send_chat("trois", None));
    pass(secs(0.1)).await;
    assert!(me.session.send_chat("quatre", None));
    for text in ["un", "quatre"] {
        assert_eq!(
            me.posted().await,
            format!(r#"{{"type":"chat","text":"{text}","gif":null}}"#)
        );
        me.shown().await;
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_page_s_chat_box_takes_gifs_and_links_to_them() {
    let mut me = Someone::guest().await;
    for (typed, text, gif) in [
        (
            format!(r#"{{"type":"chat","text":"","gif":"{GIF}"}}"#),
            "",
            format!(r#""{GIF}""#),
        ),
        (
            r#"{"type":"chat","text":"https://giphy.com/gifs/un-chat-abc123"}"#.to_owned(),
            "https://giphy.com/gifs/un-chat-abc123",
            format!(r#""{GIF}""#),
        ),
        (
            r#"{"type":"chat","text":"vu","gif":"https://example.com/a.gif"}"#.to_owned(),
            "vu",
            "null".to_owned(),
        ),
    ] {
        me.page_says(&typed);
        assert_eq!(
            me.posted().await,
            format!(r#"{{"type":"chat","text":"{text}","gif":{gif}}}"#)
        );
        me.shown().await;
        pass(secs(0.8)).await;
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn what_others_say_is_cleaned_and_shown_with_their_name() {
    let mut me = Someone::guest().await;
    let long = "a".repeat(400);
    me.server.say(&[
        &format!(r#"{{"type":"chat","text":"a\nb :feu:","gif":"{GIF}","from":"Zoé"}}"#),
        r#"{"type":"chat","text":"vu","gif":"https://example.com/espion.gif","from":"Zoé"}"#,
        r#"{"type":"chat","text":"  ","gif":null,"from":"Zoé"}"#,
        r#"{"type":"chat","from":"Zoé"}"#,
        &format!(r#"{{"type":"chat","text":"{long}","from":"Zoé"}}"#),
    ]);
    // Shortcuts are the sender's business.
    for (text, gif) in [("a b :feu:", Some(GIF)), ("vu", None), (&long[..300], None)] {
        let shown_gif = gif.map_or("null".to_owned(), |g| format!(r#""{g}""#));
        assert_eq!(
            me.shown().await,
            format!(
                r#"{{"type":"chat","from":"Zoé","mine":false,"text":"{text}","gif":{shown_gif}}}"#
            )
        );
        assert_eq!(me.news().await, line("Zoé", false, text, gif));
    }
    me.nothing_more().await;
}

// ---- GIF search ----

#[tokio::test(start_paused = true)]
async fn without_a_gif_server_the_search_is_off() {
    let mut me = Someone::guest().await;
    me.page_says(r#"{"type":"gif-search","q":"chat","id":7}"#);
    assert_eq!(me.shown().await, r#"{"type":"gifs","id":7,"off":true}"#);
    me.page_says(r#"{"type":"gif-search"}"#);
    assert_eq!(me.shown().await, r#"{"type":"gifs","id":0,"off":true}"#);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn gifs_are_searched_and_filtered() {
    let mut me = Someone::new("Invite", false, true).await;
    me.join(&["Hote", "Invite"]).await;
    let small = "https://media.tenor.com/x/small.gif";
    me.server.serve_page(
        "/gif",
        200,
        &format!(
            r#"{{"results":[{{"gif":"{GIF}","preview":"{small}"}},{{"gif":"https://example.com/a.gif","preview":"{small}"}},{{"gif":"{GIF}","preview":"https://example.com/b.gif"}},{{"preview":"{small}"}},5]}}"#
        ),
    );
    me.page_says(r#"{"type":"gif-search","q":" chat & chien ","id":"a1"}"#);
    assert_eq!(
        me.shown().await,
        format!(
            r#"{{"type":"gifs","id":"a1","results":[{{"gif":"{GIF}","preview":"{small}"}},{{"gif":"{GIF}","preview":"{GIF}"}}]}}"#
        )
    );
    let asked = now(me.server.others.recv()).await.unwrap();
    assert_eq!(asked, "/gif?q=chat%20%26%20chien&lang=fr");

    for (status, body, outcome) in [
        (503, "", r#""off":true"#),
        (500, "<html>", r#""error":true"#),
        (200, "{}", r#""results":[]"#),
    ] {
        me.server.serve_page("/gif", status, body);
        me.page_says(r#"{"type":"gif-search","q":"x","id":2}"#);
        assert_eq!(
            me.shown().await,
            format!(r#"{{"type":"gifs","id":2,{outcome}}}"#)
        );
    }
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_newer_search_replaces_the_one_before() {
    let mut me = Someone::new("Invite", false, true).await;
    me.join(&["Hote", "Invite"]).await;
    for (q, id) in [("ch", 1), ("chat", 2)] {
        me.page_says(&format!(r#"{{"type":"gif-search","q":"{q}","id":{id}}}"#));
        now(me.server.others.recv()).await.unwrap();
    }
    // Answers both, if both still listen.
    me.server.serve_page("/gif", 200, r#"{"results":[]}"#);
    assert_eq!(me.shown().await, r#"{"type":"gifs","id":2,"results":[]}"#);
    me.nothing_more().await;
}
