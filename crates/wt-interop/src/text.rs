//! JSON as a page writes it, and the patterns scenarios use to say what they expect.

use wt_protocol::{Value, json};

/// What `JSON.stringify` gives: letters as they are, whole numbers without a point.
pub fn js(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

/// Any JSON text in the form patterns are compared with: order and numbers as they came, letters readable.
pub fn plain(text: &str) -> String {
    json::parse(text).map_or_else(|_| text.to_owned(), |v| js(&v))
}

fn write(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Dec(d) => out.push_str(&d.to_string()),
        Value::Double(d) if d.is_finite() => out.push_str(&(d + 0.0).to_string()),
        Value::Double(_) => out.push_str("null"),
        Value::Str(s) => string(s, out),
        Value::Arr(items) => list(out, "[]", items.iter(), write),
        Value::Obj(msg) => list(out, "{}", msg.iter(), |(key, value), out| {
            string(key, out);
            out.push(':');
            write(value, out);
        }),
    }
}

fn list<T>(
    out: &mut String,
    ends: &str,
    items: impl Iterator<Item = T>,
    each: impl Fn(T, &mut String),
) {
    out.push_str(&ends[..1]);
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }
        each(item, out);
    }
    out.push_str(&ends[1..]);
}

fn string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Whether a JSON text in [`plain`] form is what a pattern says. In a pattern, `*` stands for one whole value
/// (or for any text inside a string) and `…` for the rest, whatever it is. Nothing else is forgiven: a field
/// more, less or in another place, or `1.0` for `1`, is a difference.
pub fn fits(pattern: &str, text: &str) -> bool {
    let (mut pattern, mut text, mut in_string) = (pattern, text, false);
    loop {
        let Some(p) = pattern.chars().next() else {
            return text.is_empty();
        };
        pattern = &pattern[p.len_utf8()..];
        match p {
            '…' => return true,
            '*' if in_string => {
                return text
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain([text.len()])
                    .any(|i| fits_in_string(pattern, &text[i..]));
            }
            '*' => match value_length(text) {
                Some(n) => text = &text[n..],
                None => return false,
            },
            _ => {
                let Some(rest) = text.strip_prefix(p) else {
                    return false;
                };
                text = rest;
                // `\"` inside a string: both sides have it, the quote must not count.
                if p == '\\' {
                    let (Some(a), Some(b)) = (pattern.chars().next(), text.chars().next()) else {
                        return false;
                    };
                    if a != b {
                        return false;
                    }
                    pattern = &pattern[a.len_utf8()..];
                    text = &text[b.len_utf8()..];
                } else if p == '"' {
                    in_string = !in_string;
                }
            }
        }
    }
}

/// What a room in which everyone has a clock adds to the messages of before (`docs/FAST.md`, section 9).
const OF_THE_CLOCK: [&str; 5] = ["rsClock", "exact", "doubt", "me", "waits"];

/// [`fits`], for such a room: those count only where the pattern names them.
pub fn fits_with_clock(pattern: &str, text: &str) -> bool {
    let Ok(Some(mut msg)) = json::parse_msg(text) else {
        return false;
    };
    for name in OF_THE_CLOCK {
        if !pattern.contains(&format!("\"{name}\":")) {
            msg.remove(name);
        }
    }
    fits(pattern, &js(&msg.into()))
}

fn fits_in_string(pattern: &str, text: &str) -> bool {
    // A quote that both sides close brings `fits` back outside, so it only has to start inside.
    fits(&format!("\"{pattern}"), &format!("\"{text}"))
}

/// How much of the text its first JSON value takes.
fn value_length(text: &str) -> Option<usize> {
    let (mut depth, mut in_string, mut escaped) = (0, false, false);
    for (i, c) in text.char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            if !in_string && depth == 0 {
                return Some(i + 1);
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' | '{' => depth += 1,
            ']' | '}' | ',' if depth == 0 => return (i > 0).then_some(i),
            ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }
    (depth == 0 && !in_string && !text.is_empty()).then_some(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_is_one_value() {
        let text = r#"{"type":"seek","time":61500.25,"paused":false,"from":"Léo"}"#;
        assert!(fits(text, text));
        assert!(fits(
            r#"{"type":"seek","time":*,"paused":false,"from":"Léo"}"#,
            text
        ));
        assert!(fits(
            r#"{"type":"seek","time":*,"paused":*,"from":*}"#,
            text
        ));
        assert!(fits(r#"{"type":"seek",…"#, text));
        assert!(!fits(r#"{"type":"seek","time":*}"#, text));
        assert!(!fits(r#"{"type":"seek","time":*,"from":"Léo"}"#, text));
        assert!(fits(r#"{"a":*,"b":1}"#, r#"{"a":[1,{"c":"},"}],"b":1}"#));
        assert!(!fits(r#"{"a":1}"#, r#"{"a":1.0}"#));
    }

    #[test]
    fn what_the_clock_adds_counts_where_it_is_asked_for() {
        let text = r#"{"type":"go","paused":false,"time":5,"exact":true,"rsClock":{"id":1}}"#;
        let plain = r#"{"type":"go","paused":false,"time":5}"#;
        let named = r#"{"type":"go","paused":false,"time":5,"rsClock":{"id":2}}"#;
        assert!(fits_with_clock(plain, text) && !fits(plain, text));
        assert!(!fits_with_clock(named, text));
        assert!(fits_with_clock(&named.replace('2', "*"), text));
        // Nothing else is forgiven.
        assert!(!fits_with_clock(plain, &text.replace("exact", "other")));
        assert!(!fits_with_clock(plain, &text.replace("false", "true")));
    }

    #[test]
    fn a_star_in_a_string_is_any_text() {
        let text = r#"{"text":"En retard de 3 \"s\", oui","n":1}"#;
        assert!(fits(r#"{"text":"En retard*","n":1}"#, text));
        assert!(fits(r#"{"text":"*oui","n":*}"#, text));
        assert!(!fits(r#"{"text":"*non","n":1}"#, text));
        assert!(!fits(r#"{"text":"En retard*","n":2}"#, text));
    }

    #[test]
    fn numbers_as_a_page_writes_them() {
        let value = |d: f64| js(&Value::Double(d));
        assert_eq!(value(61500.0), "61500");
        assert_eq!(value(61500.25), "61500.25");
        assert_eq!(value(-0.0), "0");
        assert_eq!(
            plain(r#"{"a":1.50,"b":"Léo & co"}"#),
            r#"{"a":1.50,"b":"Léo & co"}"#
        );
    }
}
