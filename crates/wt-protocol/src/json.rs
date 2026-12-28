//! JSON as `System.Text.Json` reads and writes it in the original program (`src/Json.cs`).
//! `tests/golden/dotnet.tsv` holds what the real code does; `interop/dotnet/golden` makes it.

use crate::{Decimal, Msg, Value};
use std::fmt::Write;

/// Containers that may be open at once, both reading and writing.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// Not JSON, or a number no `decimal` can hold.
    Unreadable,
    /// Too deeply nested to be written, or a double that is not finite.
    Unwritable,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            JsonError::Unreadable => "unreadable JSON",
            JsonError::Unwritable => "value that cannot be written as JSON",
        })
    }
}
impl std::error::Error for JsonError {}

pub fn parse(text: &str) -> Result<Value, JsonError> {
    let mut r = Reader { text, at: 0 };
    let v = r.value(0)?;
    r.space();
    if r.at == text.len() {
        Ok(v)
    } else {
        Err(JsonError::Unreadable)
    }
}

/// A message, or None when the text is JSON but not an object.
pub fn parse_msg(text: &str) -> Result<Option<Msg>, JsonError> {
    Ok(match parse(text)? {
        Value::Obj(m) => Some(m),
        _ => None,
    })
}

/// A poll answer: the objects of a list. Entries that are not objects are left out, anything but a list is empty.
pub fn parse_msgs(text: &str) -> Result<Vec<Msg>, JsonError> {
    Ok(match parse(text)? {
        Value::Arr(a) => a
            .into_iter()
            .filter_map(|v| match v {
                Value::Obj(m) => Some(m),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn take(&mut self, b: u8) -> bool {
        let found = self.peek() == Some(b);
        self.at += usize::from(found);
        found
    }

    fn need(&mut self, b: u8) -> Result<(), JsonError> {
        if self.take(b) {
            Ok(())
        } else {
            Err(JsonError::Unreadable)
        }
    }

    fn value(&mut self, open: usize) -> Result<Value, JsonError> {
        self.space();
        match self.peek() {
            Some(b'{') => self.object(open + 1),
            Some(b'[') => self.array(open + 1),
            Some(b'"') => self.string().map(Value::Str),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => {
                for (word, v) in [
                    ("true", Value::Bool(true)),
                    ("false", Value::Bool(false)),
                    ("null", Value::Null),
                ] {
                    if self.text[self.at..].starts_with(word) {
                        self.at += word.len();
                        return Ok(v);
                    }
                }
                Err(JsonError::Unreadable)
            }
        }
    }

    fn object(&mut self, open: usize) -> Result<Value, JsonError> {
        self.need(b'{')?;
        if open > MAX_DEPTH {
            return Err(JsonError::Unreadable);
        }
        let mut m = Msg::new();
        self.space();
        if self.take(b'}') {
            return Ok(Value::Obj(m));
        }
        loop {
            self.space();
            let key = self.string()?;
            self.space();
            self.need(b':')?;
            m.set(&key, self.value(open)?);
            self.space();
            if self.take(b'}') {
                return Ok(Value::Obj(m));
            }
            self.need(b',')?;
        }
    }

    fn array(&mut self, open: usize) -> Result<Value, JsonError> {
        self.need(b'[')?;
        if open > MAX_DEPTH {
            return Err(JsonError::Unreadable);
        }
        let mut a = Vec::new();
        self.space();
        if self.take(b']') {
            return Ok(Value::Arr(a));
        }
        loop {
            a.push(self.value(open)?);
            self.space();
            if self.take(b']') {
                return Ok(Value::Arr(a));
            }
            self.need(b',')?;
        }
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.need(b'"')?;
        let mut s = String::new();
        loop {
            let rest = &self.text[self.at..];
            let plain = rest
                .find(|c: char| c < ' ' || c == '"' || c == '\\')
                .ok_or(JsonError::Unreadable)?;
            s.push_str(&rest[..plain]);
            self.at += plain;
            if self.take(b'"') {
                return Ok(s);
            }
            self.need(b'\\')?;
            let escape = self.peek().ok_or(JsonError::Unreadable)?;
            self.at += 1;
            s.push(match escape {
                b'"' => '"',
                b'\\' => '\\',
                b'/' => '/',
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => self.escaped_char()?,
                _ => return Err(JsonError::Unreadable),
            });
        }
    }

    fn escaped_char(&mut self) -> Result<char, JsonError> {
        let first = self.hex4()?;
        if !(0xD800..0xE000).contains(&first) {
            return char::from_u32(first).ok_or(JsonError::Unreadable);
        }
        // Half a pair is an error to .NET, not a replacement character.
        self.need(b'\\')?;
        self.need(b'u')?;
        let second = self.hex4()?;
        if first >= 0xDC00 || !(0xDC00..0xE000).contains(&second) {
            return Err(JsonError::Unreadable);
        }
        char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
            .ok_or(JsonError::Unreadable)
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let digits = self
            .text
            .as_bytes()
            .get(self.at..self.at + 4)
            .ok_or(JsonError::Unreadable)?;
        self.at += 4;
        digits
            .iter()
            .try_fold(0, |n, b| Some(n * 16 + char::from(*b).to_digit(16)?))
            .ok_or(JsonError::Unreadable)
    }

    fn digits(&mut self) -> Result<(), JsonError> {
        let from = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        if self.at > from {
            Ok(())
        } else {
            Err(JsonError::Unreadable)
        }
    }

    fn number(&mut self) -> Result<Value, JsonError> {
        let from = self.at;
        self.take(b'-');
        if !self.take(b'0') {
            self.digits()?;
        }
        if self.take(b'.') {
            self.digits()?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            self.digits()?;
        }
        let text = &self.text[from..self.at];
        if let Ok(i) = text.parse::<i64>() {
            return Ok(Value::Int(i));
        }
        Decimal::parse(text)
            .map(Value::Dec)
            .ok_or(JsonError::Unreadable)
    }
}

pub fn write(value: &Value) -> Result<String, JsonError> {
    let mut out = String::new();
    write_value(&mut out, value, 0)?;
    Ok(out)
}

pub fn write_msg(msg: &Msg) -> Result<String, JsonError> {
    let mut out = String::new();
    write_object(&mut out, msg, 0)?;
    Ok(out)
}

fn write_value(out: &mut String, value: &Value, open: usize) -> Result<(), JsonError> {
    // .NET refuses to write anything, even a number, once this many containers are open.
    if open >= MAX_DEPTH {
        return Err(JsonError::Unwritable);
    }
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => write!(out, "{i}").expect("writing to a string"),
        Value::Dec(d) => write!(out, "{d}").expect("writing to a string"),
        Value::Double(d) => write_double(out, *d)?,
        Value::Str(s) => write_string(out, s),
        Value::Obj(m) => write_object(out, m, open)?,
        Value::Arr(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, v, open + 1)?;
            }
            out.push(']');
        }
    }
    Ok(())
}

fn write_object(out: &mut String, msg: &Msg, open: usize) -> Result<(), JsonError> {
    out.push('{');
    for (i, (k, v)) in msg.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_string(out, k);
        out.push(':');
        write_value(out, v, open + 1)?;
    }
    out.push('}');
    Ok(())
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' | '&' | '\'' | '+' | '<' | '>' | '`' => {
                write!(out, "\\u{:04X}", c as u32).expect("writing to a string")
            }
            ' '..='~' => out.push(c),
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(out, "\\u{unit:04X}").expect("writing to a string");
                }
            }
        }
    }
    out.push('"');
}

