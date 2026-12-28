//! Every line of `golden/dotnet.tsv` is what real .NET 9 did with the original `Json.cs`.

use wt_protocol::{Msg, Value, json, text};

fn unescape(s: &str) -> String {
    let mut units = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(hex) = rest.strip_prefix("\\u") {
            units.push(u16::from_str_radix(&hex[..4], 16).unwrap());
            rest = &hex[4..];
        } else {
            units.push(rest.as_bytes()[0].into());
            rest = &rest[1..];
        }
    }
    String::from_utf16_lossy(&units)
}

fn bits(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).unwrap())
}

fn hex(d: f64) -> String {
    format!("{:016x}", d.to_bits())
}

fn number(raw: &str) -> Option<Value> {
    json::parse_msg(&format!("{{\"n\":{raw}}}"))
        .ok()??
        .get("n")
        .cloned()
}

#[test]
fn matches_dotnet() {
    let mut wrong = Vec::new();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for line in include_str!("golden/dotnet.tsv").lines() {
        let mut parts = line.split('\t');
        let (kind, raw, want) = (
            parts.next().unwrap(),
            parts.next().unwrap(),
            unescape(parts.next().unwrap()),
        );
        let input = unescape(raw);
        *seen.entry(kind.to_owned()).or_default() += 1;
        let got = match kind {
            // A lone surrogate cannot exist in a Rust string: it is U+FFFD here, and .NET writes it as that.
            "string" => json::write(&input.as_str().into()).unwrap(),
            "double" => json::write_msg(&Msg::new().with("d", bits(&input))).unwrap(),
            "roundtrip" => match json::parse_msg(&input) {
                Err(_) => "BAD".into(),
                Ok(None) => "NULL".into(),
                Ok(Some(m)) => json::write_msg(&m).unwrap_or("DEEP".into()),
            },
            "todouble" => {
                number(&input)
                    .and_then(|v| v.to_f64().ok())
                    .map_or("THROW".into(), |d| {
                        // .NET and Rust set different sign bits on NaN.
                        if d.is_nan() { want.clone() } else { hex(d) }
                    })
            }
            "toint" => number(&input)
                .and_then(|v| v.to_i32().ok())
                .map_or("THROW".into(), |i| i.to_string()),
            "unescape" => text::unescape_url(&input),
            "escape" => text::escape_url(&input),
            "tryint" => text::parse_i32(&input).unwrap_or(0).to_string(),
            "blank" => if text::is_blank(&input) {
                ""
            } else {
                "not blank"
            }
            .into(),
            "round1" => hex(text::round1(bits(&input))),
            "round0" => hex(bits(&input).round_ties_even()),
            "utf8" => {
                let bytes: Vec<u8> = (0..input.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&input[i..i + 2], 16).unwrap())
                    .collect();
                String::from_utf8_lossy(&bytes).into_owned()
            }
            _ if kind.starts_with("sort:") => {
                let mut names: Vec<String> = input.split('|').map(Into::into).collect();
                text::sort_names(&mut names);
                names.join("|")
            }
            _ => panic!("unknown kind {kind}"),
        };
        if got != want {
            wrong.push(format!("{kind}\t{raw}\n   want {want}\n   got  {got}"));
        }
    }
    assert!(seen.len() >= 14, "the vectors are incomplete: {seen:?}");
    assert!(
        wrong.is_empty(),
        "{} differ from .NET:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
}

#[test]
fn only_dotnet_blanks_are_blank() {
    let listed: Vec<String> = include_str!("golden/dotnet.tsv")
        .lines()
        .filter_map(|l| l.strip_prefix("blank\t"))
        .map(|l| unescape(l.split('\t').next().unwrap()))
        .collect();
    for c in (0..0x3100).filter_map(char::from_u32) {
        assert_eq!(
            text::is_blank(&c.to_string()),
            listed.contains(&c.to_string()),
            "U+{:04X}",
            c as u32
        );
    }
}

