//! The relay by itself, asked byte by byte: every answer, refusal and rule, whole heads included.

use std::time::Duration;

use tokio::time::Instant;

use super::scenarios;
use crate::log::Outcome;
use crate::person::Person;
use crate::raw::RawStream;
use crate::room::Room;

pub const TEXT: &str = "text/plain; charset=utf-8";
pub const JSON: &str = "application/json; charset=utf-8";
/// Closed without a word.
const NOTHING: &str = "";

pub fn answer(status: &str, content_type: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store\r\n\
         Access-Control-Allow-Origin: *\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
}

fn bad(why: &str) -> String {
    answer("400 Bad Request", TEXT, why)
}

pub fn dropped_or_delivered() -> String {
    answer("204 No Content", TEXT, "")
}

pub fn messages(all: &[&str]) -> String {
    answer("200 OK", JSON, &format!("[{}]", all.join(",")))
}

pub fn joined(who: &str, members: &[&str]) -> String {
    let members: Vec<_> = members.iter().map(|m| format!("\"{m}\"")).collect();
    let members = members.join(",");
    format!(r#"{{"type":"presence","event":"join","who":"{who}","members":[{members}]}}"#)
}

pub fn same(what: &str, got: Outcome<String>, wanted: &str) -> Outcome {
    match got? {
        got if got == wanted => Ok(()),
        got => Err(format!(
            "{what}\n      gave   {got:?}\n      wanted {wanted:?}"
        )),
    }
}

pub async fn asks(room: &Room, request: &str, wanted: &str) -> Outcome {
    let got = room.raw(request).await;
    let short: String = request.chars().take(200).collect();
    same(&format!("{short:?}"), got, wanted)
}

async fn gets(room: &Room, target: &str, wanted: &str) -> Outcome {
    asks(room, &format!("GET {target} HTTP/1.1\r\n\r\n"), wanted).await
}

async fn polls(room: &Room, id: &str, name: &str, wanted: &str) -> Outcome {
    same(
        &format!("{name}'s poll"),
        room.raw_poll(id, name).await,
        wanted,
    )
}

async fn sends(room: &Room, id: &str, body: &str, wanted: &str) -> Outcome {
    let short: String = body.chars().take(200).collect();
    same(
        &format!("sending {short}"),
        room.raw_send(id, body).await,
        wanted,
    )
}

/// A guest who says what they like, by posts as in 3.6 or over a stream. The relay's rules must not care.
enum Rita {
    Posts(String),
    Stream(Box<RawStream>),
}

impl Rita {
    async fn come(room: &Room, id: &str, members: &[&str], streaming: bool) -> Outcome<Self> {
        if streaming {
            let stream = room.raw_stream(id, "Rita").await?;
            return Ok(Self::Stream(Box::new(stream)));
        }
        let wanted = messages(&[&joined("Rita", members)]);
        polls(room, id, "Rita", &wanted).await?;
        Ok(Self::Posts(id.to_owned()))
    }

    async fn says(&mut self, room: &Room, body: &str) -> Outcome {
        match self {
            Self::Posts(id) => sends(room, id, body, &dropped_or_delivered()).await,
            Self::Stream(stream) => {
                let said = stream.say(body).await;
                said.map_err(|e| format!("Rita, saying {body}: {e}"))
            }
        }
    }
}

pub async fn flood(room: &Room, streaming: bool) -> Outcome {
    let mut rita = Rita::come(room, "a", &["Rita"], streaming).await?;
    polls(
        room,
        "b",
        "Sam",
        &messages(&[&joined("Sam", &["Rita", "Sam"])]),
    )
    .await?;
    polls(
        room,
        "c",
        "Tom",
        &messages(&[&joined("Tom", &["Rita", "Sam", "Tom"])]),
    )
    .await?;
    let started = Instant::now();
    rita.says(room, r#"{"type":"chat","n":1}"#).await?;
    room.wait(4000).await;
    for body in [
        r#"{"type":"roulette-react","n":2}"#,
        r#"{"type":"roulette-list-add","n":3}"#,
        r#"{"type":"roulette-list-remove","n":4}"#,
        r#"{"type":"chat","n":5}"#,
        r#"{"type":"chat","n":6}"#,
        r#"{"type":"roulette-react","n":7}"#,
        r#"{"type":"roulette-veto","n":8}"#,
        r#"{"type":"Chat","n":9}"#,
    ] {
        rita.says(room, body).await?;
    }
    sends(
        room,
        "b",
        r#"{"type":"chat","n":10}"#,
        &dropped_or_delivered(),
    )
    .await?;
    polls(
        room,
        "c",
        "Tom",
        &messages(&[
            r#"{"type":"chat","n":1,"from":"Rita"}"#,
            r#"{"type":"roulette-react","n":2,"from":"Rita"}"#,
            r#"{"type":"roulette-list-add","n":3,"from":"Rita"}"#,
            r#"{"type":"roulette-list-remove","n":4,"from":"Rita"}"#,
            r#"{"type":"chat","n":5,"from":"Rita"}"#,
            r#"{"type":"roulette-veto","n":8,"from":"Rita"}"#,
            r#"{"type":"Chat","n":9,"from":"Rita"}"#,
            r#"{"type":"chat","n":10,"from":"Sam"}"#,
        ]),
    )
    .await?;

    room.step("the first of the five is ten seconds old, the others are not");
    tokio::time::sleep_until(started + Duration::from_secs(7)).await;
    rita.says(room, r#"{"type":"chat","n":11}"#).await?;
    tokio::time::sleep_until(started + Duration::from_secs(12)).await;
    rita.says(room, r#"{"type":"chat","n":12}"#).await?;
    rita.says(room, r#"{"type":"chat","n":13}"#).await?;
    polls(
        room,
        "c",
        "Tom",
        &messages(&[r#"{"type":"chat","n":12,"from":"Rita"}"#]),
    )
    .await?;
    Ok(())
}

pub async fn host_only(room: &Room, ana: &Person, bea: &Person, streaming: bool) -> Outcome {
    let mut rita = Rita::come(room, "r", &["Ana", "Bea", "Rita"], streaming).await?;
    let control = ["open", "play", "pause", "seek"];
    for on in [false, true, false] {
        room.wait(500).await;
        room.step(if on {
            "host controls on"
        } else {
            "host controls off"
        });
        if ana
            .app
            .ever(r#"{"ev":"state",…"#)
            .last()
            .is_some_and(|s| s.contains(r#""admin":true"#))
            != on
        {
            ana.host_controls(on);
            bea.hears(&format!(r#"{{"type":"admin","on":{on},"from":"Ana"}}"#))
                .await?;
        }
        for kind in [
            "admin",
            "wait",
            "go",
            "roulette-ask",
            "roulette-check",
            "roulette-spin",
            "roulette-open",
            "roulette-error",
            "roulette-vote-open",
            "roulette-votes",
            "roulette-vetoed",
            "roulette-request",
            "roulette-list",
            "roulette-list-clear",
        ]
        .iter()
        .chain(on.then_some(&control).into_iter().flatten())
        {
            rita.says(
                room,
                &format!(r#"{{"type":"{kind}","from":"Ana","on":true}}"#),
            )
            .await?;
        }
        if !on {
            // Without a video in them, nobody's page does anything.
            for kind in control {
                rita.says(room, &format!(r#"{{"type":"{kind}","from":"Ana"}}"#))
                    .await?;
            }
        }
        rita.says(room, r#"{"type":"last"}"#).await?;
        for person in [ana, bea] {
            person.hears(r#"{"type":"last","from":"Rita"}"#).await?;
            let heard = person.tap.told().all(r#"{"type":*,"from":"Rita",…"#);
            let more = person.tap.told().all(r#"{"type":*,"from":"Rita"}"#);
            // Four controls and the last, or the last alone.
            let wanted = if on { 1 } else { 5 };
            if heard.len() + more.len() != wanted {
                return Err(format!(
                    "{} heard from Rita: {heard:?} {more:?}",
                    person.name
                ));
            }
        }
    }
    Ok(())
}

scenarios! {
    /// Requests that are not for a room, or not for this version: which refusal comes first, to the byte.
    async fn relay_refusals(room) {
        room.prepare("Ana").await?;
        let hello = "Stremio Watch Together relay\n";
        let (home, lost) = (answer("200 OK", TEXT, hello), answer("404 Not Found", TEXT, hello));
        let (where_, how) = (bad("bad room or id"), answer("405 Method Not Allowed", TEXT, ""));
        let version = answer("409 Conflict", TEXT, "3.6");

        room.step("addresses");
        for target in ["/", "/?id=a", "/?"] {
            gets(&room, target, &home).await?;
        }
        for target in ["/x", "//", "/r/WTTEST", "/r/WTTEST/poll/", "/r/WTTEST/other", "/r/WTTEST/POLL", "/r//poll?id=a&v=3.6",
            "/r/A/B/poll?id=a&v=3.6", "http://127.0.0.1/r/WTTEST/poll?id=a&v=3.6", "", "?id=a"] {
            gets(&room, target, &lost).await?;
        }
        asks(&room, "DELETE / HTTP/1.1\r\n\r\n", &home).await?;
        asks(&room, "GET /\r\n\r\n", &home).await?;
        asks(&room, " \r\n\r\n", &lost).await?;

        room.step("rooms and ids");
        let (long, just) = ("i".repeat(65), "i".repeat(64));
        // Two units each, as .NET counts them.
        let (long_faces, just_faces) = ("%F0%9F%98%80".repeat(33), "%F0%9F%98%80".repeat(32));
        for target in ["/r/WT/poll?id=a&v=3.6", "/r/WTTESTWTTESTWTTES/poll?id=a&v=3.6", "/r/WT-TEST/poll?id=a&v=3.6",
            "/r/%57TTEST/poll?id=a&v=3.6", "/r/WTTEST/poll?v=3.6", "/r/WTTEST/poll", "/r/WTTEST/poll?id=&v=3.6", "/r/WTTEST/poll?ID=a&v=3.6",
            "/r/WTTEST/poll?id&v=3.6", "/r/WTTEST/send", &format!("/r/WTTEST/poll?id={long}&v=3.6"), &format!("/r/WTTEST/poll?id={long_faces}&v=3.6")] {
            gets(&room, target, &where_).await?;
        }

        room.step("methods");
        gets(&room, "/r/WTTEST/send?id=a", &how).await?;
        for method in ["POST", "HEAD", "OPTIONS", "get"] {
            asks(&room, &format!("{method} /r/WTTEST/poll?id=a&v=3.6 HTTP/1.1\r\n\r\n"), &how).await?;
        }

        room.step("versions");
        for query in ["id=a", "id=a&v=", "id=a&v=3.5", "id=a&v=3.60", "id=a&v=3.6%20", "id=a&V=3.6", "id=a&v=3.5&v=3.6", "id=a&name=Bea&v=4"] {
            gets(&room, &format!("/r/WTTEST/poll?{query}"), &version).await?;
        }
        for id in [&just, &just_faces] {
            // Alone each time: refused people never came in.
            let code = format!("ROOM{}", id.len());
            gets(&room, &format!("/r/{code}/poll?id={id}&v=3.6&v=3.5&name=Bea"), &messages(&[&joined("Bea", &["Bea"])])).await?;
        }

        room.step("heads that are not");
        for request in ["GET\r\n\r\n", "\r\n\r\n"] {
            asks(&room, request, NOTHING).await?;
        }
        let of_length = |n: usize| {
            let (start, end) = ("GET / HTTP/1.1\r\nX: ", "\r\n\r\n");
            format!("{start}{}{end}", "x".repeat(n - start.len() - end.len()))
        };
        asks(&room, &of_length(16_384), &home).await?;
        asks(&room, &of_length(16_385), NOTHING).await?;
        Ok(())
    }

    /// Names as they come in an address, and the order of the people in a room.
    async fn relay_names(room) {
        room.prepare("Ana").await?;
        let nobody = "Invit\\u00E9";
        let (long, cut) = ("n".repeat(40), "n".repeat(32));
        let (face, half) = (format!("{}%F0%9F%98%80", "n".repeat(31)), format!("{}\\uFFFD", "n".repeat(31)));
        for (n, (query, name)) in [
            ("", nobody), ("&name=", nobody), ("&name=+%20%C2%A0%09", nobody), ("&Name=Bea", nobody), ("&n%61me=Bea", nobody), ("&name", nobody),
            (&format!("&name={long}"), &cut), (&format!("&name={face}"), &half),
            ("&name=Zo%C3%A9+%26%20Cie%2B", "Zo\\u00E9 \\u0026 Cie\\u002B"), ("&name=a=b", "a=b"), ("&&=&x&name=Un&name=Deux", "Un"),
            ("&name=%", "%"), ("&name=100%zz%4", "100%zz%4"), ("&name=%FF%C3", "%FF%C3"), ("&name=%41%FF%42", "A%FFB"), ("&name=+Bea+", " Bea "),
            ("&name=Zoé", "Zo\\u00C3\\u00A9"), ("&name=<b>\"'`/", "\\u003Cb\\u003E\\u0022\\u0027\\u0060/"),
        ].into_iter().enumerate() {
            gets(&room, &format!("/r/NAMES{n}/poll?id=a&v=3.6{query}"), &messages(&[&joined(name, &[name])])).await?;
        }

        room.step("several people, two of them with one name");
        polls(&room, "a", "Rita", &messages(&[&joined("Rita", &["Rita"])])).await?;
        polls(&room, "b", "Sam", &messages(&[&joined("Sam", &["Rita", "Sam"])])).await?;
        gets(&room, "/r/wttest/poll?id=c&name=Rita&v=3.6", &messages(&[&joined("Rita", &["Rita", "Sam", "Rita"])])).await?;
        // Whoever is in keeps the name they came with, and learns of the others in order.
        polls(&room, "a", "Zed", &messages(&[&joined("Sam", &["Rita", "Sam"]), &joined("Rita", &["Rita", "Sam", "Rita"])])).await?;
        // An id counts as it is, and another room knows nobody of this one.
        polls(&room, "A", "Max", &messages(&[&joined("Max", &["Rita", "Sam", "Rita", "Max"])])).await?;
        gets(&room, "/r/OTHER/poll?id=a&name=Rita&v=3.6", &messages(&[&joined("Rita", &["Rita"])])).await?;
        Ok(())
    }

    /// Bodies: their length, what they hold, and how they come out for the others.
    async fn relay_sends(room) {
        room.prepare("Ana").await?;
        polls(&room, "a", "Rita", &messages(&[&joined("Rita", &["Rita"])])).await?;
        polls(&room, "b", "Sam", &messages(&[&joined("Sam", &["Rita", "Sam"])])).await?;
        let (length, json, msg) = (bad("bad length"), bad("bad json"), bad("bad msg"));
        let (stranger, fine) = (answer("403 Forbidden", TEXT, "not in room"), dropped_or_delivered());

        room.step("lengths");
        let post = |headers: &str, body: &str| format!("POST /r/WTTEST/send?id=a HTTP/1.1\r\n{headers}\r\n{body}");
        for headers in ["", "Content-Length: 0\r\n", "Content-Length: -2\r\n", "Content-Length: two\r\n", "Content-Length:\r\n", "Content-Length: 2.0\r\n",
            "Content-Length: 99999999999\r\n", "Content-Length: 8193\r\n", "Content-Length: 0\r\nContent-Length: 2\r\n", "Content-Length : x\r\n",
            "Transfer-Encoding: chunked\r\n"] {
            asks(&room, &post(headers, "{}"), &length).await?;
        }
        // Length first, then who asks, then what they say.
        asks(&room, "POST /r/WTTEST/send?id=z HTTP/1.1\r\n\r\n", &length).await?;
        sends(&room, "z", "{}", &stranger).await?;
        sends(&room, "z", "{", &stranger).await?;
        asks(&room, "POST /r/OTHER/send?id=a HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}", &stranger).await?;

        room.step("not messages");
        let deep = |n: usize| format!(r#"{{"a":{}{}}}"#, "[".repeat(n), "]".repeat(n));
        for body in ["{", " ", "x", "{'a':1}", r#"{"a":1,}"#, r#"{"a":01}"#, r#"{"a":NaN}"#, "{} {}", "{}//", "\u{feff}{}", r#"{"a":1e300}"#, &deep(64)] {
            sends(&room, "a", body, &json).await?;
        }
        for body in ["null", "[]", r#"[{"type":"x"}]"#, "1", r#""x""#, "true"] {
            sends(&room, "a", body, &msg).await?;
        }

        room.step("messages, as Sam gets them");
        let mut wanted: Vec<String> = Vec::new();
        for (body, comes_out) in [
            ("{}", r#"{"from":"Rita"}"#),
            (r#"{"from":"Zed","type":"x"}"#, r#"{"from":"Rita","type":"x"}"#),
            (r#"{"type":"x","a":1,"b":2,"a":3}"#, r#"{"type":"x","a":3,"b":2,"from":"Rita"}"#),
            (r#"{"type":["chat"],"text":null}"#, r#"{"type":["chat"],"text":null,"from":"Rita"}"#),
            (r#"{"Type":"wait","type":"Wait"}"#, r#"{"Type":"wait","type":"Wait","from":"Rita"}"#),
            ("\r\n { \"type\" : \"x\", \"t\" : \"é👍/\\u0041\\n\\/<\" }\t", &format!(r#"{{"type":"x","t":"{}","from":"Rita"}}"#, "%u00E9%uD83D%uDC4D/A%n/%u003C".replace('%', "\\"))),
            (r#"{"n":[1.50,1E2,-0,-0.0,1e-300,12345678901234567890,0.12345678901234567890123456789012345]}"#,
                r#"{"n":[1.50,100,0,0.0,0.0000000000000000000000000000,12345678901234567890,0.1234567890123456789012345679],"from":"Rita"}"#),
            (&deep(62), &deep(62).replace('}', r#","from":"Rita"}"#)),
            (&deep(63), &deep(63).replace('}', r#","from":"Rita"}"#)),
        ] {
            sends(&room, "a", body, &fine).await?;
            wanted.push(comes_out.to_owned());
        }
        for headers in ["Content-Length: 2\r\n", "Content-Length: +2\r\n", "Content-Length:2\r\nContent-Length: 0\r\n", "content-LENGTH:  2  \r\n", "Content-Length : 2\r\n"] {
            // What comes after the length does not count.
            asks(&room, &post(headers, "{} and more"), &fine).await?;
            wanted.push(r#"{"from":"Rita"}"#.to_owned());
        }
        polls(&room, "b", "Sam", &messages(&wanted.iter().map(String::as_str).collect::<Vec<_>>())).await?;

        room.step("the longest body, and one that is cut short");
        let full = |n: usize| format!(r#"{{"x":"{}"}}"#, "x".repeat(n - 8));
        sends(&room, "a", &full(8192), &fine).await?;
        sends(&room, "a", &full(8193), &length).await?;
        same("a short body", room.raw_and_no_more(&post("Content-Length: 3\r\n", "{}")).await, NOTHING)?;
        let whole = full(8192);
        polls(&room, "b", "Sam", &messages(&[&format!(r#"{},"from":"Rita"}}"#, &whole[..whole.len() - 1])])).await?;
        Ok(())
    }

    /// Polls: held for 25 s, let go by a message or by a newer one, and what one that hung up takes with it.
    async fn relay_polls(room) {
        room.prepare("Ana").await?;
        polls(&room, "a", "Rita", &messages(&[&joined("Rita", &["Rita"])])).await?;
        polls(&room, "b", "Sam", &messages(&[&joined("Sam", &["Rita", "Sam"])])).await?;
        polls(&room, "a", "Rita", &messages(&[&joined("Sam", &["Rita", "Sam"])])).await?;

        room.step("nothing to say");
        let started = Instant::now();
        polls(&room, "a", "Rita", &messages(&[])).await?;
        let held = started.elapsed().as_secs_f64();
        if !(24.9..26.0).contains(&held) {
            return Err(format!("held for {held} s"));
        }

        room.step("a message lets it go, a newer poll too");
        let (first, second, ()) = tokio::join!(room.raw_poll("a", "Rita"), async {
            room.wait(300).await;
            room.raw_poll("a", "Rita").await
        }, async {
            room.wait(600).await;
            let _ = room.raw_send("b", r#"{"type":"x","n":1}"#).await;
        });
        same("the older poll", first, &messages(&[]))?;
        same("the newer poll", second, &messages(&[r#"{"type":"x","n":1,"from":"Sam"}"#]))?;

        room.step("someone hangs up while they wait");
        let gave_up = tokio::time::timeout(Duration::from_millis(300), room.raw_poll("a", "Rita")).await;
        if gave_up.is_ok() {
            return Err("the poll was not held".to_owned());
        }
        sends(&room, "b", r#"{"type":"x","n":2}"#, &dropped_or_delivered()).await?;
        room.wait(300).await;
        sends(&room, "b", r#"{"type":"x","n":3}"#, &dropped_or_delivered()).await?;
        polls(&room, "a", "Rita", &messages(&[r#"{"type":"x","n":3,"from":"Sam"}"#])).await?;
        Ok(())
    }

    /// 200 messages are kept for someone who does not ask, and 20 people fit in a room.
    async fn relay_limits(room) {
        room.prepare("Ana").await?;
        polls(&room, "a", "Rita", &messages(&[&joined("Rita", &["Rita"])])).await?;
        polls(&room, "b", "Sam", &messages(&[&joined("Sam", &["Rita", "Sam"])])).await?;
        for n in 0..205 {
            sends(&room, "a", &format!(r#"{{"type":"x","n":{n}}}"#), &dropped_or_delivered()).await?;
        }
        let kept: Vec<_> = (0..200).map(|n| format!(r#"{{"type":"x","n":{n},"from":"Rita"}}"#)).collect();
        let kept: Vec<_> = kept.iter().map(String::as_str).collect();
        polls(&room, "b", "Sam", &messages(&kept)).await?;
        sends(&room, "a", r#"{"type":"x"}"#, &dropped_or_delivered()).await?;
        polls(&room, "b", "Sam", &messages(&[r#"{"type":"x","from":"Rita"}"#])).await?;

        room.step("eighteen more come, and then one too many");
        let mut members = vec!["Rita".to_owned(), "Sam".to_owned()];
        for n in 3..=20 {
            members.push(format!("P{n}"));
            let names: Vec<_> = members.iter().map(String::as_str).collect();
            polls(&room, &format!("p{n}"), &members[n - 1], &messages(&[&joined(&members[n - 1], &names)])).await?;
        }
        polls(&room, "z", "Zed", &answer("403 Forbidden", TEXT, "salon plein")).await?;
        gets(&room, "/r/WTTEST/poll?id=z&name=Zed&v=3.5", &answer("409 Conflict", TEXT, "3.6")).await?;
        sends(&room, "z", "{}", &answer("403 Forbidden", TEXT, "not in room")).await?;
        // Those who are in still are, and there is room elsewhere.
        sends(&room, "p20", r#"{"type":"x"}"#, &dropped_or_delivered()).await?;
        let names: Vec<_> = members.iter().map(String::as_str).collect();
        polls(&room, "p19", "P19", &messages(&[&joined("P20", &names), r#"{"type":"x","from":"P20"}"#])).await?;
        gets(&room, "/r/OTHER/poll?id=z&name=Zed&v=3.6", &messages(&[&joined("Zed", &["Zed"])])).await?;

        room.step("someone with the app is one too many");
        let bea = room.prepare("Bea").await?;
        bea.join(&room.place);
        bea.shows(r#"{"ev":"fatal","kind":"full","host":null,"text":…"#).await?;
        let asked = bea.tap.heads().len();
        room.wait(3500).await;
        if bea.tap.heads().len() > asked {
            return Err("Bea goes on asking".to_owned());
        }
        Ok(())
    }

    /// Five messages per ten seconds, over four types and one by one, for each person apart.
    async fn relay_flood(room) {
        room.prepare("Ana").await?;
        flood(&room, false).await
    }

    /// What only the host may say, said by a guest through their own means: nobody hears it, host controls or not.
    async fn relay_host_only(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        host_only(&room, &ana, &bea, false).await
    }

    /// Whoever says nothing for 45 s is out; sending is enough to stay, and coming back is coming in again.
    async fn relay_gone(room) {
        let ana = room.enter("Ana").await?;
        let started = Instant::now();
        polls(&room, "r", "Rita", &messages(&[&joined("Rita", &["Ana", "Rita"])])).await?;
        polls(&room, "s", "Sam", &messages(&[&joined("Sam", &["Ana", "Rita", "Sam"])])).await?;
        for _ in 0..2 {
            room.wait(20_000).await;
            sends(&room, "s", r#"{"type":"x"}"#, &dropped_or_delivered()).await?;
        }
        ana.tap.told().gets_within(Duration::from_secs(15), r#"{"type":"presence","event":"leave","who":"Rita","members":["Ana","Sam"]}"#).await?;
        let after = started.elapsed().as_secs_f64();
        if !(45.0..52.0).contains(&after) {
            return Err(format!("Rita was out after {after} s"));
        }
        sends(&room, "r", "{}", &answer("403 Forbidden", TEXT, "not in room")).await?;
        polls(&room, "r", "Rita", &messages(&[&joined("Rita", &["Ana", "Sam", "Rita"])])).await
    }

    /// Whoever hangs up on a poll is out 45 s after its end: the relay holds it all the same.
    async fn relay_gone_from_a_poll(room) {
        let ana = room.enter("Ana").await?;
        polls(&room, "s", "Sam", &messages(&[&joined("Sam", &["Ana", "Sam"])])).await?;
        // Ana's app greets Sam, and a poll brings that.
        room.wait(500).await;
        room.raw_poll("s", "Sam").await?;
        if tokio::time::timeout(Duration::from_millis(300), room.raw_poll("s", "Sam")).await.is_ok() {
            return Err("the poll was not held".to_owned());
        }
        let started = Instant::now();
        ana.tap.told().gets_within(Duration::from_secs(80), r#"{"type":"presence","event":"leave","who":"Sam","members":["Ana"]}"#).await?;
        let after = started.elapsed().as_secs_f64();
        if !(69.0..77.0).contains(&after) {
            return Err(format!("Sam was out after {after} s"));
        }
        Ok(())
    }
}
