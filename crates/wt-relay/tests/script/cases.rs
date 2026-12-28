//! What is answered at once, or as soon as something happens.

use super::*;

// As `Relay.cs` lists them, not as our constants do: a mistake there has to show here.
const CONTROLS: [&str; 4] = ["open", "play", "pause", "seek"];
const FLOOD: [&str; 4] = [
    "chat",
    "roulette-react",
    "roulette-list-add",
    "roulette-list-remove",
];
const HOST_ONLY: [&str; 14] = [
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
];

pub async fn all(peer: &mut Peer) -> Vec<(String, String)> {
    let port = peer.port();
    let mut done = Vec::new();

    let mut batch = Batch::new(port, Pace::REAL);
    batch.add("nobody is the host yet", no_host);
    done.extend(batch.finish().await);

    peer.host("host").await;
    let mut batch = Batch::new(port, Pace::REAL);
    batch.add("heads", heads);
    batch.add("head length", head_length);
    batch.add("head in pieces", head_in_pieces);
    batch.add("paths", paths);
    batch.add("rooms", rooms);
    batch.add("ids", ids);
    batch.add("methods", methods);
    batch.add("versions", versions);
    batch.add("query", query);
    batch.add("names", names);
    batch.add("content length", content_length);
    batch.add("bodies", bodies);
    batch.add("not in the room", not_in_room);
    batch.add("json: accepted", json_accepted);
    batch.add("json: refused", json_refused);
    batch.add("json: numbers", json_numbers);
    batch.add("json: nesting", json_nesting);
    batch.add("delivery", delivery);
    batch.add("from", forged_from);
    batch.add("held polls", held_polls);
    batch.add("two polls for one id", two_polls);
    batch.add("a poll whose client is gone", lost_poll);
    batch.add("full room", full_room);
    batch.add("queue", queue);
    batch.add("flood: shared", flood_shared);
    batch.add("flood: per person", flood_per_person);
    batch.add("host only", host_only);
    batch.add("every other type", other_types);
    batch.add("race: two polls and a message", race_polls);
    batch.add("race: many senders", race_senders);
    done.extend(batch.finish().await);

    // These change what holds for every room, so they run alone.
    done.push(("host controls".into(), host_controls(peer).await.text));
    done.push(("another host".into(), another_host(peer).await.text));
    done
}

async fn join(c: &mut Case, room: &str, people: &[&str]) {
    for id in people {
        c.ask(poll(room, id, id)).await;
    }
    // Everyone but the last has heard of those who came later.
    for id in &people[..people.len() - 1] {
        c.ask(poll(room, id, id)).await;
    }
}

async fn no_host(mut c: Case) -> Case {
    join(&mut c, "NOHOST", &["a", "host"]).await;
    c.ask(post("NOHOST", "host", typed("admin"))).await;
    c.ask(post("NOHOST", "host", typed("go"))).await;
    c.ask(post("NOHOST", "host", typed("play"))).await;
    c.ask(poll("NOHOST", "a", "a")).await;
    c
}

async fn heads(mut c: Case) -> Case {
    for unfinished in [
        "",
        "\r",
        "GET",
        "GET / HTTP/1.1\r\n",
        "GET / HTTP/1.1\n\n",
        "GET / HTTP/1.1\r\nHost: x\r\n\r",
    ] {
        c.ask_and_stop(unfinished).await;
    }
    for head in [
        "\r\n\r\n",
        "GET\r\n\r\n",
        "\r\nGET / HTTP/1.1\r\n\r\n",
        "GET\t/\tHTTP/1.1\r\n\r\n",
        " \r\n\r\n",
        " / \r\n\r\n",
        "GET /\r\n\r\n",
        "GET / HTTP/1.1\r\n\r\n",
        "GET  / HTTP/1.1\r\n\r\n",
        "GET / HTTP/9.9 and more\r\n\r\n",
        "GET / HTTP/1.1\r\nno colon\r\n: no name\r\nHost\r\n\r\n",
        "GET /\nHost: x\r\n\r\n",
        "GET /\r\r\n\r\n",
        "GET / HTTP/1.1\r\n\r\nand more",
        "GET / HTTP/1.1\r\n\r\nGET / HTTP/1.1\r\n\r\n",
        "GET / HTTP/1.1\r\nContent-Length: 4\r\n\r\nbody",
    ] {
        c.ask(head).await;
    }
    c.ask(b"\0\xff\xfe / \x80\r\nX\xe9: \0\r\n\r\n").await;
    c.ask(b"GET /\xc3\xa9 HTTP/1.1\r\n\r\n").await;
    c.ask_and_stop("GET / HTTP/1.1\r\n\r\n").await;
    c
}

/// A head for `/` of exactly this many bytes.
fn head_of(bytes: usize) -> String {
    let (start, end) = ("GET / HTTP/1.1\r\nX: ", "\r\n\r\n");
    format!(
        "{start}{}{end}",
        "x".repeat(bytes - start.len() - end.len())
    )
}

async fn head_length(mut c: Case) -> Case {
    for bytes in [4000, 16383, 16384, 16385, 16386, 16387, 16388, 20000] {
        c.note(&format!("{bytes} bytes"));
        c.ask(head_of(bytes)).await;
    }
    c.note("16383 bytes without an end, and nothing more will come");
    c.ask_and_stop("x".repeat(16383)).await;
    for bytes in [16384, 16385] {
        c.note(&format!("{bytes} bytes without an end"));
        c.ask("x".repeat(bytes)).await;
    }
    c.note("16384 bytes, then a body");
    c.ask(head_of(16384) + "body").await;
    c
}

/// Sends the parts with a pause between them.
async fn ask_in_pieces(c: &mut Case, parts: &[&[u8]]) -> Answer {
    let mut asked = c.send(parts[0]).await;
    for part in &parts[1..] {
        sleep(Duration::from_millis(30)).await;
        writeln!(c.text, "> … {}", shorten(&show(part))).unwrap();
        asked.stream.write_all(part).await.unwrap();
    }
    c.answer(asked).await
}

