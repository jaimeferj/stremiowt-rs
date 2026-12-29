//! The fast protocol of `docs/FAST.md`: who gets to know about it, its rules, and what is left of a change of line.
//! Whether everything else still holds over it, the other scenarios show in rooms of our own program.

use wt_protocol::{Msg, Value, json};

use super::relay::{
    TEXT, answer, asks, dropped_or_delivered, flood, host_only, joined, messages, same,
};
use super::scenarios;
use crate::log::Outcome;
use crate::person::{Person, Side};
use crate::raw::handshake;
use crate::room::Room;
use crate::tap::Break::{self, ToPerson, ToRelay};

const NOTE: &str = "X-WT-Fast: 1; turn=1\r\n";

/// What anyone gets who asks for a path that 3.6 does not have.
fn lost() -> String {
    answer("404 Not Found", TEXT, "Stremio Watch Together relay\n")
}

/// The original's relay has no streams, so there is nothing to try there.
async fn has_streams(room: &Room, host: &Person) -> Outcome<bool> {
    if host.side == Side::Cs {
        asks(room, &handshake(NOTE), &lost()).await?;
    }
    Ok(host.side != Side::Cs)
}

/// The numbers of what `from` said, as they reached this person's page.
fn numbers(person: &Person, from: &str) -> Vec<i64> {
    let all = person.page.heard().all("…");
    let said = all.iter().filter_map(|text| json::parse_msg(text).ok()?);
    said.filter(|msg| msg.str("type") == Some("seek") && msg.str("from") == Some(from))
        .filter_map(|msg| match msg.get("n") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        })
        .collect()
}

scenarios! {
    /// The header of our app changes nothing for the original's relay. Ours answers it, and only it.
    async fn fast_finding_out(room) {
        let ana = room.prepare("Ana").await?;
        let poll = |id: &str, name: &str, note: &str| format!("GET /r/WTTEST/poll?id={id}&name={name}&v=3.6 HTTP/1.1\r\nHost: x\r\n{note}\r\n");
        asks(&room, &poll("a", "Rita", ""), &messages(&[&joined("Rita", &["Rita"])])).await?;
        let got = room.raw(&poll("b", "Sam", NOTE)).await?;
        let sam = joined("Sam", &["Rita", "Sam"]);
        if ana.fast {
            let (_, body) = got.split_once("\r\n\r\n").unwrap_or_default();
            if !body.starts_with("1; visit=") || !body.ends_with(&format!("\n{sam}")) {
                return Err(format!("a poll with the header brought {got:?}"));
            }
        } else {
            same("a poll with the header", Ok(got), &messages(&[&sam]))?;
        }
        // From someone who was not told so, as our app before the first answer.
        let send = "POST /r/WTTEST/send?id=b HTTP/1.1\r\nHost: x\r\nContent-Length: 12\r\n\r\n{\"type\":\"x\"}";
        asks(&room, send, &dropped_or_delivered()).await?;
        asks(&room, &poll("a", "Rita", ""), &messages(&[&joined("Sam", &["Rita", "Sam"]), r#"{"type":"x","from":"Sam"}"#])).await?;

        room.step("no stream for a browser, nor for someone who only looks");
        has_streams(&room, &ana).await?;
        for request in [handshake(""), handshake("X-WT-Fast: 0\r\n"), format!("GET /fast HTTP/1.1\r\n{NOTE}\r\n")] {
            asks(&room, &request, &lost()).await?;
        }
        Ok(())
    }

    /// The limit on messages for someone on a stream.
    async fn fast_flood(room) {
        let ana = room.prepare("Ana").await?;
        if has_streams(&room, &ana).await? {
            flood(&room, true).await?;
        }
        Ok(())
    }

    /// What only the host may say, said by a guest over a stream.
    async fn fast_host_only(room) {
        let ana = room.prepare("Ana").await?;
        if has_streams(&room, &ana).await? {
            room.join(&ana).await?;
            let bea = room.enter("Bea").await?;
            host_only(&room, &ana, &bea, true).await?;
        }
        Ok(())
    }

    /// Streams break while they open, and later, while everyone talks: nothing is lost, nothing comes twice, all in order,
    /// and nobody seems to go or to come.
    async fn fast_drops(room) {
        let all = room.gather(["Ana", "Bea", "Cleo", "Dan"]).await?;
        // Those of the streams they are on now have to go first.
        let breaks: [&[Break]; 4] = [
            &[ToRelay(480), ToPerson(290)],
            &[ToRelay(100), ToPerson(100)],
            &[ToRelay(300), ToPerson(182)],
            &[ToPerson(0), ToRelay(260)],
        ];
        for (person, breaks) in all.iter().zip(breaks) {
            person.tap.break_streams(breaks);
            // Or a change of line would be over before anyone says a word.
            person.tap.far(40);
        }
        room.step("everyone talks, and lines break");
        // Jumps, because nothing limits them, and without a time, so that the pages leave them alone. It takes 45 s: the
        // third stream is tried after 30, and that one holds.
        const LAST: i64 = 224;
        for n in 0..=LAST {
            for person in &all {
                person.page.send(Msg::typed("seek").with("n", n));
                room.wait(50).await;
            }
            for person in all.iter().filter(|p| p.fast) {
                // All of them at once at the start, then Dan alone, polls and posts included.
                if n == 5 || person.name == "Dan" && n % 24 == 0 {
                    person.tap.cut();
                    person.tap.mend();
                }
            }
        }
        let wanted: Vec<i64> = (0..=LAST).collect();
        for person in &all {
            for other in all.iter().filter(|o| o.name != person.name) {
                let mut got = numbers(person, &other.name);
                for _ in 0..100 {
                    if got.len() >= wanted.len() {
                        break;
                    }
                    room.wait(100).await;
                    got = numbers(person, &other.name);
                }
                if other.side == Side::Cs {
                    // Its posts do not wait for each other.
                    got.sort_unstable();
                }
                if got != wanted {
                    return Err(format!("{} got from {}: {got:?}", person.name, other.name));
                }
            }
            person.tap.told().never(r#"{"type":"presence",…"#)?;
        }
        Ok(())
    }
}
