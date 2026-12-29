//! Every line of `golden/dotnet.tsv` is what the original `Invite.cs` did on real .NET 9 (`interop/invite.sh`).

use std::collections::BTreeMap;

use wt_invite::{Invite, ShortCodes};

fn unescape(s: &str) -> String {
    let mut parts = s.split("\\u");
    let mut out = parts.next().unwrap().to_owned();
    for part in parts {
        let (hex, rest) = part.split_at(4);
        out.push(char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap());
        out.push_str(rest);
    }
    out
}

/// The only invites we may refuse when the original reads them: see `is_allowed`.
fn is_refused_on_purpose(server: &str, room: &str) -> bool {
    let number = |n: &str, max: u32| n.parse().is_ok_and(|n: u32| n <= max) && !n.starts_with('0');
    let odd_text = !server.is_ascii() || server.contains('\n') || room.contains('\n');
    let odd_number = server.strip_prefix("http://").is_some_and(|rest| {
        let (ip, port) = rest.split_once(':').unwrap();
        !number(port, 65535) || !ip.split('.').all(|n| n == "0" || number(n, 255))
    });
    odd_text || odd_number
}

#[test]
fn matches_dotnet() {
    let mut wrong = Vec::new();
    let mut seen = BTreeMap::<&str, usize>::new();
    for line in include_str!("golden/dotnet.tsv").lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let (kind, input, want) = (fields[0], unescape(fields[1]), unescape(fields[2]));
        let show = |found: Option<String>| found.unwrap_or("-".into());
        let mut count = |kind| *seen.entry(kind).or_default() += 1;
        count(kind);
        let got = match kind {
            "make" => Invite {
                server: Some(input),
                room: "A1B2C3".into(),
                direct: None,
            }
            .code(),
            "parse" | "extra" => {
                let found = Invite::parse(&input);
                if want != "-" {
                    count("read");
                    let (server, room) = want.rsplit_once(' ').unwrap();
                    if found.is_none() && is_refused_on_purpose(server, room) {
                        count("refused");
                        continue;
                    }
                }
                // The original has no use for one without a server.
                show(found.and_then(|i| Some(format!("{} {}", i.server?, i.room))))
            }
            "typed" => show(ShortCodes::find(&input, false)),
            "anywhere" => show(ShortCodes::find(&input, true)),
            _ => panic!("{line}"),
        };
        if got != want {
            wrong.push(format!("{line}\n    here: {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(seen["extra"] >= 9);
    assert!(seen["make"] > 1000 && seen["parse"] > 1500 && seen["typed"] > 1500);
    assert!(
        seen["anywhere"] > 1500 && seen["refused"] < seen["read"] / 2,
        "{seen:?}"
    );
}

/// The original's Android app (`interop/android.sh`) reads invites with our extra field exactly like the PC one.
#[test]
fn android_reads_the_extra_field_like_dotnet() {
    let dotnet = include_str!("golden/dotnet.tsv").lines();
    let dotnet: Vec<_> = dotnet.filter_map(|l| l.strip_prefix("extra\t")).collect();
    let android: Vec<_> = include_str!("golden/android.tsv").lines().collect();
    assert_eq!(android, dotnet);
}