fn write_double(out: &mut String, d: f64) -> Result<(), JsonError> {
    if !d.is_finite() {
        return Err(JsonError::Unwritable);
    }
    if d.is_sign_negative() {
        out.push('-');
    }
    // Both languages pick the shortest digits that read back the same; only the layout differs.
    let short = format!("{:e}", d.abs());
    let (digits, exponent) = short.split_once('e').expect("always has an exponent");
    let digits: String = digits.chars().filter(|c| *c != '.').collect();
    let exponent: i32 = exponent.parse().expect("always a number");
    match exponent {
        17.. | ..-4 => {
            out.push_str(&digits[..1]);
            if digits.len() > 1 {
                out.push('.');
                out.push_str(&digits[1..]);
            }
            write!(
                out,
                "E{}{:02}",
                if exponent < 0 { '-' } else { '+' },
                exponent.abs()
            )
            .expect("writing to a string");
        }
        ..0 => {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-exponent - 1) as usize));
            out.push_str(&digits);
        }
        _ => {
            let whole = exponent as usize + 1;
            if digits.len() <= whole {
                out.push_str(&digits);
                out.extend(std::iter::repeat_n('0', whole - digits.len()));
            } else {
                write!(out, "{}.{}", &digits[..whole], &digits[whole..])
                    .expect("writing to a string");
            }
        }
    }
    Ok(())
}