async fn head_in_pieces(mut c: Case) -> Case {
    ask_in_pieces(&mut c, &[b"GET / HT", b"TP/1.1\r\n\r\n"]).await;
    for cut in 1..4 {
        let (start, end) = b"GET / HTTP/1.1\r\n\r\n".split_at(14 + cut);
        ask_in_pieces(&mut c, &[start, end]).await;
    }
    let bytes: Vec<&[u8]> = b"GET /x y\r\n\r\n".chunks(1).collect();
    ask_in_pieces(&mut c, &bytes).await;
    ask_in_pieces(&mut c, &[b"GET / HTTP/1.1\r\n\r", b"\n and more"]).await;
    c
}

async fn paths(mut c: Case) -> Case {
    for target in [
        "/?",
        "/?x=1",
        "/#",
        "//",
        "/index.html",
        "",
        "?",
        "*",
        "/r",
        "/r/",
        "/r/PATHS",
        "/r/PATHS/",
        "/r/PATHS/other",
        "/r/PATHS/polls",
        "/r/PATHS/poll/",
        "/r/PATHS/POLL",
        "/R/PATHS/poll",
        "/r//poll",
        "/r/PATHS/x/poll",
        "//r/PATHS/poll",
        "/r/PATHS/poll%0A",
        "/r/PATHS/poll\n\n",
        "/r/PATHS/poll\r",
        "/r/PATHS/poll#?id=a&v=3.6",
        "/r/PATHS%2Fpoll",
        "http://127.0.0.1/r/PATHS/poll?id=a&v=3.6",
        "/r/PATHS/poll",
        "/r/PATHS/send",
    ] {
        c.ask(get(target)).await;
    }
    c.note("a line feed may end the path, and the room");
    c.ask(get("/r/PATHSLF/poll\n?id=a&v=3.6")).await;
    c.ask(get("/r/PATHSLF\n/poll?id=a&v=3.6")).await;
    c.ask(get("/r/PATHSLF\n\n/poll?id=a&v=3.6")).await;
    c.ask(get("/r/\nPATHSLF/poll?id=a&v=3.6")).await;
    c.ask(poll("PATHSLF", "b", "b")).await;
    c.note("other methods");
    for request in [
        "POST / HTTP/1.1\r\n\r\n",
        "HEAD / HTTP/1.1\r\n\r\n",
        "OPTIONS /x HTTP/1.1\r\n\r\n",
        "get / HTTP/1.1\r\n\r\n",
    ] {
        c.ask(request).await;
    }
    c
}

async fn rooms(mut c: Case) -> Case {
    for room in [
        "AB",
        "RO3",
        "ROOMSIXTEENCHARS",
        "ROOMSEVENTEENCHAR",
        "ROOM-1",
        "ROOM_1",
        "ROOM.1",
        "ROOM 1",
        "ROOM+1",
        "%52OOM1",
        "ROOM\u{e9}",
        "ROOM\u{131}",
        "ROOM\u{ff}",
        "ROOM\t",
        "123",
    ] {
        c.ask(poll(room, "a", "a")).await;
    }
    c.note("case does not matter");
    c.ask(poll("roomcase", "a", "a")).await;
    c.ask(poll("RoomCase", "b", "b")).await;
    c.ask(poll("ROOMCASE", "a", "a")).await;
    c.ask(post("rOOMcASE", "b", typed("info"))).await;
    c.ask(poll("ROOMCASE", "a", "a")).await;
    c.note("rooms do not mix");
    c.ask(poll("ROOMCASE2", "a", "a")).await;
    c.ask(post("ROOMCASE2", "b", typed("info"))).await;
    c
}

async fn ids(mut c: Case) -> Case {
    let flame = "%F0%9F%94%A5";
    for (i, query) in [
        "v=3.6".to_owned(),
        "id=&v=3.6".to_owned(),
        "id&v=3.6".to_owned(),
        "ID=a&v=3.6".to_owned(),
        "%69d=a&v=3.6".to_owned(),
        "+id=a&v=3.6".to_owned(),
        "id=&id=a&v=3.6".to_owned(),
        "id=a&id=&v=3.6".to_owned(),
        "id==&v=3.6".to_owned(),
        "id=+&v=3.6".to_owned(),
        "id=%00&v=3.6".to_owned(),
        format!("id={}&v=3.6", "a".repeat(64)),
        format!("id={}&v=3.6", "a".repeat(65)),
        format!("id={}&v=3.6", "%61".repeat(64)),
        format!("id={}&v=3.6", "%61".repeat(65)),
        format!("id={}&v=3.6", flame.repeat(32)),
        format!("id={}a&v=3.6", flame.repeat(32)),
        format!("id={}&v=3.6", "%C3%A9".repeat(64)),
        format!("id={}&v=3.6", "\u{e9}".repeat(32)),
        format!("id={}&v=3.6", "\u{e9}".repeat(33)),
    ]
    .iter()
    .enumerate()
    {
        c.ask(get(&format!("/r/IDS{i}/poll?{query}"))).await;
    }
    c.note("written differently, the same id");
    c.ask(poll("IDSAME", "a%2Bb", "a")).await;
    c.ask(poll("IDSAME", "c", "c")).await;
    c.ask(poll("IDSAME", "%61%2bb", "a")).await;
    c.note("other case, another id");
    c.ask(poll("IDSAME", "A%2Bb", "A")).await;
    c.note("checked before the method and the version");
    c.ask(get("/r/AB/send?id=a")).await;
    c.ask(get("/r/IDSAME/send")).await;
    c.ask(get("/r/IDSAME/poll?v=1")).await;
    c
}

