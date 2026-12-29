//! `subtitles.js` in the page of `page.mjs`, with the subtitles of `stremio.mjs`. The program's part is played here.

use std::time::Duration;

use tokio::time::sleep;
use wt_protocol::{Msg, json};

use super::page::{FILM, Room};

// As they are written in a script.
const VTT: &str = r"WEBVTT\n\n00:01.000 --> 00:02.000\nHola";
const SRT: &str = r"1\n00:00:01,000 --> 00:00:02,000\nHello";

impl Room {
    /// With a film open that has `inside` in it, and `lists` from the add-ons.
    async fn watching(inside: &str, lists: &str) -> Room {
        let mut room = Room::new().await;
        room.watch(FILM, inside, lists).await;
        room
    }

    async fn watch(&mut self, film: &str, inside: &str, lists: &str) {
        self.play(film).await;
        // The second after a reload, which nobody chose.
        let told = self.event().await;
        assert!(matches!(&*told, "open" | "need-sync"), "{told}");
        self.page.until("window.__wt.state()").await;
        let js = format!("stremio.lists = [{lists}]; stremio.open([{inside}]); 0");
        self.run(&js).await;
    }

    async fn run(&mut self, js: &str) -> String {
        let answer = self.page.run(js).await;
        assert!(!answer.starts_with("\"threw"), "{js}: {answer}");
        answer
    }

    /// Clicks a button of our part of the panel.
    async fn click(&mut self, text: &str) {
        self.run("document.getElementById('test')?.remove(); panel = window.__wt.subtitles(); panel.id = 'test'; document.body.append(panel)").await;
        self.run(&format!("button('{text}')")).await;
    }

    async fn gets(&self, msg: &Msg) {
        let msg = json::write_msg(msg).unwrap();
        self.eval(&format!("window.__wt.onNode({msg})")).await;
    }

    async fn gets_text(&self, text: &str) {
        let msg = "{type: 'subtitle-text', id: 'a', text:";
        self.eval(&format!("window.__wt.onNode({msg} '{text}'}})"))
            .await;
    }

    /// Now or in a moment.
    async fn reads(&mut self, text: &str) {
        let js = format!("document.body.textContent.includes({text:?})");
        self.page.until(&js).await;
    }