#[test]
fn cuts_by_utf16_units() {
    assert_eq!(text::cut_utf16("abc", 3), "abc");
    assert_eq!(text::cut_utf16("abcd", 3), "abc");
    assert_eq!(text::cut_utf16("ab🔥c", 4), "ab🔥");
    assert_eq!(text::cut_utf16("ab🔥c", 3), "ab\u{fffd}");
    assert_eq!(text::len_utf16("ab🔥é"), 5);
}

/// A value as `golden/netfx.tsv` lists it.
fn tokens(value: &Value, to: &mut Vec<String>) {
    match value {
        Value::Null => to.push("null".into()),
        Value::Bool(b) => to.push(b.to_string()),
        Value::Str(s) => to.push(format!("s:{s}")),
        Value::Arr(a) => {
            to.push("[".into());
            a.iter().for_each(|v| tokens(v, to));
            to.push("]".into());
        }
        Value::Obj(m) => {
            to.push("{".into());
            for (k, v) in m.iter() {
                to.push(format!("k:{k}"));
                tokens(v, to);
            }
            to.push("}".into());
        }
        number => to.push(format!("n:{}", hex(number.to_f64().unwrap()))),
    }
}

/// Equal, and numbers as near as they can be: read from text they are decimals here, with 28 places, and doubles in part there.
fn same(ours: &str, theirs: &str) -> bool {
    match (ours.strip_prefix("n:"), theirs.strip_prefix("n:")) {
        (Some(a), Some(b)) => (bits(a) - bits(b)).abs() <= f64::max(1e-28, bits(b).abs() * 1e-15),
        _ => ours == theirs,
    }
}

/// The original's Windows program runs on .NET Framework, which writes and reads JSON with other code than .NET 9.
/// Each line of `golden/netfx.tsv` is a JSON text and its content: of what Windows writes, what it was given to write, and of what
/// the others and we write, what Windows reads in it. We must find the same content in both.
#[test]
fn understands_windows_and_is_understood() {
    let (mut wrong, mut seen, mut too_large) = (Vec::new(), [0, 0], 0);
    for line in include_str!("golden/netfx.tsv").lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [who, raw, says] = parts[..] else {
            panic!("{line}")
        };
        seen[usize::from(who == "netfx")] += 1;
        let theirs: Vec<String> = says.split(' ').map(unescape).collect();
        let ours = match json::parse_msg(&unescape(raw)) {
            Ok(Some(m)) => {
                let mut list = Vec::new();
                tokens(&Value::Obj(m), &mut list);
                list
            }
            // Beyond what a decimal holds, .NET 9 cannot read it either.
            Err(_)
                if theirs
                    .iter()
                    .filter_map(|t| t.strip_prefix("n:"))
                    .any(|n| bits(n).abs() > 7.9e28) =>
            {
                too_large += 1;
                continue;
            }
            _ => vec!["BAD".into()],
        };
        // Windows takes `__type` for the name of a .NET class. Nobody sends one.
        let same = ours.len() == theirs.len() && ours.iter().zip(&theirs).all(|(a, b)| same(a, b));
        if !same && !raw.contains("__type") {
            wrong.push(format!(
                "{who}\t{raw}\n   theirs {says}\n   ours   {}",
                ours.join(" ")
            ));
        }
    }
    assert!(
        seen[0] > 2000 && seen[1] > 2000,
        "incomplete: {seen:?} lines"
    );
    assert!(
        too_large < 10,
        "{too_large} numbers too large for a decimal"
    );
    assert!(
        wrong.is_empty(),
        "{} differ from .NET Framework:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
}

/// Android escapes `/` and leaves the rest of the text as it is.
#[test]
fn understands_android() {
    let sent =
        r#"{"type":"chat","text":"https:\/\/a.b\/c <é🔥> \"\u0001","time":61500,"paused":false}"#;
    let m = json::parse_msg(sent).unwrap().unwrap();
    let mut list = Vec::new();
    tokens(&Value::Obj(m), &mut list);
    let time = format!("n:{}", hex(61500.0));
    assert_eq!(
        list,
        [
            "{",
            "k:type",
            "s:chat",
            "k:text",
            "s:https://a.b/c <é🔥> \"\u{1}",
            "k:time",
            &time,
            "k:paused",
            "false",
            "}"
        ]
    );
}