async fn methods(mut c: Case) -> Case {
    for request in [
        "POST /r/METHODS/poll",
        "PUT /r/METHODS/poll",
        "HEAD /r/METHODS/poll",
        "get /r/METHODS/poll",
        " /r/METHODS/poll",
        "GET /r/METHODS/send",
        "OPTIONS /r/METHODS/send",
        "post /r/METHODS/send",
        "DELETE /r/METHODS/send",
    ] {
        c.ask(format!("{request}?id=a&v=3.6 HTTP/1.1\r\n\r\n"))
            .await;
    }
    c
}

async fn versions(mut c: Case) -> Case {
    for v in [
        "",
        "&v=",
        "&v=3.5",
        "&v=3.7",
        "&v=3.60",
        "&v=3",
        "&v=3,6",
        "&v=3.6+",
        "&v=+3.6",
        "&v=3.6%00",
        "&V=3.6",
        "&v=1&v=3.6",
        "&v=3.6\u{e9}",
    ] {
        c.ask(get(&format!("/r/VERSIONS/poll?id=a&name=a{v}")))
            .await;
    }
    c.note("nobody joined");
    c.ask(post("VERSIONS", "a", typed("info"))).await;
    c.ask(get("/r/VERSIONS/poll?id=a&v=%33%2E6")).await;
    c.ask(get("/r/VERSIONS/poll?id=b&v=3.6&v=1")).await;
    c
}

/// Everything goes through the name, which comes back in the answer.
async fn query(mut c: Case) -> Case {
    for (i, name) in [
        "a+b",
        "a%2Bb",
        "a%20b",
        "a b",
        "a%2",
        "a%",
        "%",
        "%zz%41",
        "%4g",
        "%2541",
        "%25%34%31",
        "%C3%A9",
        "%c3%a9",
        "%C3",
        "%C3%28",
        "%E9",
        "%FF%C3%A9",
        "%C3%A9%FF",
        "%E2%82",
        "%E2%82%AC",
        "%E2%82%C3%A9",
        "%F0%9F%94%A5",
        "%F0%9F%94",
        "%ED%A0%BD%ED%B4%A5",
        "%C0%80",
        "%00",
        "%EF%BB%BFx",
        "x=y",
        "=",
        "x?y",
        "x#y",
        "x/y",
        "x;y",
        "%26",
        "%3D",
        "\u{e9}",
        "%C3\u{e9}",
        "\u{1f525}",
        "a\tb",
        "a\nb",
        "a\rb",
        "%0D%0A",
        "%u00e9",
        "&amp;",
    ]
    .iter()
    .enumerate()
    {
        c.ask(poll(&format!("QUERY{i}"), "a", name)).await;
    }
    c.note("order, repetition and empty parts");
    for (i, query) in [
        "v=3.6&name=x&id=a",
        "&&id=a&&v=3.6&name=x&",
        "id=a&v=3.6&name&name=x",
        "id=a&v=3.6&name=x&name=y",
        "id=a&v=3.6&name=&name=y",
        "id=a&v=3.6&NAME=x&name=y",
        "id=a&v=3.6?name=x",
        "?id=a&v=3.6",
    ]
    .iter()
    .enumerate()
    {
        c.ask(get(&format!("/r/QUERYPARTS{i}/poll?{query}"))).await;
    }
    c.note("raw bytes that are not UTF-8");
    c.ask(b"GET /r/QUERYRAW/poll?v=3.6&id=\xe9&name=\xff\xa0\x85 HTTP/1.1\r\n\r\n")
        .await;
    c.ask(b"GET /r/QUERYBLANK/poll?v=3.6&id=\xa0&name=\xa0\x85 HTTP/1.1\r\n\r\n")
        .await;
    c
}

async fn names(mut c: Case) -> Case {
    let flame = "%F0%9F%94%A5";
    c.ask(get("/r/NAMES/poll?id=a&v=3.6")).await;
    for (i, name) in [
        String::new(),
        "+".to_owned(),
        "%20%09%0A".to_owned(),
        "%C2%A0".to_owned(),
        "%E3%80%80%E2%80%A8".to_owned(),
        "%E2%80%8B".to_owned(),
        "%00".to_owned(),
        "+Ana+".to_owned(),
        "a".repeat(32),
        "a".repeat(33),
        format!("{}b", "a".repeat(32)),
        "%C3%89".repeat(32),
        "%C3%89".repeat(33),
        "\u{c9}".repeat(17),
        flame.repeat(16),
        flame.repeat(17),
        format!("{}{flame}", "a".repeat(30)),
        format!("{}{flame}", "a".repeat(31)),
        format!("{}{flame}", "a".repeat(32)),
        format!("{}+", "+".repeat(32)),
        format!("{}Ana", "+".repeat(32)),
        "%D0%9B%D0%B5%D0%BD%D0%B0".to_owned(),
        "%22%3Cb%3E%26%27%2B%60%5C/".to_owned(),
        "%7F%C2%80%E2%80%A8%EF%BF%BF".to_owned(),
    ]
    .iter()
    .enumerate()
    {
        c.ask(poll(&format!("NAMES{i}"), "a", name)).await;
    }
    c.note("half a character, as the sender of a message");
    let half = format!("{}{flame}", "a".repeat(31));
    c.ask(poll("NAMESHALF", "a", "a")).await;
    c.ask(poll("NAMESHALF", "b", &half)).await;
    c.ask(post("NAMESHALF", "b", typed("info"))).await;
    c.ask(poll("NAMESHALF", "a", "a")).await;
    c.note("the first name stays; two people may share one");
    c.ask(poll("NAMESKEEP", "a", "Ana")).await;
    c.ask(poll("NAMESKEEP", "b", "Ana")).await;
    c.ask(poll("NAMESKEEP", "a", "Eva")).await;
    c.ask(poll("NAMESKEEP", "c", "Cid")).await;
    c.ask(post("NAMESKEEP", "a", typed("info"))).await;
    c.ask(poll("NAMESKEEP", "b", "Ana")).await;
    c
}

