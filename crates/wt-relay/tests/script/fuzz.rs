//! Random requests, the same ones for two relays. Nothing here is recorded: a difference prints the request.

use super::*;
use std::collections::BTreeMap;

/// Enough to tell requests apart; the same numbers on every machine.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

const HEAD_BITS: &[&[u8]] = &[
    b" ",
    b"  ",
    b"\r\n",
    b"\n",
    b"\r",
    b"\r\n\r\n",
    b"?",
    b"&",
    b"=",
    b"%",
    b"%4",
    b"%41",
    b"%C3%A9",
    b"%e2%82",
    b"%ED%A0%80",
    b"%F0%9F%94%A5",
    b"%0A",
    b"+",
    b"/",
    b"//",
    b":",
    b"\0",
    b"\t",
    b"\xff",
    b"\xa0",
    b"\x85",
    b"\xc3\xa9",
    b"#",
    b"id=",
    b"&id=b",
    b"&v=3.6",
    b"&name=",
    b"Content-Length: 2\r\n",
    b"content-length:3",
    b"-",
    b"0",
    b"9",
    b"99999999999",
    b"POST",
    b"GET",
    b"poll",
    b"send",
    b"r/",
];

const BODY_BITS: &[&[u8]] = &[
    b"{",
    b"}",
    b"[",
    b"]",
    b",",
    b":",
    b"\"",
    b"\\",
    b"\\u",
    b"\\u00e9",
    b"\\ud83d",
    b"\\udd25",
    b"\\ud83d\\udd25",
    b"\\n",
    b"\\/",
    b"\"type\":",
    b"\"from\":",
    b"\"admin\"",
    b"\"chat\"",
    b"\"a\":",
    b"\"a\":1,",
    b"1",
    b"-",
    b"0",
    b".",
    b"e",
    b"E+",
    b"1.50",
    b"1e5",
    b"1e-7",
    b"12345678901234567890",
    b"1234567890.123456789012345678901",
    b"true",
    b"false",
    b"null",
    b" ",
    b"\t",
    b"\n",
    b"\0",
    b"\x7f",
    b"\xff",
    b"\xc3\xa9",
    b"\xe2\x80\xa8",
    b"\xf0\x9f\x94\xa5",
    b"\xf0\x9f",
    b"<",
    b"&",
    b"'",
    b"/",
    b"//",
    b"/*",
    b"\xef\xbb\xbf",
];

/// Puts in, takes out, repeats or replaces a few times.
fn spoil(dice: &mut Dice, bytes: &mut Vec<u8>, bits: &[&[u8]]) {
    for _ in 0..=dice.below(4) {
        let at = dice.below(bytes.len() + 1);
        let to = (at + dice.below(6)).min(bytes.len());
        match dice.below(4) {
            0 => drop(bytes.drain(at..to)),
            1 => drop(bytes.splice(at..to, dice.pick(bits).iter().copied())),
            2 => {
                let again = bytes[at..to].to_vec();
                drop(bytes.splice(at..at, again));
            }
            _ => drop(bytes.splice(at..at, dice.pick(bits).iter().copied())),
        }
    }
}

/// Which request of a round is the spoiled one.
const SPOILED: usize = 2;

/// Two people in a room of their own, one spoiled request, and what the other person got.
fn round(dice: &mut Dice, n: usize) -> [Vec<u8>; 4] {
    let room = format!("F{n}");
    let join = |id: &str| poll(&room, id, id).into_bytes();
    let body = dice.pick::<str>(&[
        r#"{"type":"info","a":[1,2.50,{"b":null}],"text":"é <x> 'y'","from":"z"}"#,
        r#"{"a":-0.0,"b":1e3,"type":"info","a":{"c":[],"d":{}}}"#,
        r#" { "type" : "chat" , "text" : "café 🔥 \"q\" \\ \/" } "#,
        r#"{"type":"seek","t":1234.5678,"x":[true,false]}"#,
    ]);
    let mut body = body.as_bytes().to_vec();
    let asked = match dice.below(3) {
        0 => {
            spoil(dice, &mut body, BODY_BITS);
            post(&room, "a", &body)
        }
        1 => {
            let mut whole = post(&room, "a", &body);
            let head = whole.len() - body.len();
            let mut start = whole[..head].to_vec();
            spoil(dice, &mut start, HEAD_BITS);
            whole.splice(..head, start);
            whole
        }
        _ => {
            let mut head =
                get(&format!("/r/{room}/poll?id=c&name=Ana+B%C3%A9a%20&v=3.6")).into_bytes();
            spoil(dice, &mut head, HEAD_BITS);
            head
        }
    };
    [join("a"), join("b"), asked, join("b")]
}

/// What a relay does with a request, at once or when the client says that nothing more will come. The client does not
/// say so from the start: if it has, how a connection with something unread ends is a matter of microseconds, in the
/// original too.
async fn seen(port: u16, request: &[u8]) -> String {
    let c = Case::new(port, Pace::REAL);
    let mut asked = c.send_quietly(request).await;
    for when in ["", ", once the client stops"] {
        if timeout(Duration::from_millis(250), asked.stream.peek(&mut [0]))
            .await
            .is_ok()
        {
            let answer = asked.end().await;
            return format!("{} ({}{when})", show(&answer.bytes), answer.end);
        }
        asked.stream.shutdown().await.unwrap();
    }
    "held".to_owned()
}

/// The first word that says something: a status, or that there was none.
fn sort_of(answer: &str) -> String {
    let status = answer
        .strip_prefix("HTTP/1.1 ")
        .and_then(|rest| rest.get(..3));
    status
        .unwrap_or(if answer == "held" { "held" } else { "silence" })
        .to_owned()
}

pub struct Outcome {
    /// Each request that was not answered alike, with both answers.
    pub different: Vec<String>,
    /// How often the spoiled requests got each status.
    pub sorts: BTreeMap<String, usize>,
}

/// Asks both relays the same things.
pub async fn compare(one: u16, other: u16, rounds: usize, seed: u64) -> Outcome {
    let mut dice = Dice(seed);
    let mut running = JoinSet::new();
    let mut done = Vec::new();
    for n in 0..rounds {
        let requests = round(&mut dice, n);
        running.spawn(async move {
            let mut sort = String::new();
            for (at, request) in requests.iter().enumerate() {
                let (one, other) = tokio::join!(seen(one, request), seen(other, request));
                if at == SPOILED {
                    sort = sort_of(&one);
                }
                if one != other {
                    let difference = format!("> {}\n1 {one}\n2 {other}\n", show(request));
                    return (sort, Some(difference));
                }
            }
            (sort, None)
        });
        if running.len() >= 32 {
            done.push(running.join_next().await.unwrap().unwrap());
        }
    }
    done.extend(running.join_all().await);
    let mut outcome = Outcome {
        different: Vec::new(),
        sorts: BTreeMap::new(),
    };
    for (sort, difference) in done {
        *outcome.sorts.entry(sort).or_default() += 1;
        outcome.different.extend(difference);
    }
    outcome
}
