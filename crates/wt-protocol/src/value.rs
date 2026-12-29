use crate::Decimal;

/// A JSON value as the original program holds it: numbers read from text are integers or decimals, never doubles.
/// `Double` only appears in values we compute ourselves.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Dec(Decimal),
    Double(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Msg),
}

/// A JSON object that keeps the order of its keys, like a .NET `Dictionary` that is only added to:
/// setting a key that exists changes the value and leaves it where it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Msg(Vec<(String, Value)>);

impl Msg {
    pub fn new() -> Self {
        Self::default()
    }

    /// An object whose first key is `type`.
    pub fn typed(kind: &str) -> Self {
        Self::new().with("type", kind)
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.set(key, value);
        self
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        let value = value.into();
        match self.0.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((key.to_owned(), value)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Drop an extension without changing the order of the original fields.
    pub fn remove(&mut self, key: &str) {
        self.0.retain(|(k, _)| k != key);
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// `type`, when it is a string.
    pub fn kind(&self) -> Option<&str> {
        self.str("type")
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    /// `from`, or `?` as the original shows when it is missing.
    pub fn from_name(&self) -> &str {
        self.str("from").unwrap_or("?")
    }

    /// True only for a real `true`. Missing, null and other types are false.
    pub fn flag(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Value::Bool(true)))
    }

    pub fn arr(&self, key: &str) -> Option<&[Value]> {
        match self.get(key)? {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn obj(&self, key: &str) -> Option<&Msg> {
        match self.get(key)? {
            Value::Obj(o) => Some(o),
            _ => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What `Convert.ToDouble` and `Convert.ToInt32` do when they throw. The original drops the whole message then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotANumber;

impl std::fmt::Display for NotANumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not a number")
    }
}
impl std::error::Error for NotANumber {}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&Msg> {
        match self {
            Value::Obj(o) => Some(o),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// `Convert.ToDouble`: null is 0, booleans are 0 or 1, text is parsed, lists and objects fail.
    pub fn to_f64(&self) -> Result<f64, NotANumber> {
        match self {
            Value::Null => Ok(0.0),
            Value::Bool(b) => Ok(f64::from(u8::from(*b))),
            Value::Int(i) => Ok(*i as f64),
            Value::Dec(d) => Ok(d.to_f64()),
            Value::Double(d) => Ok(*d),
            Value::Str(s) => parse_f64(s),
            Value::Arr(_) | Value::Obj(_) => Err(NotANumber),
        }
    }

    /// `Convert.ToInt32`: like [`Value::to_f64`], rounding halves to even and failing outside 32 bits.
    pub fn to_i32(&self) -> Result<i32, NotANumber> {
        let wide = match self {
            Value::Null => 0,
            Value::Bool(b) => i64::from(*b),
            Value::Int(i) => *i,
            Value::Dec(d) => d.round_to_i64().ok_or(NotANumber)?,
            Value::Double(d) => {
                let r = d.round_ties_even();
                if !(-2147483648.0..=2147483647.0).contains(&r) {
                    return Err(NotANumber);
                }
                r as i64
            }
            Value::Str(s) => return crate::text::parse_i32(s).ok_or(NotANumber),
            Value::Arr(_) | Value::Obj(_) => return Err(NotANumber),
        };
        i32::try_from(wide).map_err(|_| NotANumber)
    }
}

fn parse_f64(s: &str) -> Result<f64, NotANumber> {
    let t = s.trim_matches(|c: char| matches!(c, '\t'..='\r' | ' '));
    match t.trim_start_matches(['+', '-']) {
        "Infinity" | "∞" => {
            return Ok(if t.starts_with('-') {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            });
        }
        "NaN" => return Ok(f64::NAN),
        _ => {}
    }
    // Rust also reads "inf" and "nan" in any case, .NET reads thousands separators; neither is worth more than this.
    if !t
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return Err(NotANumber);
    }
    t.parse().map_err(|_| NotANumber)
}

macro_rules! into_value {
    ($($t:ty => |$v:ident| $e:expr),* $(,)?) => { $(impl From<$t> for Value { fn from($v: $t) -> Self { $e } })* };
}
into_value! {
    bool => |v| Value::Bool(v),
    i32 => |v| Value::Int(v.into()),
    i64 => |v| Value::Int(v),
    u32 => |v| Value::Int(v.into()),
    usize => |v| Value::Int(v as i64),
    f64 => |v| Value::Double(v),
    &str => |v| Value::Str(v.to_owned()),
    String => |v| Value::Str(v),
    &String => |v| Value::Str(v.clone()),
    Msg => |v| Value::Obj(v),
    Decimal => |v| Value::Dec(v),
}
impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(v: Vec<T>) -> Self {
        Value::Arr(v.into_iter().map(Into::into).collect())
    }
}
impl From<&[String]> for Value {
    fn from(v: &[String]) -> Self {
        Value::Arr(v.iter().map(Into::into).collect())
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Null, Into::into)
    }
}
impl FromIterator<(String, Value)> for Msg {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(iter: I) -> Self {
        let mut m = Msg::new();
        for (k, v) in iter {
            m.set(&k, v);
        }
        m
    }
}