async fn content_length(mut c: Case) -> Case {
    join(&mut c, "LENGTH", &["a", "b"]).await;
    let body = typed("info");
    let n = body.len();
    c.note("refused");
    for headers in [
        String::new(),
        "Content-Length:\r\n".to_owned(),
        "Content-Length: \r\n".to_owned(),
        "Content-Length: x\r\n".to_owned(),
        "Content-Length: 0\r\n".to_owned(),
        "Content-Length: -1\r\n".to_owned(),
        format!("Content-Length: -{n}\r\n"),
        format!("Content-Length: {n}x\r\n"),
        format!("Content-Length: {n}, {n}\r\n"),
        format!("Content-Length: {n}.0\r\n"),
        format!("Content-Length: + {n}\r\n"),
        format!("Content-Length: 0x{n}\r\n"),
        "Content-Length: 8193\r\n".to_owned(),
        "Content-Length: 2147483648\r\n".to_owned(),
        "Content-Length: 99999999999999999999\r\n".to_owned(),
        format!("Content-Length: x\r\nContent-Length: {n}\r\n"),
        format!("Content-Length {n}\r\n"),
        format!("Content-Length\0: {n}\r\n"),
        format!("Content_Length: {n}\r\n"),
        "Transfer-Encoding: chunked\r\n".to_owned(),
        format!("X: y\nContent-Length: {n}\r\n"),
    ] {
        c.ask(post_with("LENGTH", "a", &headers, &body)).await;
    }
    c.ask(post_with("LENGTH", "a", "", "")).await;
    c.ask(post_with("LENGTH", "a", "Content-Length: 0\r\n", ""))
        .await;
    c.note("read");
    for headers in [
        format!("Content-Length: {n}\r\n"),
        format!("Content-Length:{n}\r\n"),
        format!("content-length: {n}\r\n"),
        format!("CONTENT-LENGTH: +{n}\r\n"),
        format!(" Content-Length : \t {n} \t\r\n"),
        format!("Content-Length: 000000000000{n}\r\n"),
        format!("Content-Length: {n}\0\0\r\n"),
        format!("Content-Length: {n}\r\nContent-Length: x\r\n"),
        format!(
            "X: y\r\nContent-Length: {n}\r\nTransfer-Encoding: chunked\r\nExpect: 100-continue\r\n"
        ),
        format!("\x0b\x0cContent-Length: \x0b{n}\r\n"),
    ] {
        c.ask(post_with("LENGTH", "a", &headers, &body)).await;
    }
    let mut odd =
        b"POST /r/LENGTH/send?id=a HTTP/1.1\r\n\xa0Content-Length\x85: \xa015\x85\r\n\r\n".to_vec();
    odd.extend_from_slice(body.as_bytes());
    c.ask(odd).await;
    c.ask(poll("LENGTH", "b", "b")).await;
    c
}

