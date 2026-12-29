//! A subtitle one person shares with the room.

use wt_protocol::{Msg, json};

use crate::harness::*;

const HASHES: &str = r#""itemHash":"1f2e""#;

/// What our page says when somebody shares `text`.
fn share(text: &str) -> String {
    let msg = Msg::typed("subtitle-share")
        .with("video", "#/player/movie/tt9/tt9")
        .with("length", 60_000)
        .with("name", "Un film.srt")
        .with("lang", "fre")
        .with("kind", "text")
        .with("itemHash", "1f2e")
        .with("textHash", "ab".repeat(32))
        .with("text", text);
    json::write_msg(&msg).unwrap()
}

/// The announcement as `from` hears it, with what the tests do not know in advance as `*`.
fn announced(by: &str, to: &str) -> String {
    let text_hash = "ab".repeat(32);
    format!(
        r##"{{"type":"rs-subtitle","id":"*","seq":*,"by":"{by}","to":{to},"video":"#/player/movie/tt9/tt9","length":60000,"name":"Un film.srt","lang":"fre","kind":"text",{HASHES},"textHash":"{text_hash}"}}"##
    )
}

fn for_page(by: &str, mine: bool, back: bool) -> String {
    announced(by, "null")
        .replace("rs-subtitle", "subtitle")
        .replace('}', &format!(r#","mine":{mine},"back":{back}}}"#))
}

/// The same with `*` for the id and the number of the announcement, and the id.
fn starred(msg: &str) -> (String, String) {
    let parsed = json::parse_msg(msg).unwrap().unwrap();
    let id = parsed.str("id").unwrap().to_owned();
    let mut starred = msg.replace(&id, "*");
    if let Some(seq) = parsed.get("seq") {
        let seq = seq.to_f64().unwrap().to_string();
        starred = starred.replace(&format!(r#""seq":{seq}"#), r#""seq":*"#);
    }
    (starred, id)
}

fn from(msg: &str, who: &str) -> String {
    format!(r#"{},"from":"{who}"}}"#, msg.strip_suffix('}').unwrap())
}

/// Hands the next thing `a` posts to `b`, as the relay does.
async fn carry(a: &mut Someone, b: &Someone) -> String {
    let msg = a.posted().await;
    let name = a.session.state().name;
    b.server.say(&[&from(&msg, &name)]);
    starred(&msg).0
}

/// Text that hardly gets smaller: 23 pieces.
fn long_text() -> String {
    let mut x: u32 = 7;
    let mut text = String::new();
    while text.len() < 160_000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        text.push(char::from(b' ' + (x % 95) as u8));
    }
    // What `readable` would take for an escape.
    text.replace('\\', "/")
}

/// "Hote" shared `text`, and "Invite" has heard of it.
async fn shared(text: &str) -> (Someone, Someone, String) {
    let mut host = Someone::host_of(&["Hote", "Invite"]).await;
    let mut guest = Someone::guest().await;
    host.page_says(&share(text));
    let (shown, id) = starred(&host.shown().await);
    assert_eq!(shown, for_page("Hote", true, false));
    assert_eq!(carry(&mut host, &guest).await, announced("Hote", "null"));
    assert_eq!(
        starred(&guest.shown().await).0,
        for_page("Hote", false, false)
    );
    assert_eq!(
        carry(&mut guest, &host).await,
        r#"{"type":"rs-subtitle-got","id":"*","how":"heard","why":null}"#
    );
    host.nothing_more().await;
    guest.nothing_more().await;
    (host, guest, id)
}

/// A host asks its page for the position every five seconds.
async fn told(me: &mut Someone) -> String {
    loop {
        let (msg, _) = flow(me.log.recv()).await;
        match msg.unwrap() {
            question if question.starts_with('?') => {}
            msg => return msg,
        }
    }
}
async fn told_nothing_in(me: &mut Someone, seconds: f64) {
    pass(secs(seconds)).await;
    while let Ok(msg) = me.log.try_recv() {
        assert!(msg.starts_with('?'), "{msg}");
    }
    me.nothing_more().await;
}

fn got(id: &str, how: &str) -> String {
    format!(r#"{{"type":"rs-subtitle-got","id":"{id}","how":"{how}","why":null}}"#)
}
fn done(id: &str, how: &str, text: &str) -> String {
    format!(r#"{{"type":"subtitle-done","id":"{id}","how":"{how}","text":"{text}"}}"#)
}
fn get(to: &str, next: u32) -> String {
    format!(r#"{{"type":"rs-subtitle-get","id":"*","to":"{to}","next":{next}}}"#)
}

#[tokio::test(start_paused = true)]
async fn found_in_the_other_list_no_text_travels() {
    let (mut host, mut guest, id) = shared("texte").await;
    guest.page_says(&done(&id, "list", "texte"));
    assert_eq!(carry(&mut guest, &host).await, starred(&got(&id, "list")).0);
    assert_eq!(
        host.shown().await,
        format!(r#"{{"type":"subtitle-got","id":"{id}","from":"Invite","how":"list","why":null}}"#)
    );
    // And nobody is said to have been silent.
    told_nothing_in(&mut host, 20.0).await;
    guest.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_text_comes_in_pieces_when_it_is_asked_for() {
    let text = long_text();
    let (mut host, mut guest, id) = shared(&text).await;
    let need = format!(r#"{{"type":"subtitle-need","id":"{id}"}}"#);
    guest.page_says(&need);
    guest.page_says(&need);
    assert_eq!(carry(&mut guest, &host).await, get("Hote", 0));
    let mut pieces = 0;
    for asked in [16, 32] {
        while pieces < asked.min(23) {
            let piece = host.posted().await;
            assert!(piece.len() <= 8192);
            let start = format!(r#"{{"type":"rs-subtitle-part","id":"{id}","n":{pieces},"of":23,"#);
            assert!(piece.starts_with(&start), "{}", &piece[..100]);
            guest.server.say(&[&from(&piece, "Hote")]);
            pieces += 1;
        }
        host.nothing_more().await;
        if asked == 16 {
            assert_eq!(carry(&mut guest, &host).await, get("Hote", 16));
        }
    }
    let msg = now(guest.log.recv()).await.unwrap();
    let msg = json::parse_msg(&msg).unwrap().unwrap();
    assert_eq!(msg.kind(), Some("subtitle-text"));
    assert!(msg.str("text") == Some(&text));
    guest.page_says(&format!(
        r#"{{"type":"subtitle-done","id":"{id}","how":"file"}}"#
    ));
    assert_eq!(guest.posted().await, got(&id, "file"));
    // After a reload it is still at hand.
    guest.page_says(&need);
    assert!(guest.shown().await.contains("subtitle-text"));
    guest.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_does_not_wait_for_the_whole_text() {
    let (mut host, _guest, id) = shared(&long_text()).await;
    host.server
        .say(&[&from(&get("Hote", 0).replace('*', &id), "Invite")]);
    assert!(host.posted().await.contains(r#""n":0,"#));
    // Not even for one piece that gets stuck.
    host.server.next_posts(&[PostFate::NeverAnswered]);
    assert!(host.posted().await.contains(r#""n":1,"#));
    let pause = r#"{"type":"pause","time":1}"#;
    host.page_says(pause);
    assert_eq!(host.posted().await, pause);
}

#[tokio::test(start_paused = true)]
async fn a_lost_piece_is_asked_for_again() {
    let (mut host, mut guest, id) = shared(&long_text()).await;
    guest.page_says(&format!(r#"{{"type":"subtitle-need","id":"{id}"}}"#));
    assert_eq!(carry(&mut guest, &host).await, get("Hote", 0));
    for n in 0..16 {
        let piece = host.posted().await;
        if n != 3 {
            guest.server.say(&[&from(&piece, "Hote")]);
        }
    }
    guest.nothing_more().await;
    let (again, after) = flow(guest.server.posted()).await;
    assert_eq!(starred(&again).0, get("Hote", 3));
    assert!((4.9..5.3).contains(&after.as_secs_f64()), "{after:?}");
    host.server.say(&[&from(&again, "Invite")]);
    for n in 3..19 {
        let piece = host.posted().await;
        assert!(piece.contains(&format!(r#""n":{n},"#)), "{}", &piece[..100]);
        guest.server.say(&[&from(&piece, "Hote")]);
    }
    assert_eq!(starred(&guest.posted().await).0, get("Hote", 19));
}

#[tokio::test(start_paused = true)]
async fn the_next_one_who_has_it_is_asked_and_then_it_is_lost() {
    let (_host, mut guest, id) = shared("texte").await;
    guest.server.say(&[
        r#"{"type":"presence","event":"join","who":"Zoe","members":["Hote","Invite","Zoe"]}"#,
        &from(&got(&id, "list"), "Zoe"),
    ]);
    assert!(guest.posted().await.contains(r#""type":"info""#));
    for _ in 0..2 {
        guest.shown().await;
    }
    guest.page_says(&format!(r#"{{"type":"subtitle-need","id":"{id}"}}"#));
    assert_eq!(starred(&guest.posted().await).0, get("Hote", 0));
    // Only the one who was asked is listened to.
    let piece = format!(
        r#"{{"type":"rs-subtitle-part","id":"{id}","n":0,"of":1,"data":"AAAA","from":"Zoe"}}"#
    );
    guest.server.say(&[&piece]);
    for who in ["Zoe", "Hote"] {
        let (ask, after) = flow(guest.server.posted()).await;
        assert_eq!(starred(&ask).0, get(who, 0));
        assert!((4.9..5.3).contains(&after.as_secs_f64()), "{after:?}");
    }
    let lost = format!(r#"{{"type":"subtitle-lost","id":"{id}"}}"#);
    assert_eq!(flow(guest.log.recv()).await.0.unwrap(), lost);

    // With nobody left who has it, there is nothing to wait for.
    guest.server.say(&[
        r#"{"type":"presence","event":"leave","who":"Hote","members":["Invite","Zoe"]}"#,
        r#"{"type":"presence","event":"leave","who":"Zoe","members":["Invite"]}"#,
    ]);
    for _ in 0..4 {
        guest.shown().await;
    }
    guest.page_says(&format!(r#"{{"type":"subtitle-need","id":"{id}"}}"#));
    assert_eq!(guest.shown().await, lost);
    guest.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_text_that_cannot_be_read_is_lost() {
    let (_host, mut guest, id) = shared("texte").await;
    guest.page_says(&format!(r#"{{"type":"subtitle-need","id":"{id}"}}"#));
    guest.posted().await;
    let piece = |n: &str, data: &str| {
        format!(r#"{{"type":"rs-subtitle-part","id":"{id}",{n},"data":"{data}","from":"Hote"}}"#)
    };
    guest.server.say(&[
        &piece(r#""n":1,"of":1"#, "AAAA"),
        &piece(r#""n":-1,"of":1"#, "AAAA"),
        &piece(r#""n":0,"of":2000000000"#, "AAAA"),
        &piece(r#""n":0,"of":1"#, &"A".repeat(8000)),
        &piece(r#""n":0"#, "AAAA"),
    ]);
    guest.nothing_more().await;
    guest.server.say(&[&piece(r#""n":0,"of":1"#, "AAAA")]);
    assert!(guest.shown().await.contains("subtitle-lost"));
    guest.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_newcomer_hears_of_it_from_whoever_shared_it() {
    let (mut host, mut guest, id) = shared("texte").await;
    guest.page_says(&done(&id, "list", "texte"));
    assert_eq!(carry(&mut guest, &host).await, starred(&got(&id, "list")).0);
    host.shown().await;
    let joined =
        r#"{"type":"presence","event":"join","who":"Zoe","members":["Hote","Invite","Zoe"]}"#;
    for me in [&mut host, &mut guest] {
        me.server.say(&[joined]);
        for _ in 0..2 {
            me.shown().await;
        }
        assert!(me.posted().await.contains(r#""type":"info""#));
    }
    let again = host.posted().await;
    assert_eq!(starred(&again), (announced("Hote", r#""Zoe""#), id.clone()));
    // Who has it already does not answer to what was said to someone else.
    guest.server.say(&[&from(&again, "Hote")]);
    guest.nothing_more().await;

    // Whoever shared it has gone: someone who got it says it, and still whose it was.
    let there = r#"["Invite","Yan","Zoe"]"#;
    guest.server.say(&[
        r#"{"type":"presence","event":"leave","who":"Hote","members":["Invite","Zoe"]}"#,
        &from(&got(&id, "file"), "Zoe"),
        &format!(r#"{{"type":"presence","event":"join","who":"Yan","members":{there}}}"#),
    ]);
    for _ in 0..4 {
        guest.shown().await;
    }
    assert!(guest.posted().await.contains(r#""type":"info""#));
    assert_eq!(
        starred(&guest.posted().await).0,
        announced("Hote", r#""Yan""#)
    );
    // That one was not ours: nobody is told who stays silent.
    told_nothing_in(&mut guest, 20.0).await;
}

#[tokio::test(start_paused = true)]
async fn whoever_says_nothing_does_not_know_shared_subtitles() {
    let mut host = Someone::host_of(&["Hote", "Invite", "Zoe"]).await;
    host.page_says(&share("texte"));
    let (_, id) = starred(&host.shown().await);
    host.posted().await;
    host.server.say(&[&from(&got(&id, "heard"), "Zoe")]);
    let silent = |who: &str| {
        format!(r#"{{"type":"subtitle-got","id":"{id}","from":"{who}","how":"silent","why":null}}"#)
    };
    let (shown, after) = flow(told(&mut host)).await;
    assert_eq!(shown, silent("Invite"));
    assert!((14.9..15.3).contains(&after.as_secs_f64()), "{after:?}");
    told_nothing_in(&mut host, 20.0).await;

    // The same for someone who comes later, unless they leave first.
    for (who, leaves) in [("Yan", false), ("Xavi", true)] {
        host.server.say(&[&format!(
            r#"{{"type":"presence","event":"join","who":"{who}","members":["Hote","{who}"]}}"#
        )]);
        for _ in 0..2 {
            told(&mut host).await;
            host.posted().await;
        }
        if leaves {
            host.server.say(&[&format!(
                r#"{{"type":"presence","event":"leave","who":"{who}","members":["Hote"]}}"#
            )]);
            for _ in 0..2 {
                told(&mut host).await;
            }
            told_nothing_in(&mut host, 20.0).await;
        } else {
            assert_eq!(told(&mut host).await, silent(who));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_reloaded_page_is_told_again_and_what_this_person_chose() {
    let (mut host, mut guest, id) = shared("texte").await;
    guest.page_says(&format!(r#"{{"type":"subtitle-back","id":"{id}"}}"#));
    guest.nothing_more().await;
    for (me, mine, back) in [(&mut host, true, false), (&mut guest, false, true)] {
        me.attach();
        assert!(me.shown().await.contains(r#""type":"status""#));
        assert_eq!(starred(&me.shown().await).0, for_page("Hote", mine, back));
        me.nothing_more().await;
    }
    // Whoever takes it after all has it again after the next reload.
    guest.page_says(&done(&id, "list", "texte"));
    assert_eq!(guest.posted().await, got(&id, "list"));
    guest.attach();
    guest.shown().await;
    assert_eq!(
        starred(&guest.shown().await).0,
        for_page("Hote", false, false)
    );
}

#[tokio::test(start_paused = true)]
async fn the_last_one_shared_counts() {
    let (mut host, mut guest, id) = shared("texte").await;
    // Shared by the other one, right after ours and by a clock that is behind.
    guest.page_says(&share("autre"));
    let second = guest.posted().await;
    assert_eq!(starred(&second).0, announced("Invite", "null"));
    host.server.say(&[&from(&second, "Invite")]);
    assert_eq!(
        starred(&host.shown().await).0,
        for_page("Invite", false, false)
    );
    let first = announced("Hote", r#""Hote""#)
        .replacen('*', &id, 1)
        .replace('*', "5");
    assert!(host.posted().await.contains("heard"));
    host.server.say(&[&from(&first, "Invite")]);
    host.nothing_more().await;

    // Said again to us: only the answer is said again.
    let (_, id) = starred(&second);
    host.page_says(&done(&id, "file", "autre"));
    assert_eq!(host.posted().await, got(&id, "file"));
    host.server.say(&[&from(&second, "Invite")]);
    assert_eq!(host.posted().await, got(&id, "file"));
    host.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn what_is_not_a_subtitle_is_dropped() {
    let mut me = Someone::guest().await;
    let good = announced("Hote", "null")
        .replacen('*', "0123456789abcdef", 1)
        .replace('*', "5");
    for (part, bad) in [
        ("0123456789abcdef", "../../x"),
        (r#""seq":5"#, r#""seq":"x""#),
        // Nobody could share anything after this one.
        (r#""seq":5"#, r#""seq":7e28"#),
        ("#/player/movie/tt9/tt9", "https://elsewhere.example/"),
        (r#""kind":"text""#, r#""kind":"program""#),
        (r#""length":60000"#, r#""length":"x""#),
        (&"ab".repeat(32), "ab"),
    ] {
        assert!(good.contains(part), "{part}");
        me.server.say(&[&from(&good.replace(part, bad), "Hote")]);
    }
    // What our page believes, because only we say it.
    for kind in ["subtitle", "subtitle-text", "subtitle-lost", "subtitle-got"] {
        let msg = good.replace("rs-subtitle", kind);
        me.server.say(&[&from(&msg, "Hote")]);
    }
    me.page_says(r#"{"type":"subtitle-share","text":"x"}"#);
    me.page_says(&share(&"x".repeat((1 << 20) + 1)));
    me.nothing_more().await;

    // An address does not get through, and whoever says it first is whose it is.
    let odd = good
        .replace("Un film.srt", "https://user:key@elsewhere.example/a.srt")
        .replace(
            r#""itemHash":"1f2e""#,
            r#""itemHash":"https://elsewhere.example/""#,
        )
        .replace(r#""by":"Hote""#, r#""by":"Zoe""#);
    me.server.say(&[&from(&odd, "Hote")]);
    let shown = me.shown().await;
    assert!(!shown.contains("://"), "{shown}");
    assert!(shown.contains(r#""by":"Hote""#), "{shown}");
}

#[tokio::test(start_paused = true)]
async fn no_address_leaves_with_what_we_share() {
    let mut me = Someone::guest().await;
    let msg = share("texte")
        .replace("Un film.srt", "http://127.0.0.1:11470/subtitles.vtt")
        .replace(
            r#""lang""#,
            r#""url":"https://user:key@addon.example/","lang""#,
        );
    me.page_says(&msg);
    let posted = me.posted().await;
    assert!(posted.contains(r#""name":"","#), "{posted}");
    assert!(
        !posted.contains("://") && !posted.contains("texte"),
        "{posted}"
    );
}
