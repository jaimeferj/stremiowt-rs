//! Torrents too slow for the film, with a streaming server of our own on a port of its own.

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use crate::harness::*;

const HASH: &str = "0123456789abcdef0123456789abcdef01234567";
const ADVICE: &str = "Choisissez une source avec plus de seeds 👤 (ou Real-Debrid).";

impl Someone {
    /// A chat line of ours alone, then the same as a toast.
    async fn is_told(&mut self, text: &str) {
        assert_eq!(
            self.shown().await,
            format!(
                r#"{{"type":"chat","from":"StremioWT","mine":false,"text":"{text} {ADVICE}","gif":null}}"#
            )
        );
        assert_eq!(
            self.shown().await,
            format!(r#"{{"type":"toast","text":"{text} {ADVICE}"}}"#)
        );
    }

    /// A guest stuck on file 3 of this torrent.
    async fn stuck(stats: &str) -> Self {
        let mut me = Someone::guest().await;
        me.server
            .serve_page(&format!("/{HASH}/3/stats.json"), 200, stats);
        me.page_says(&format!(r#"{{"type":"torrent","hash":"{HASH}","idx":3}}"#));
        me.page_says(r#"{"type":"buffer","on":true}"#);
        me.posted().await;
        me
    }
}

#[tokio::test(start_paused = true)]
async fn a_slow_torrent_is_told_once_after_three_checks() {
    // 7.2 GB over the usual two hours: 1 MB/s needed, and a fifth of it comes.
    let mut me = Someone::stuck(
        r#"{"downloadSpeed":200000.4,"streamLen":7200000000,"streamProgress":0.1,"peers":2,"downloaded":5}"#,
    )
    .await;
    let (slow, after) = flow(me.server.posted()).await;
    assert_eq!(
        slow,
        r#"{"type":"slow","speed":200000,"need":1000000,"peers":2}"#
    );
    assert!((10.0..15.5).contains(&after.as_secs_f64()), "{after:?}");
    for _ in 0..3 {
        assert_eq!(me.shown().await, "?duration");
    }
    me.is_told(
        "Ton téléchargement est trop lent pour ce film (195 Ko/s, il faut environ 977 Ko/s).",
    )
    .await;
    // As the relay does when nothing happens: a poll gives up after 40 s.
    me.server.say(&[]);
    pass(secs(30.0)).await;
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_real_length_of_the_film_counts() {
    // Enough for a film of ten hours.
    let mut me = Someone::stuck(
        r#"{"downloadSpeed":200000,"streamLen":7200000000,"streamProgress":0.1,"peers":2,"downloaded":5}"#,
    )
    .await;
    *me.page.duration.lock().unwrap() = 36_000_000.0;
    pass(secs(30.0)).await;
    assert!(me.server.posts.try_recv().is_err());
    // It was a short one after all.
    *me.page.duration.lock().unwrap() = 3_600_000.0;
    let (slow, _) = flow(me.server.posted()).await;
    assert_eq!(
        slow,
        r#"{"type":"slow","speed":200000,"need":2000000,"peers":2}"#
    );
}

#[tokio::test(start_paused = true)]
async fn a_dead_source_is_told_apart() {
    let mut me = Someone::stuck(r#"{"peers":0,"downloaded":0}"#).await;
    let (slow, _) = flow(me.server.posted()).await;
    assert_eq!(slow, r#"{"type":"slow","speed":0,"need":0,"peers":0}"#);
    me.is_told("Ta source ne trouve aucun peer : la vidéo ne peut pas démarrer.")
        .await;
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(line)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// In the program there is a secret in it.
#[tokio::test(start_paused = true)]
async fn the_address_of_the_streaming_server_is_not_in_the_log() {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .finish();
    let _log = tracing::subscriber::set_default(subscriber);
    let me = Someone::stuck("").await;
    // Not an answer in HTTP.
    me.server
        .serve_page(&format!("/{HASH}/3/stats.json"), 0, "");
    pass(secs(9.0)).await;
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("torrent speed: "), "{log}");
    assert!(!log.contains("127.0.0.1") && !log.contains(HASH), "{log}");
}

#[tokio::test(start_paused = true)]
async fn nothing_is_said_while_the_film_plays_or_is_nearly_there() {
    let slow = |progress: &str| {
        format!(
            r#"{{"downloadSpeed":1,"streamLen":7200000000,"streamProgress":{progress},"peers":0,"downloaded":5}}"#
        )
    };
    let mut me = Someone::stuck(&slow("0.98")).await;
    pass(secs(30.0)).await;
    assert!(me.server.posts.try_recv().is_err());

    // Two slow checks, then the player plays: counted again from nothing.
    let mut me = Someone::stuck(&slow("0.1")).await;
    pass(secs(9.0)).await;
    me.page_says(r#"{"type":"buffer","on":false}"#);
    me.posted().await;
    while me.server.others.try_recv().is_ok() {}
    pass(secs(20.0)).await;
    assert!(me.server.others.try_recv().is_err(), "asked for nothing");
    me.page_says(r#"{"type":"buffer","on":true}"#);
    me.posted().await;
    let (_, after) = flow(me.server.posted()).await;
    assert!((10.0..15.5).contains(&after.as_secs_f64()), "{after:?}");
}

#[tokio::test(start_paused = true)]
async fn a_new_torrent_makes_stremio_drop_the_old_one() {
    let mut me = Someone::guest().await;
    let other = HASH.replace('0', "f");
    let torrent =
        |hash: &str, idx: i32| format!(r#"{{"type":"torrent","hash":{hash},"idx":{idx}}}"#);
    me.page_says(&torrent(&format!("\"{HASH}\""), 0));
    // The next episode of the same torrent.
    me.page_says(&torrent(&format!("\"{HASH}\""), 1));
    settle().await;
    assert!(me.server.others.try_recv().is_err());
    me.page_says(&torrent(&format!("\"{other}\""), 0));
    assert_eq!(
        now(me.server.others.recv()).await.unwrap(),
        format!("/{HASH}/remove")
    );
    // A direct link.
    me.page_says(&torrent("null", 0));
    assert_eq!(
        now(me.server.others.recv()).await.unwrap(),
        format!("/{other}/remove")
    );
    // Not a hash: never put in an address.
    me.page_says(&torrent("\"../../x\"", 0));
    me.page_says(&torrent("null", 0));
    settle().await;
    assert!(me.server.others.try_recv().is_err());
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn someone_else_s_slow_torrent_is_shown_once_a_minute() {
    let mut me = Someone::guest().await;
    let slow = r#"{"type":"slow","speed":512000,"need":1572864,"peers":0,"from":"Zoe"}"#;
    me.server.say(&[slow, slow]);
    let text = "Zoe télécharge trop lentement (500 Ko/s, il faut environ 1,5 Mo/s) · aucune source jointe.";
    me.is_told(text).await;
    me.nothing_more().await;
    pass(secs(30.0)).await;
    me.server.say(&[]);
    pass(secs(29.0)).await;
    me.server.say(&[slow]);
    me.nothing_more().await;
    pass(secs(2.0)).await;
    me.server.say(&[slow]);
    me.is_told(text).await;
    // Everyone has their own minute.
    me.server
        .say(&[r#"{"type":"slow","speed":0,"need":0,"peers":0,"from":"Ana"}"#]);
    me.is_told("La source de Ana ne trouve aucun peer : sa vidéo ne peut pas démarrer.")
        .await;
    me.nothing_more().await;
}