    /// How it went, as the program is told.
    async fn done(&mut self) -> String {
        let done = self.says("subtitle-done").await;
        assert_eq!(done.str("id"), Some("a"));
        let how = [done.str("how"), done.str("why")];
        how.into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

/// What the program tells the others about what was shared.
fn announced(shared: &Msg) -> Msg {
    let mut msg = Msg::typed("subtitle").with("id", "a").with("by", "Ana");
    for (key, value) in shared.iter() {
        if !matches!(key, "type" | "text") {
            msg.set(key, value.clone());
        }
    }
    msg.with("mine", false).with("back", false)
}

fn listed(id: &str, text: &str) -> String {
    format!("stremio.listed({{id: '{id}', vtt: '{text}'}})")
}

/// Somebody shares this one of an add-on.
async fn shared(id: &str, text: &str) -> Msg {
    let mut room = Room::watching("", &listed(id, text)).await;
    room.run("stremio.pick(stremio.lists[0])").await;
    room.click("Use my subtitle for everyone").await;
    announced(&room.says("subtitle-share").await)
}

#[tokio::test]
async fn sharing_each_kind() {
    let inside = "{id: 'EMBEDDED_1', lang: 'eng', label: 'SDH'}, {id: 'EMBEDDED_2', lang: 'fre', label: 'https://x/key'}";
    let addon =
        format!("stremio.listed({{id: '7', lang: 'spa', vtt: '{VTT}', original: '{SRT}'}})");
    let mut room = Room::watching(inside, &addon).await;
    room.click("Use my").await;
    room.reads("Choose a subtitle in Stremio first.").await;

    let start = r##"{"type":"subtitle-share","video":"#/player/series/tt0000009/tt0000009:1:1","length":120000"##;
    // The hashes are those of `sha256sum`. No address is in what is shared, not even as a name.
    for (choose, id, expected) in [
        (
            "stremio.pick(stremio.lists[0])",
            "https://key-of-an-account@subs.example/manifest.json_7",
            r#""kind":"text","name":"Subs","lang":"spa","itemHash":"8b28","textHash":"206d23f40fc452894d678f44c34a2d4ab96dfdb626cbcb9ff73fd7adddcbc31d","text":"WEBVTT\n\n00:01.000 --> 00:02.000\nHola"}"#,
        ),
        // Made on Windows, in the old letters of Western Europe.
        (
            r"stremio.drop('Mi peli.srt', [...'1\r\n00:00:01,000 --> 00:00:02,000 \r\nHola, señor\r\n\r\n\r\n\r\n'].map(c => c.charCodeAt()))",
            "LOCAL_0",
            r#""kind":"text","name":"Mi peli","lang":"","textHash":"dd2a6c5903237e2ca0641d87f4ca8ce353c9bcf132d789f51b6bfd9d9098bf69","text":"1\n00:00:01,000 --> 00:00:02,000\nHola, señor"}"#,
        ),
        (
            "stremio.pickInside({id: 'EMBEDDED_2'})",
            "EMBEDDED_2",
            r#""kind":"track","name":"","lang":"fre","at":1,"of":2}"#,
        ),
    ] {
        room.run(choose).await;
        room.page.until(&format!("stremio.inUse === '{id}'")).await;
        room.click("Use my").await;
        let msg = room.says("subtitle-share").await;
        let expected = json::parse_msg(&format!("{start},{expected}"))
            .unwrap()
            .unwrap();
        assert_eq!(msg, expected);
    }

    for (file, answer) in [
        ("'<html>'", "This subtitle could not be read."),
        (
            &*format!("'{SRT}' + 'x'.repeat(1 << 20)"),
            "This subtitle is too big to share.",
        ),
    ] {
        room.run(&format!(
            "stremio.drop('x.srt', new TextEncoder().encode({file}))"
        ))
        .await;
        room.page.until("stremio.inUse.startsWith('LOCAL') && stremio.inUse !== window.before && (window.before = stremio.inUse)").await;
        room.click("Use my").await;
        room.reads(answer).await;
    }
    room.silence().await;
}

#[tokio::test]
async fn the_same_one_in_their_own_list() {
    let msg = shared("7", VTT).await;
    let lists = [listed("8", SRT), listed("7", VTT), listed("9", SRT)].join(",");
    // The add-ons answer while the film already plays.
    let mut room = Room::watching("", "").await;
    // More files of their own than are read of the add-ons.
    room.run("for (const n of '12345') stremio.drop(n + '.srt', []); 0")
        .await;
    room.page.until("stremio.inUse === 'LOCAL_4'").await;
    room.gets(&msg).await;
    sleep(Duration::from_secs(1)).await;
    room.run(&format!(
        "late = [{lists}]; stremio.pick(late[0]); stremio.lists = late; 0"
    ))
    .await;

    let done = room.says("subtitle-done").await;
    assert_eq!(done.str("how"), Some("list"));
    // For whoever comes when the first one is gone.
    let text = done.str("text").unwrap();
    assert_eq!(text, VTT.replace(r"\n", "\n"));
    let seven = "stremio.inUse.endsWith('_7')";
    assert_eq!(
        room.run(&format!("[{seven}, stremio.local.length]")).await,
        "[true,5]"
    );
    // The others in the list have nothing to do with it.
    let asked = "[...new Set(stremio.asked.map(a => a.slice(-1)))]";
    assert_eq!(room.run(asked).await, r#"["7"]"#);
    room.reads("Ana shared a subtitle: English · Subs").await;

    // The way back, and forth.
    room.run("button('Back to mine')").await;
    room.says("subtitle-back").await;
    assert_eq!(room.run("stremio.inUse.slice(-2)").await, "\"_8\"");
    room.click("Use the one from Ana").await;
    assert_eq!(room.done().await, "list");
    assert_eq!(room.run(seven).await, "true");
    room.click("Back to mine").await;
    room.says("subtitle-back").await;
    room.click("Use the one from Ana").await;
    assert_eq!(room.done().await, "list");
    // Stremio's own menu is a way back too.
    room.run("stremio.pick(stremio.lists[2])").await;
    room.says("subtitle-back").await;
    sleep(Duration::from_secs(1)).await;
    assert_eq!(room.run("stremio.inUse.slice(-2)").await, "\"_9\"");
    room.silence().await;
}

#[tokio::test]
async fn an_add_on_with_addresses_for_names() {
    for of in [
        "id: 'https://subs.example/key/7'",
        "id: '7', origin: '//subs.example/key'",
        "id: '7', origin: 'https:/\\t/subs.example/key'",
        "id: '7', lang: '%2F%2fsubs.example/key'",
    ] {
        let mut room = Room::watching("", &format!("stremio.listed({{{of}, vtt: '{VTT}'}})")).await;
        room.run("stremio.pick(stremio.lists[0])").await;
        room.click("Use my").await;
        let msg = room.says("subtitle-share").await;
        assert_eq!(msg.get("itemHash"), None, "{of}");
        assert!(!json::write_msg(&msg).unwrap().contains("key"), "{of}");
        // It is found all the same.
        room.run("stremio.pick(null)").await;
        room.gets(&announced(&msg)).await;
        assert_eq!(room.says("subtitle-done").await.str("how"), Some("list"));
        room.silence().await;
    }
}

#[tokio::test]
async fn the_file_when_it_is_in_no_list() {
    let mut msg = shared("7", VTT).await;
    msg.set("length", 60_000);
    // Of the same add-on and with the same number, but it is another.
    let mut room = Room::watching("", &listed("7", SRT)).await;
    room.gets(&msg).await;
    room.says("subtitle-need").await;
    room.gets_text(VTT).await;
    assert_eq!(room.done().await, "file");
    let local = format!(r#"["LOCAL_0",[["Subs.vtt","{VTT}"]]]"#);
    assert_eq!(room.run("[stremio.inUse, stremio.local]").await, local);
    room.reads("Your copy of the film has another length").await;

    // The page begins again, as after leaving a room, and the program tells it again.
    room.link.reload();
    assert_eq!(room.event().await, "detached false");
    assert_eq!(room.event().await, "attached");
    room.gets(&msg).await;
    room.watch(FILM, "", "").await;
    room.says("subtitle-need").await;
    // The link was lost for a moment.
    room.gets(&msg).await;
    room.says("subtitle-need").await;
    room.gets(
        &json::parse_msg(r#"{"type":"subtitle-lost","id":"a"}"#)
            .unwrap()
            .unwrap(),
    )
    .await;
    assert_eq!(room.done().await, "no lost");
    room.reads("The subtitle from Ana could not be used. Nobody in the room can send it any more.")
        .await;
    room.click("Use the one from Ana").await;
    room.says("subtitle-need").await;
    room.gets_text(VTT).await;
    assert_eq!(room.done().await, "file");
    assert_eq!(room.run("[stremio.inUse, stremio.local]").await, local);

    // Shared by someone who has it from here: they have the same, and nothing is sent or changed.
    room.run("stremio.picks = []").await;
    room.gets(&msg.with("id", "b").with("by", "Bea")).await;
    let done = room.says("subtitle-done").await;
    assert_eq!(done.str("how"), Some("file"));
    assert_eq!(room.run("stremio.picks").await, "[]");
    room.reads("Bea shared a subtitle: you already have the same one.")
        .await;
    room.silence().await;
}

#[tokio::test]
async fn the_file_when_their_add_on_does_not_give_it() {
    let msg = shared("7", VTT).await;
    // To us, or to Stremio, or they had chosen it before and saw nothing.
    for trouble in [
        "stremio.files = {}",
        "stremio.hangs = true",
        "stremio.hangs = true; stremio.pick(stremio.lists[0])",
    ] {
        let mut room = Room::watching("", &listed("7", VTT)).await;
        room.run(trouble).await;
        room.gets(&msg).await;
        room.says("subtitle-need").await;
        room.gets_text(VTT).await;
        assert_eq!(room.done().await, "file");
        assert_eq!(room.run("stremio.inUse").await, "\"LOCAL_0\"");
        room.silence().await;
    }
}

#[tokio::test]
async fn one_inside_the_video() {
    let tracks = "{id: 'EMBEDDED_1', lang: 'eng'}, {id: 'EMBEDDED_2', lang: 'fre'}";
    let msg = Msg::typed("subtitle")
        .with("id", "a")
        .with("by", "Ana")
        .with("video", "#/player/series/tt0000009/tt0000009:1:1")
        .with("length", 120_000)
        .with("name", "")
        .with("lang", "fre")
        .with("kind", "track")
        .with("at", 1)
        .with("of", 2);
    let mut room = Room::watching(tracks, "").await;
    room.gets(&msg).await;
    assert_eq!(room.done().await, "inside");
    assert_eq!(room.run("stremio.inUse").await, "\"EMBEDDED_2\"");
    room.reads("Ana shared a subtitle: French").await;

    // Another copy, with the French one elsewhere or not at all.
    room.run(&format!(
        "stremio.open([{tracks}, {{id: 'EMBEDDED_3', lang: 'ger'}}]); 0"
    ))
    .await;
    assert_eq!(room.done().await, "inside");
    assert_eq!(room.run("stremio.inUse").await, "\"EMBEDDED_2\"");
    room.run("stremio.open([{id: 'EMBEDDED_1', lang: 'eng'}, {id: 'EMBEDDED_2', lang: 'ger'}]); 0")
        .await;
    assert_eq!(room.done().await, "no inside");
    assert_eq!(room.run("stremio.inUse").await, "null");
    room.reads("It is inside the video itself, and your two copies of the film are not the same.")
        .await;
    room.silence().await;
}

#[tokio::test]
async fn it_belongs_to_one_episode() {
    let msg = shared("7", VTT).await;
    let next = FILM.replace("%3A1%3A1", "%3A1%3A2");
    let list = listed("7", VTT);
    let mut room = Room::new().await;
    // Before the film is open.
    room.gets(&msg).await;
    room.watch(&next, "", &list).await;
    sleep(Duration::from_secs(1)).await;
    room.silence().await;
    room.watch(FILM, "", &list).await;
    assert_eq!(room.done().await, "list");
    room.watch(&next, "", &list).await;
    sleep(Duration::from_secs(1)).await;
    assert_eq!(room.run("stremio.inUse").await, "null");
    room.silence().await;

    // Who went back does not get it again by itself.
    room.gets(&msg.with("id", "b").with("back", true)).await;
    room.watch(FILM, "", &list).await;
    sleep(Duration::from_secs(1)).await;
    assert_eq!(room.run("stremio.inUse").await, "null");
    room.silence().await;
}

/// It comes from someone else's computer, who may want no good.
#[tokio::test]
async fn what_is_no_subtitle_is_not_used() {
    let msg = shared("7", VTT).await;
    let mut room = Room::watching("", &listed("8", SRT)).await;
    room.run("stremio.pick(stremio.lists[0])").await;
    for (text, honest) in [
        (format!("'{SRT}'"), false),
        (
            "'<script src=http://127.0.0.1:11470/x></script>'".into(),
            true,
        ),
        (r"'WEBVTT\n\nNOTE no time -->'".into(), true),
        (r"'WEBVTT\n\n00:01.000 --> garbage'".into(), true),
        (r"'WEBVTT\n\n00:01.000 --> 00:02.0garbage'".into(), true),
        (r"'[Events]\nDialogue: 0,0:00:01.00,garbage'".into(), true),
        (format!("'{SRT}\\n\\n\\n\\n'"), true),
        (format!("'{SRT}\\0'"), true),
        (format!("'{SRT}' + 'x'.repeat(1 << 20)"), true),
        ("{length: 3}".into(), true),
    ] {
        room.run(&format!("text = {text}; hash = null; crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)).then(h => hash = [...new Uint8Array(h)].map(b => b.toString(16).padStart(2, '0')).join('')); 0")).await;
        room.page.until("hash").await;
        let hash = room.run("hash").await.replace('"', "");
        let mut msg = msg.clone();
        if honest {
            msg.set("textHash", hash);
        }
        // Each is a new one for the page.
        room.gets(&msg.clone().with("id", "other")).await;
        room.gets(&msg.with("name", "../../x")).await;
        room.says("subtitle-need").await;
        room.eval("window.__wt.onNode({type: 'subtitle-text', id: 'a', text})")
            .await;
        assert_eq!(room.done().await, "no format", "{text}");
    }
    room.reads("The subtitle from Ana could not be used. This subtitle could not be read.")
        .await;
    let theirs =
        "[stremio.local, stremio.inUse.slice(-2), stremio.asked.every(a => a.endsWith('8'))]";
    assert_eq!(room.run(theirs).await, r#"[[],"_8",true]"#);
    room.silence().await;
}

#[tokio::test]
async fn what_they_had_when_it_does_not_load() {
    let msg = shared("7", VTT).await;
    let mut room = Room::watching("", &listed("8", SRT)).await;
    room.run("stremio.pick(stremio.lists[0]); stremio.refuses = true")
        .await;
    room.gets(&msg).await;
    room.says("subtitle-need").await;
    room.gets_text(VTT).await;
    assert_eq!(room.done().await, "no player");
    assert_eq!(room.run("stremio.inUse.slice(-2)").await, "\"_8\"");
    room.reads("The subtitle from Ana could not be used. Stremio did not accept it.")
        .await;
    room.silence().await;
}

#[tokio::test]
async fn what_they_choose_while_it_loads() {
    let msg = shared("7", VTT).await;
    let (seven, eight, nine) = (listed("7", VTT), listed("8", SRT), listed("9", SRT));
    let choose = "() => stremio.pick(stremio.lists[0])";
    for (lists, chosen, file) in [
        // It is in their list, and takes long.
        (
            [eight.clone(), nine.clone(), seven].join(","),
            format!("stremio.hangs = true; setTimeout({choose}, 1000)"),
            false,
        ),
        // It came as a file and just appeared.
        (
            [eight, nine].join(","),
            format!("stremio.then = {choose}"),
            true,
        ),
    ] {
        let mut room = Room::watching("", &lists).await;
        room.run("stremio.pick(stremio.lists[1]); 0").await;
        room.page.until("stremio.inUse.endsWith('_9')").await;
        sleep(Duration::from_millis(100)).await;
        room.run(&format!("{chosen}; 0")).await;
        room.gets(&msg).await;
        if file {
            room.says("subtitle-need").await;
            room.gets_text(VTT).await;
        }
        // Longer than we wait for one to load.
        sleep(Duration::from_secs(7)).await;
        assert_eq!(room.run("stremio.inUse.slice(-2)").await, "\"_8\"");
        room.says("subtitle-back").await;
        room.silence().await;
        // The one of the room is still there for them.
        room.run("stremio.hangs = false").await;
        room.click("Use the one from Ana").await;
        let how = if file { "file" } else { "list" };
        assert_eq!(room.done().await, how);
    }
}

#[tokio::test]
async fn gone_for_a_moment_when_the_time_is_up() {
    let mut room = Room::watching("", &listed("7", VTT)).await;
    // Stremio changes in steps: for a moment none is chosen, just when we give up. Nobody chose that.
    room.run("stremio.hangs = true; { const pick = stremio.pick; stremio.pick = track => { stremio.pick = pick; stremio.pick(track); setTimeout(() => stremio.pick(null), 4900); setTimeout(() => stremio.pick(track), 5150); }; } 0")
        .await;
    room.gets(&shared("7", VTT).await).await;
    room.says("subtitle-need").await;
    room.gets_text(VTT).await;
    assert_eq!(room.done().await, "file");
}

#[tokio::test]
async fn whoever_shares_hears_how_it_went() {
    let mut room = Room::watching("", &listed("7", VTT)).await;
    room.run("stremio.pick(stremio.lists[0])").await;
    room.click("Use my").await;
    let msg = announced(&room.says("subtitle-share").await).with("mine", true);
    room.gets(&msg).await;
    room.reads("Subtitle shared with the room.").await;
    for (from, how) in [
        ("Bea", "how: 'list'"),
        ("Cleo", "how: 'file'"),
        ("Dan", "how: 'no', why: 'inside'"),
        ("Eve", "how: 'silent'"),
    ] {
        room.eval(&format!(
            "window.__wt.onNode({{type: 'subtitle-got', id: 'a', from: '{from}', {how}}})"
        ))
        .await;
    }
    for text in [
        "Bea, Cleo: same subtitle as you",
        "Dan could not use your subtitle. It is inside the video itself",
        "Eve could not use your subtitle. Their program does not know shared subtitles.",
    ] {
        room.reads(text).await;
    }
    room.click("Use my").await;
    room.says("subtitle-share").await;
    room.reads("The room uses your subtitle: English · Subs")
        .await;
    assert_eq!(room.run("stremio.picks.length").await, "1");
    room.silence().await;
}
