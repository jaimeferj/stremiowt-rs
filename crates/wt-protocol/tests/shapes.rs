//! Key order and value forms of the messages, as text on the wire.

use wt_protocol::json::write_msg;
use wt_protocol::room::{Compat, ListFilm, Spin, SpinItem, Subtitle, SubtitleSource};
use wt_protocol::{Msg, json, page, room};

fn text(m: &Msg) -> String {
    write_msg(m).unwrap()
}
fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn playback() {
    let state = json::parse_msg(
        r##"{"hash":"#/player/a","v5":"x","paused":false,"time":1234.5,"length":null}"##,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        text(&room::sync(state.clone(), true)),
        r##"{"hash":"#/player/a","v5":"x","paused":false,"time":1234.5,"length":null,"type":"sync","force":true}"##
    );
    assert_eq!(
        text(&room::go(true, None, None)),
        r#"{"type":"go","paused":true}"#
    );
    assert_eq!(
        text(&room::go(false, Some(&state), None)),
        r##"{"type":"go","paused":false,"time":1234.5,"hash":"#/player/a"}"##
    );
    assert_eq!(
        text(&page::received_at(
            room::go(false, Some(&state), Some(42000.0)),
            7
        )),
        r##"{"type":"go","paused":false,"time":42000,"hash":"#/player/a","exact":true,"receivedAt":7}"##
    );
    assert_eq!(
        text(&room::go(false, None, Some(1.5))),
        r#"{"type":"go","paused":false,"time":1.5,"exact":true}"#
    );
    assert_eq!(
        text(&room::wait(
            &names(&["Ana", "Zoé"]),
            Msg::new().with("Zoé", 40)
        )),
        r#"{"type":"wait","names":["Ana","Zo\u00E9"],"progress":{"Zo\u00E9":40}}"#
    );
    assert_eq!(
        text(&room::slow(1e6, 2_345_678.0, 3)),
        r#"{"type":"slow","speed":1000000,"need":2345678,"peers":3}"#
    );
    assert_eq!(text(&room::admin(false)), r#"{"type":"admin","on":false}"#);
}

#[test]
fn people() {
    assert_eq!(
        text(&room::presence(true, "Ana", &names(&["Ana"]))),
        r#"{"type":"presence","event":"join","who":"Ana","members":["Ana"]}"#
    );
    assert_eq!(
        text(&room::chat("hi", None)),
        r#"{"type":"chat","text":"hi","gif":null}"#
    );
    assert_eq!(
        text(&room::rating("tt1", "T", 3.5)),
        r#"{"type":"rating","imdb":"tt1","title":"T","rating":3.5}"#
    );
    assert_eq!(
        text(&page::status("ABC", true, &names(&["Ana"]), false, true)),
        r#"{"type":"status","room":"ABC","connected":true,"members":["Ana"],"admin":false,"host":true}"#
    );
    assert_eq!(
        text(&page::gifs(3.into(), page::Gifs::Off)),
        r#"{"type":"gifs","id":3,"off":true}"#
    );
}

#[test]
fn roulette() {
    let spin = room::roulette_spin(&Spin {
        round: 2,
        by: "Ana".into(),
        mode: "classic".into(),
        reels: vec![vec![1, 0]],
        picks: vec![0],
        common: names(&["Drama"]),
        source: "taste".into(),
        compat: vec![Compat {
            a: "A".into(),
            b: "B".into(),
            pct: 80,
        }],
        items: vec![SpinItem {
            id: "tt1".into(),
            name: "x".repeat(70),
            genres: names(&["a", "b", "c", "d"]),
            rating: 7.25,
            ..Default::default()
        }],
        ..Default::default()
    });
    let expected = format!(
        concat!(
            r#"{{"type":"roulette-spin","round":2,"by":"Ana","mode":"classic","battle":false,"mystery":false,"reels":[[1,0]],"picks":[0],"#,
            r#""eliminated":[],"winner":0,"common":["Drama"],"source":"taste","compat":[{{"a":"A","b":"B","pct":80}}],"fits":null,"vetoUsed":[],"#,
            r#""items":[{{"id":"tt1","name":"{}","year":null,"poster":null,"genres":["a","b","c"],"rating":7.2,"trailer":null}}]}}"#
        ),
        "x".repeat(60)
    );
    assert_eq!(text(&spin), expected);
    let mine = text(&page::roulette_spin(
        &spin,
        true,
        false,
        page::RouletteStats {
            picks: 1,
            good: 2,
            rated: 3,
        },
    ));
    assert!(
        mine.ends_with(r#","host":true,"vetoLeft":false,"stats":{"picks":1,"good":2,"rated":3}}"#),
        "{mine}"
    );

    let list = room::roulette_list(
        &[ListFilm {
            id: "tt2".into(),
            minutes: 90,
            by: Some("Ana".into()),
            ..Default::default()
        }],
        50,
        Some("full"),
    );
    assert_eq!(
        text(&page::roulette_list(&list, false)),
        r#"{"type":"roulette-list","films":[{"id":"tt2","name":null,"year":null,"poster":null,"genres":[],"rating":0,"minutes":90,"trailer":null,"by":"Ana"}],"max":50,"note":"full","host":false}"#
    );
    assert_eq!(
        text(&room::roulette_votes(1, 2, 0, None)),
        r#"{"type":"roulette-votes","round":1,"yes":2,"no":0,"result":null}"#
    );
}

/// Ours: `docs/adr/roulette-together.md`.
#[test]
fn the_roulette_together() {
    let film = |id: &str| SpinItem {
        id: id.into(),
        ..Default::default()
    };
    let spin = room::roulette_spin(&Spin {
        items: vec![film("tt1"), film("tt2")],
        ..Default::default()
    });
    let mixed = room::rs_roulette_spin(&spin, |id| id == "tt2");
    let as_the_original = text(&spin)
        .replacen("roulette-spin", "rs-roulette-spin", 1)
        .replace(r#""trailer":null}]"#, r#""trailer":null,"series":true}]"#);
    assert_eq!(text(&mixed), as_the_original);
    assert_eq!(
        text(&room::rs_roulette_open("tt2", Some("Les Voisins"))),
        r#"{"type":"rs-roulette-open","id":"tt2","name":"Les Voisins"}"#
    );

    let chosen = r#"{"type":"roulette","from":"Ana","mode":"horror","mystery":true,"source":"list","genres":["Drama"]}"#;
    let chosen = json::parse_msg(chosen).unwrap().unwrap();
    assert_eq!(
        text(&room::rs_roulette_start(&chosen)),
        r#"{"type":"rs-roulette-start","mode":"horror","mystery":true,"source":"list","genres":["Drama"]}"#
    );

    let series = ListFilm {
        id: "tt2".into(),
        by: Some("Ana".into()),
        ..Default::default()
    };
    let written = concat!(
        r#"[{"id":"tt2","name":null,"year":null,"poster":null,"#,
        r#""genres":[],"rating":0,"minutes":0,"trailer":null,"by":"Ana"}]"#
    );
    let part = room::rs_roulette_list(12, std::slice::from_ref(&series), true);
    assert_eq!(
        text(&part),
        format!(r#"{{"type":"rs-roulette-list","at":12,"series":{written},"more":true}}"#)
    );
    assert_eq!(
        text(&page::rs_roulette(true, true, room::listed(&[series]))),
        format!(r#"{{"type":"rs-roulette","start":true,"series":true,"items":{written}}}"#)
    );
}

#[test]
fn a_shared_subtitle() {
    let text_hash = "ab".repeat(32);
    let mut subtitle = Subtitle {
        id: "0123456789abcdef".into(),
        seq: 1_798_500_000,
        by: "Zoé".into(),
        video: "#/player/series/tt0000009/tt0000009:1:1".into(),
        length: 2_700_000.0,
        name: "Some subtitle.srt".into(),
        lang: "spa".into(),
        source: SubtitleSource::Text {
            item_hash: Some("1f2e".into()),
            text_hash: text_hash.clone(),
        },
    };
    let start = |kind: &str, to: &str| {
        format!(
            r##"{{"type":"{kind}","id":"0123456789abcdef","seq":1798500000,"by":"Zo\u00E9","to":{to},"video":"#/player/series/tt0000009/tt0000009:1:1","length":2700000,"name":"Some subtitle.srt","lang":"spa","##
        )
    };
    let hashes = format!(r#""kind":"text","itemHash":"1f2e","textHash":"{text_hash}""#);
    assert_eq!(
        text(&room::subtitle(&subtitle, None)),
        format!("{}{hashes}}}", start("rs-subtitle", "null"))
    );
    assert_eq!(
        text(&page::subtitle(&subtitle, true, false)),
        format!(
            r#"{}{hashes},"mine":true,"back":false}}"#,
            start("subtitle", "null")
        )
    );
    subtitle.source = SubtitleSource::Track { at: 1, of: 3 };
    assert_eq!(
        text(&room::subtitle(&subtitle, Some("Ana"))),
        format!(
            r#"{}"kind":"track","at":1,"of":3}}"#,
            start("rs-subtitle", r#""Ana""#)
        )
    );
    assert_eq!(
        text(&room::subtitle_get("7", "Ana", 16)),
        r#"{"type":"rs-subtitle-get","id":"7","to":"Ana","next":16}"#
    );
    assert_eq!(
        text(&room::subtitle_part("7", 0, 6, "eJw-_w")),
        r#"{"type":"rs-subtitle-part","id":"7","n":0,"of":6,"data":"eJw-_w"}"#
    );
    assert_eq!(
        text(&room::subtitle_got("7", "no", Some("big"))),
        r#"{"type":"rs-subtitle-got","id":"7","how":"no","why":"big"}"#
    );
    assert_eq!(
        text(&page::subtitle_got("7", "Ana", "silent", None)),
        r#"{"type":"subtitle-got","id":"7","from":"Ana","how":"silent","why":null}"#
    );
    assert_eq!(
        text(&page::subtitle_text("7", "1\n")),
        r#"{"type":"subtitle-text","id":"7","text":"1\n"}"#
    );
    assert_eq!(
        text(&page::subtitle_lost("7")),
        r#"{"type":"subtitle-lost","id":"7"}"#
    );
}
