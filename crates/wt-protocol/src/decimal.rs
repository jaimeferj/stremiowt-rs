//! .NET's `decimal`: the original keeps every number that is not a whole 64-bit one this way, so `12.50` stays `12.50`.

use std::fmt;

const MAX: u128 = (1 << 96) - 1;
const PRECISION: i64 = 29;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decimal {
    negative: bool,
    mantissa: u128,
    scale: u8,
}

impl Decimal {
    /// Reads a number already known to follow JSON's grammar. None when it does not fit.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (number, exponent) = match text.find(['e', 'E']) {
            Some(at) => (&text[..at], exponent(&text[at + 1..])),
            None => (text, 0),
        };
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        let all: Vec<u8> = whole
            .bytes()
            .chain(fraction.bytes())
            .map(|b| b - b'0')
            .collect();
        let zeros = all.iter().take_while(|d| **d == 0).count();
        let digits = &all[zeros..];
        // Where the point stands, counted from the first digit that is not zero.
        let mut e = whole.len() as i64 - zeros as i64 + exponent;
        if digits.is_empty() {
            let scale = (fraction.len() as i64 - exponent).clamp(0, 28) as u8;
            return Some(Self {
                negative,
                mantissa: 0,
                scale,
            });
        }
        if e > PRECISION {
            return None;
        }
        let mut next = digits.iter().copied().peekable();
        // .NET looks for a non-zero tail from the 30th written digit on, and so counts the half itself when it
        // stands there: such halves go up instead of to even. A lone zero before the point is not counted.
        let mut at = zeros - usize::from(whole == "0");
        let mut m: u128 = 0;
        while e > 0 || (next.peek().is_some() && e > -28) {
            let digit = next.peek().copied();
            if m > MAX / 10 || (m == MAX / 10 && digit.unwrap_or(0) > 5) {
                break;
            }
            m = m * 10 + u128::from(digit.unwrap_or(0));
            next.next();
            at += 1;
            e -= 1;
        }
        if let Some(digit) = next.next() {
            let to_even = at < 29 && next.all(|d| d == 0) && m & 1 == 0;
            if digit > 5 || (digit == 5 && !to_even) {
                m += 1;
                if m > MAX {
                    m = MAX / 10 + 1;
                    e += 1;
                }
            }
        }
        if e > 0 {
            return None;
        }
        if e <= -PRECISION {
            return Some(Self {
                negative,
                mantissa: 0,
                scale: 28,
            });
        }
        Some(Self {
            negative,
            mantissa: m,
            scale: -e as u8,
        })
    }

    /// The conversion .NET does, which is not always the nearest double.
    pub fn to_f64(self) -> f64 {
        const TWO_64: f64 = 18446744073709551616.0;
        const POWERS: [f64; 29] = [
            1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
            1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28,
        ];
        let low = self.mantissa as u64 as f64;
        let high = (self.mantissa >> 64) as f64;
        let v = (low + high * TWO_64) / POWERS[usize::from(self.scale)];
        if self.negative { -v } else { v }
    }

    /// Rounded to a whole number, halves to even. None when it needs more than 64 bits.
    pub fn round_to_i64(self) -> Option<i64> {
        let unit = 10u128.pow(self.scale.into());
        let (mut whole, rest) = (self.mantissa / unit, self.mantissa % unit);
        if rest * 2 > unit || (rest * 2 == unit && whole & 1 == 1) {
            whole += 1;
        }
        let whole = i128::try_from(whole).ok()?;
        i64::try_from(if self.negative { -whole } else { whole }).ok()
    }
}

fn exponent(text: &str) -> i64 {
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    // Anything this large is far outside a decimal either way; keep it small enough to add to.
    sign * digits.parse::<i64>().unwrap_or(i64::MAX).min(1 << 40)
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scale = usize::from(self.scale);
        let digits = format!("{:0>width$}", self.mantissa, width = scale + 1);
        let (whole, fraction) = digits.split_at(digits.len() - scale);
        if self.negative && self.mantissa != 0 {
            f.write_str("-")?;
        }
        f.write_str(whole)?;
        if scale > 0 {
            write!(f, ".{fraction}")
        } else {
            Ok(())
        }
    }
}