async fn bodies(mut c: Case) -> Case {
    join(&mut c, "BODIES", &["a", "b"]).await;
    let padded = |n: usize| format!("{}{}", typed("info"), " ".repeat(n - typed("info").len()));
    for n in [8191, 8192, 8193] {
        c.note(&format!("{n} bytes"));
        c.ask(post("BODIES", "a", padded(n))).await;
    }
    let long = format!(r#"{{"type":"info","text":"{}"}}"#, "\u{e9}".repeat(4083));
    c.note(&format!("{} bytes, longer once written", long.len()));
    c.ask(post("BODIES", "a", &long)).await;
    c.ask(poll("BODIES", "b", "b")).await;

    c.note("longer than announced");
    c.ask(post_with(
        "BODIES",
        "a",
        "Content-Length: 15\r\n",
        typed("info") + "xyz",
    ))
    .await;
    c.ask(post_with(
        "BODIES",
        "a",
        "Content-Length: 14\r\n",
        typed("info"),
    ))
    .await;
    c.note("shorter than announced");
    c.ask_and_stop(post_with(
        "BODIES",
        "a",
        "Content-Length: 16\r\n",
        typed("info"),
    ))
    .await;
    c.ask_and_stop(post_with("BODIES", "a", "Content-Length: 16\r\n", ""))
        .await;
    c.ask_and_stop(post_with(
        "BODIES",
        "nobody",
        "Content-Length: 16\r\n",
        typed("info"),
    ))
    .await;
    c.note("complete, and nothing more will come");
    c.ask_and_stop(post("BODIES", "a", typed("info"))).await;
    c.note("in pieces");
    let whole = post("BODIES", "a", typed("info"));
    let (head, body) = whole.split_at(whole.len() - 15);
    ask_in_pieces(&mut c, &[head, &body[..7], &body[7..]]).await;
    ask_in_pieces(&mut c, &[&whole[..30], &whole[30..]]).await;
    c.ask(poll("BODIES", "b", "b")).await;
    c
}

async fn not_in_room(mut c: Case) -> Case {
    c.note("no such room");
    c.ask(post("ABSENT", "a", typed("info"))).await;
    c.ask(poll("ABSENT", "a", "a")).await;
    c.note("the length is checked before, the text after");
    c.ask(post_with("ABSENT", "b", "", "")).await;
    c.ask(post("ABSENT", "b", "{")).await;
    c.ask(post("ABSENT", "b", typed("info"))).await;
    c.note("asking does not join");
    c.ask(poll("ABSENT", "c", "c")).await;
    c
}

/// Sends each body from `a`, then shows what `b` got.
async fn send_each(c: &mut Case, room: &str, bodies: &[&str]) {
    join(c, room, &["a", "b"]).await;
    for body in bodies {
        c.ask(post(room, "a", body)).await;
    }
    c.ask(poll(room, "b", "b")).await;
}

async fn json_accepted(mut c: Case) -> Case {
    send_each(
        &mut c,
        "JSONGOOD",
        &[
            "{}",
            r#"{"text":"no type"}"#,
            r#"{"type":null}"#,
            r#"{"type":5}"#,
            r#"{"type":["chat"]}"#,
            r#"{"type":""}"#,
            r#"{"type":"Admin"}"#,
            r#"{"type":"admin "}"#,
            r#"{"Type":"admin"}"#,
            " \t\r\n{ \"type\" : \"info\" , \"a\" : [ 1 , 2 ] } \n",
            r#"{"b":1,"type":"info","a":2}"#,
            r#"{"type":"info","a":1,"b":2,"a":3}"#,
            r#"{"type":"admin","type":"info"}"#,
            r#"{"type":"info","type":"admin","b":1}"#,
            r#"{"type":"info","type":"again"}"#,
            r#"{"type":"admin"}"#,
            r#"{"type":"info","":0,"a":{"x":1,"y":2,"x":3}}"#,
            r#"{"type":"info","a":[true,false,null,"",{},[],{"b":[]}]}"#,
            r#"{"type":"info","text":"Émile & <b>'x'</b> + \"y\" `z` \\ \/ /"}"#,
            r#"{"type":"info","text":"é é € 🔥 🔥 李 مريم"}"#,
            r#"{"type":"info","text":"\b\f\n\r\t\u0000\u001f\u007f\u0080"}"#,
            "{\"type\":\"info\",\"text\":\"\u{7f}\u{80}\u{2028}\u{feff}\u{ffff}\u{10ffff}\"}",
            "{\"type\":\"info\",\"é\u{1f525}<\":1}",
        ],
    )
    .await;
    c.note("bytes that are not UTF-8");
    let mut body = br#"{"type":"info","text":""#.to_vec();
    body.extend_from_slice(
        b"\xff \xc3( \xe2\x82 \xf0\x9f\x94 \xed\xa0\x80 \xc0\x80 \xf4\x90\x80\x80\"}",
    );
    c.ask(post("JSONGOOD", "a", body)).await;
    c.ask(poll("JSONGOOD", "b", "b")).await;
    c
}

async fn json_refused(mut c: Case) -> Case {
    join(&mut c, "JSONBAD", &["a", "b"]).await;
    for body in [
        " ",
        "null",
        "1",
        "\"info\"",
        "true",
        "[]",
        r#"[{"type":"info"}]"#,
        "x",
        "{",
        "}",
        "{}x",
        "{}{}",
        "{,}",
        "{a:1}",
        "{'a':1}",
        r#"{"a"}"#,
        r#"{"a":}"#,
        r#"{"a":1,}"#,
        r#"{"a":[1,]}"#,
        r#"{"a":[1 2]}"#,
        r#"{"a":1 "b":2}"#,
        r#"{"a":True}"#,
        r#"{"a":nul}"#,
        r#"{"a":NaN}"#,
        r#"{"a":"x}"#,
        r#"{"a":"\x"}"#,
        r#"{"a":"\u12"}"#,
        r#"{"a":"\ud83d"}"#,
        r#"{"a":"\udd25"}"#,
        r#"{"\ud83d":1}"#,
        "{\"a\":\"\t\"}",
        "{\"a\":\"\n\"}",
        "{} /*c*/",
        "{}//c",
        "\u{feff}{}",
        "\u{a0}{}",
        "\0{}",
        "{}\0",
        "\x0c{}",
    ] {
        c.ask(post("JSONBAD", "a", body)).await;
    }
    c.ask(post("JSONBAD", "a", b"\xef\xbb\xbf{\"type\":\"info\"}"))
        .await;
    c.ask(post("JSONBAD", "a", b"\xff\xfe{\0}\0")).await;
    c.note("none of it arrived");
    c.ask(post("JSONBAD", "a", typed("info"))).await;
    c.ask(poll("JSONBAD", "b", "b")).await;
    c
}

async fn json_numbers(mut c: Case) -> Case {
    let numbers = [
        "0",
        "-0",
        "1.50",
        "-1.50",
        "42000",
        "1e2",
        "1E2",
        "1e+2",
        "1.5e3",
        "1e-3",
        "0.000",
        "-0.0",
        "1e-28",
        "1e-29",
        "1e-400",
        "0e400",
        "2147483648",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "-9223372036854775809",
        "79228162514264337593543950335",
        "79228162514264337593543950335.4",
        "1e28",
        "0.1234567890123456789012345678901234",
        "1234567890.12345678901234567890123",
        "1.00000000000000000000000000005",
        "0.00000000000000000000000000015",
    ];
    let bodies: Vec<String> = numbers
        .iter()
        .map(|n| format!(r#"{{"type":"info","n":{n}}}"#))
        .collect();
    let bodies: Vec<&str> = bodies.iter().map(String::as_str).collect();
    send_each(&mut c, "NUMBERS", &bodies).await;
    c.note("too big, or not numbers");
    for n in [
        "79228162514264337593543950336",
        "8e28",
        "1e29",
        "1e400",
        "-1e400",
        "1e99999999999",
        "01",
        "+1",
        ".5",
        "1.",
        "-",
        "1e",
        "0x1",
        "Infinity",
        "1_000",
    ] {
        c.ask(post(
            "NUMBERS",
            "a",
            format!(r#"{{"type":"info","n":{n}}}"#),
        ))
        .await;
    }
    c
}

async fn json_nesting(mut c: Case) -> Case {
    fn nested(kind: &str, depth: usize, open: &str, inside: &str, close: &str) -> String {
        format!(
            r#"{{"type":"{kind}","a":{}{inside}{}}}"#,
            open.repeat(depth),
            close.repeat(depth)
        )
    }
    join(&mut c, "NESTING", &["host", "a", "b"]).await;
    for depth in 61..=65 {
        c.note(&format!("{depth} levels inside the message"));
        for (open, inside, close) in [
            ("[", "", "]"),
            ("[", "1", "]"),
            (r#"{"x":"#, "1", "}"),
            (r#"{"x":"#, "[]", "}"),
            (r#"{"x":"#, "{}", "}"),
        ] {
            let body = nested("info", depth, open, inside, close);
            c.ask(post("NESTING", "a", body)).await;
        }
    }
    c.note("63 can be read but not written, unless it is dropped before that");
    for depth in [62, 63, 64] {
        for id in ["a", "host"] {
            let body = nested("admin", depth, "[", "1", "]");
            c.ask(post("NESTING", id, body)).await;
        }
    }
    c.note("one that cannot be written counts as a chat message");
    for depth in [1, 63, 63, 63, 63, 1, 63] {
        let body = nested("chat", depth, "[", "1", "]");
        c.ask(post("NESTING", "a", body)).await;
    }
    c.note("very deep");
    c.ask(post("NESTING", "a", nested("info", 4000, "[", "", "]")))
        .await;
    c.ask(post("NESTING", "a", "[".repeat(8192))).await;
    c.ask(poll("NESTING", "b", "b")).await;
    c
}

fn numbered(kind: &str, n: usize) -> String {
    format!(r#"{{"type":"{kind}","n":{n}}}"#)
}

async fn delivery(mut c: Case) -> Case {
    join(&mut c, "DELIVERY", &["a", "b", "c"]).await;
    c.ask(post("DELIVERY", "a", numbered("info", 1))).await;
    c.ask(post("DELIVERY", "b", numbered("info", 2))).await;
    c.ask(post("DELIVERY", "a", numbered("info", 3))).await;
    c.note("everyone but the sender, in order, in one answer");
    for id in ["a", "b", "c"] {
        c.ask(poll("DELIVERY", id, id)).await;
    }
    c.note("one person in two rooms");
    c.ask(poll("DELIVERY2", "a", "Other")).await;
    c.ask(poll("DELIVERY2", "d", "d")).await;
    c.ask(post("DELIVERY2", "a", numbered("info", 4))).await;
    c.ask(poll("DELIVERY2", "d", "d")).await;
    c.ask(post("DELIVERY", "b", numbered("info", 5))).await;
    c.ask(poll("DELIVERY", "a", "a")).await;
    c.ask(poll("DELIVERY2", "a", "a")).await;
    c.note("alone");
    c.ask(poll("DELIVERY3", "a", "a")).await;
    c.ask(post("DELIVERY3", "a", numbered("info", 6))).await;
    c.ask(poll("DELIVERY3", "b", "b")).await;
    c.ask(poll("DELIVERY3", "a", "a")).await;
    c
}

async fn forged_from(mut c: Case) -> Case {
    send_each(
        &mut c,
        "FORGED",
        &[
            r#"{"type":"info","from":"host"}"#,
            r#"{"from":"host","type":"info","z":1}"#,
            r#"{"from":{"a":[1]},"type":"info"}"#,
            r#"{"type":"info","from":"x","b":1,"from":"y"}"#,
            r#"{"type":"info","From":"host","FROM":"host"}"#,
            r#"{"type":"info","from":"host"}"#,
            r#"{"from":null}"#,
        ],
    )
    .await;
    c
}

async fn held_polls(mut c: Case) -> Case {
    join(&mut c, "HELD", &["a", "b"]).await;
    c.note("let go by a message");
    let held = c.hold(poll("HELD", "a", "a")).await;
    c.ask(post("HELD", "b", numbered("info", 1))).await;
    c.let_go(held).await;
    c.note("at once when something waits");
    c.ask(post("HELD", "b", numbered("info", 2))).await;
    c.ask(post("HELD", "b", numbered("info", 3))).await;
    c.ask(poll("HELD", "a", "a")).await;
    c.note("not by one's own message, nor by one that is dropped or refused");
    let held = c.hold(poll("HELD", "a", "a")).await;
    c.ask(post("HELD", "a", numbered("info", 4))).await;
    c.ask(post("HELD", "b", typed("admin"))).await;
    c.ask(post("HELD", "b", "{")).await;
    c.ask(post("HELD", "x", typed("info"))).await;
    c.ask(post("HELD", "b", numbered("info", 5))).await;
    c.let_go(held).await;
    c.note("by someone who comes in");
    let held = c.hold(poll("HELD", "a", "a")).await;
    c.ask(poll("HELD", "c", "c")).await;
    c.let_go(held).await;
    c.note("everyone at the same time");
    c.ask(poll("HELD", "b", "b")).await;
    let first = c.hold(poll("HELD", "a", "a")).await;
    let second = c.hold(poll("HELD", "b", "b")).await;
    c.ask(post("HELD", "c", numbered("info", 6))).await;
    c.let_go(first).await;
    c.let_go(second).await;
    c.note("the client has said that nothing more will come");
    let mut held = c.hold(poll("HELD", "a", "a")).await;
    held.stream.shutdown().await.unwrap();
    sleep(Duration::from_millis(50)).await;
    c.ask(post("HELD", "b", numbered("info", 7))).await;
    c.let_go(held).await;
    c.note("the client has said more than its request");
    let held = c.hold(poll("HELD", "a", "a") + "more").await;
    c.ask(post("HELD", "b", numbered("info", 8))).await;
    c.let_go(held).await;
    c
}

async fn two_polls(mut c: Case) -> Case {
    join(&mut c, "TWOPOLLS", &["a", "b"]).await;
    let first = c.hold(poll("TWOPOLLS", "a", "a")).await;
    let second = c.hold(poll("TWOPOLLS", "a", "a")).await;
    c.note("the first");
    c.let_go(first).await;
    c.ask(post("TWOPOLLS", "b", numbered("info", 1))).await;
    c.note("the second");
    c.let_go(second).await;
    c.note("three in a row, and a message for the last");
    let first = c.hold(poll("TWOPOLLS", "a", "a")).await;
    let second = c.hold(poll("TWOPOLLS", "a", "a")).await;
    let third = c.hold(poll("TWOPOLLS", "a", "a")).await;
    c.let_go(first).await;
    c.let_go(second).await;
    c.ask(post("TWOPOLLS", "b", numbered("info", 2))).await;
    c.let_go(third).await;
    c.note("one that is refused lets nobody go");
    let held = c.hold(poll("TWOPOLLS", "a", "a")).await;
    c.ask(get("/r/TWOPOLLS/poll?id=a&v=3.5")).await;
    c.ask(post("TWOPOLLS", "b", numbered("info", 3))).await;
    c.let_go(held).await;
    c
}

async fn lost_poll(mut c: Case) -> Case {
    join(&mut c, "LOST", &["a", "b"]).await;
    let held = c.hold(poll("LOST", "a", "a")).await;
    drop(held);
    c.note("connection closed by the client");
    sleep(Duration::from_millis(50)).await;
    c.ask(post("LOST", "b", numbered("info", 1))).await;
    sleep(Duration::from_millis(50)).await;
    c.note("the message went with it");
    let held = c.hold(poll("LOST", "a", "a")).await;
    c.ask(post("LOST", "b", numbered("info", 2))).await;
    c.let_go(held).await;
    c.note("unless a new poll came first");
    let held = c.hold(poll("LOST", "a", "a")).await;
    drop(held);
    let held = c.hold(poll("LOST", "a", "a")).await;
    c.ask(post("LOST", "b", numbered("info", 3))).await;
    c.let_go(held).await;
    c
}

async fn full_room(mut c: Case) -> Case {
    c.note("p1 to p19 come in");
    for i in 1..20 {
        c.send_quietly(poll("FULL", &format!("p{i}"), &format!("P{i}")))
            .await
            .quietly()
            .await;
    }
    c.ask(poll("FULL", "p20", "P20")).await;
    c.ask(poll("FULL", "p21", "P21")).await;
    c.ask(poll("FULL", "p21", "P21")).await;
    c.ask(post("FULL", "p21", typed("info"))).await;
    c.note("the others go on");
    c.ask(post("FULL", "p20", typed("info"))).await;
    c.ask(poll("FULL", "p19", "P19")).await;
    c.ask(poll("FULL2", "p21", "P21")).await;
    c
}

async fn queue(mut c: Case) -> Case {
    join(&mut c, "QUEUE", &["a", "b"]).await;
    c.note("b sends 1 to 205");
    for n in 1..=205 {
        let answer = c
            .send_quietly(post("QUEUE", "b", numbered("info", n)))
            .await
            .quietly()
            .await;
        if !answer.starts_with("HTTP/1.1 204 ") {
            c.note(&format!("{n} was refused"));
        }
    }
    c.ask(poll("QUEUE", "c", "c")).await;
    c.ask(poll("QUEUE", "a", "a")).await;
    c.note("room again");
    c.ask(post("QUEUE", "b", numbered("info", 206))).await;
    c.ask(poll("QUEUE", "a", "a")).await;
    c
}

async fn flood_shared(mut c: Case) -> Case {
    join(&mut c, "SHARED", &["a", "b"]).await;
    for (n, kind) in FLOOD.iter().chain(&FLOOD).enumerate() {
        c.ask(post("SHARED", "a", numbered(kind, n))).await;
    }
    c.ask(post("SHARED", "a", numbered("info", 8))).await;
    c.ask(poll("SHARED", "b", "b")).await;
    for kind in FLOOD {
        let room = format!("ALONE{}", kind.len());
        join(&mut c, &room, &["a", "b"]).await;
        for n in 0..6 {
            c.ask(post(&room, "a", numbered(kind, n))).await;
        }
        c.ask(poll(&room, "b", "b")).await;
    }
    c
}

async fn flood_per_person(mut c: Case) -> Case {
    join(&mut c, "FLOOD", &["host", "a", "b"]).await;
    c.note("what is refused does not count");
    for body in ["{", r#"{"type":"Chat"}"#, r#"{"type":["chat"]}"#] {
        c.ask(post("FLOOD", "a", body)).await;
    }
    for id in ["a", "host", "b"] {
        c.note(&format!("6 from {id}"));
        for n in 1..=6 {
            c.ask(post("FLOOD", id, numbered("chat", n))).await;
        }
    }
    for id in ["a", "host", "b"] {
        c.ask(poll("FLOOD", id, id)).await;
    }
    c.note("each room counts apart");
    join(&mut c, "FLOOD2", &["a", "b"]).await;
    c.ask(post("FLOOD2", "a", numbered("chat", 7))).await;
    c.ask(poll("FLOOD2", "b", "b")).await;
    c
}

async fn host_only(mut c: Case) -> Case {
    join(&mut c, "HOSTONLY", &["host", "a", "b"]).await;
    c.note("from a guest");
    for kind in HOST_ONLY {
        c.ask(post("HOSTONLY", "a", typed(kind))).await;
    }
    c.ask(post("HOSTONLY", "a", typed("info"))).await;
    c.ask(poll("HOSTONLY", "b", "b")).await;
    c.note("from the host");
    for kind in HOST_ONLY {
        c.ask(post("HOSTONLY", "host", typed(kind))).await;
    }
    c.ask(poll("HOSTONLY", "b", "b")).await;
    c.note("the host is an id, not a name, and in any room");
    c.ask(poll("HOSTONLY2", "HOST", "host")).await;
    c.ask(poll("HOSTONLY2", "host", "x")).await;
    c.ask(post("HOSTONLY2", "HOST", typed("admin"))).await;
    c.ask(post("HOSTONLY2", "host", typed("go"))).await;
    c.ask(poll("HOSTONLY2", "HOST", "host")).await;
    c
}

async fn other_types(mut c: Case) -> Case {
    join(&mut c, "OTHERS", &["a", "b"]).await;
    for kind in [
        "open",
        "play",
        "pause",
        "seek",
        "state",
        "status",
        "ready",
        "sync",
        "hello",
        "info",
        "presence",
        "leave",
        "kick",
        "roulette",
        "roulette-vote",
        "roulette-veto",
        "roulette-open2",
        "ADMIN",
        "Go",
        " admin",
        "wait ",
        "",
    ] {
        c.ask(post("OTHERS", "a", typed(kind))).await;
    }
    c.ask(poll("OTHERS", "b", "b")).await;
    c
}

/// Whoever wins, one of the two polls gets the message and the other nothing.
async fn race_polls(mut c: Case) -> Case {
    const ROUNDS: usize = 60;
    let mut once = 0;
    for round in 0..ROUNDS {
        let room = format!("RACE{round}");
        for id in ["a", "b"] {
            c.send_quietly(poll(&room, id, id)).await.quietly().await;
        }
        let ask = poll(&room, "b", "b");
        let message = post(&room, "a", typed("info"));
        let (first, second, sent) = tokio::join!(
            c.send_quietly(&ask),
            c.send_quietly(&ask),
            c.send_quietly(&message)
        );
        sent.quietly().await;
        let mut polls = JoinSet::new();
        polls.spawn(first.quietly());
        polls.spawn(second.quietly());
        let mut got = String::new();
        while !polls.is_empty() {
            match timeout(Duration::from_millis(20), polls.join_next()).await {
                Ok(answer) => got += &answer.unwrap().unwrap(),
                // One came after the message was gone, and waits for another.
                Err(_) => {
                    c.send_quietly(post(&room, "a", typed("end")))
                        .await
                        .quietly()
                        .await;
                }
            }
        }
        once += usize::from(got.matches(r#""info""#).count() == 1);
    }
    c.note(&format!(
        "in {once} of {ROUNDS} rounds the message came once"
    ));
    c
}

async fn race_senders(mut c: Case) -> Case {
    const SENDERS: usize = 9;
    const EACH: usize = 20;
    c.send_quietly(poll("SENDERS", "r", "r"))
        .await
        .quietly()
        .await;
    let mut senders = JoinSet::new();
    for s in 0..SENDERS {
        let c = Case::new(c.port, c.pace);
        senders.spawn(async move {
            let id = format!("s{s}");
            c.send_quietly(poll("SENDERS", &id, &id))
                .await
                .quietly()
                .await;
            for n in 0..EACH {
                c.send_quietly(post(
                    "SENDERS",
                    &id,
                    format!(r#"{{"type":"{id}","n":{n}}}"#),
                ))
                .await
                .quietly()
                .await;
            }
        });
    }
    let mut got = String::new();
    let mut count = 0;
    while count < SENDERS * EACH {
        let body = c
            .send_quietly(poll("SENDERS", "r", "r"))
            .await
            .quietly()
            .await;
        count += body.matches(r#""n":"#).count();
        got += &body;
    }
    senders.join_all().await;
    let in_order = (0..SENDERS).all(|s| {
        let start = format!(r#"{{"type":"s{s}","n":"#);
        let numbers = got
            .split(&start)
            .skip(1)
            .map(|rest| rest.split(',').next().unwrap().parse::<usize>());
        numbers.eq((0..EACH).map(Ok))
    });
    c.note(&format!(
        "{count} messages, each sender's in order: {in_order}"
    ));
    c
}

async fn host_controls(peer: &mut Peer) -> Case {
    let mut c = Case::new(peer.port(), Pace::REAL);
    join(&mut c, "CONTROLS", &["host", "a", "b"]).await;
    c.note("off");
    for kind in CONTROLS {
        let held = c.hold(poll("CONTROLS", "b", "b")).await;
        c.ask(post("CONTROLS", "a", typed(kind))).await;
        c.let_go(held).await;
    }
    for round in 1..=2 {
        let held = c.hold(poll("CONTROLS", "b", "b")).await;
        peer.admin(true).await;
        c.note(&format!("switched on while b waits, {round}"));
        for kind in CONTROLS {
            c.ask(post("CONTROLS", "a", typed(kind))).await;
        }
        c.note("the host may");
        c.ask(post("CONTROLS", "host", typed("play"))).await;
        c.let_go(held).await;
        for kind in ["open", "pause", "seek", "admin"] {
            c.ask(post("CONTROLS", "host", typed(kind))).await;
        }
        c.note("the rest goes on");
        for kind in ["info", "Play", "roulette-vote"] {
            c.ask(post("CONTROLS", "a", typed(kind))).await;
        }
        c.ask(poll("CONTROLS", "b", "b")).await;
        let held = c.hold(poll("CONTROLS", "b", "b")).await;
        peer.admin(false).await;
        c.note(&format!("switched off while b waits, {round}"));
        c.ask(post("CONTROLS", "a", typed("play"))).await;
        c.let_go(held).await;
        for kind in ["open", "pause", "seek", "admin", "go"] {
            c.ask(post("CONTROLS", "a", typed(kind))).await;
        }
        c.ask(poll("CONTROLS", "b", "b")).await;
    }
    c
}

async fn another_host(peer: &mut Peer) -> Case {
    let mut c = Case::new(peer.port(), Pace::REAL);
    join(&mut c, "NEWHOST", &["host", "a%20b", "b"]).await;
    peer.host("a b").await;
    c.note("the host is now \"a b\"");
    c.ask(post("NEWHOST", "host", typed("admin"))).await;
    c.ask(post("NEWHOST", "a+b", typed("go"))).await;
    peer.admin(true).await;
    c.ask(post("NEWHOST", "host", typed("play"))).await;
    c.ask(post("NEWHOST", "a%20b", typed("pause"))).await;
    peer.admin(false).await;
    peer.host("host").await;
    c.note("and \"host\" again, host controls off");
    c.ask(post("NEWHOST", "a+b", typed("wait"))).await;
    c.ask(post("NEWHOST", "host", typed("roulette-ask"))).await;
    c.ask(poll("NEWHOST", "b", "b")).await;
    c
}
