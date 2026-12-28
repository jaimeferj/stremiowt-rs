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
