//! JavaScript semantics that are visible in API responses: number and date
//! formatting, `new Date(text)`, `parseInt` and `parseFloat`. All local-time operations use UTC, like the containers.

use std::str::FromStr;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Number, Value};

/// A number as `JSON.stringify` prints it (`10`, not `10.0`; NaN becomes null).
pub fn num(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        return Value::from(n as i64);
    }
    Number::from_f64(n).map_or(Value::Null, Value::Number)
}

/// `Decimal.prototype.toNumber()` followed by `JSON.stringify`.
pub fn dec_num(d: Decimal) -> Value {
    num(to_f64(d))
}

/// `Decimal.prototype.toString()`: no trailing zeros.
pub fn dec_str(d: Decimal) -> String {
    d.normalize().to_string()
}

pub fn to_f64(d: Decimal) -> f64 {
    // Parsing the text gives the nearest double, as decimal.js does.
    d.to_string().parse().unwrap_or(f64::NAN)
}

/// `new Decimal(number)`: uses the shortest text form of the double.
pub fn decimal_from_f64(n: f64) -> Option<Decimal> {
    if !n.is_finite() {
        return None;
    }
    Decimal::from_str(&n.to_string()).ok()
}

/// `new Decimal(text)` for user-supplied text.
pub fn decimal_from_text(s: &str) -> Option<Decimal> {
    if s.is_empty() || s.contains('_') || s.contains(char::is_whitespace) {
        return None;
    }
    Decimal::from_str(s).or_else(|_| Decimal::from_scientific(s)).ok()
}

/// `String(number)`.
pub fn num_str(n: f64) -> String {
    if n.is_nan() { "NaN".into() } else { n.to_string() }
}

/// `Date.prototype.toISOString()` / JSON form of a Date.
pub fn iso(t: DateTime<Utc>) -> String {
    let millis = t.timestamp_subsec_millis();
    let year = t.year();
    let rest = t.format("-%m-%dT%H:%M:%S");
    if (0..=9999).contains(&year) {
        format!("{year:04}{rest}.{millis:03}Z")
    } else {
        format!("{}{:06}{rest}.{millis:03}Z", if year < 0 { '-' } else { '+' }, year.abs())
    }
}

pub fn iso_opt(t: Option<DateTime<Utc>>) -> Value {
    t.map_or(Value::Null, |t| Value::from(iso(t)))
}

/// A `date` column as the Prisma client returns it: midnight UTC.
pub fn midnight(d: NaiveDate) -> DateTime<Utc> {
    d.and_time(NaiveTime::MIN).and_utc()
}

/// Now, with the millisecond precision of a JavaScript Date.
pub fn now() -> DateTime<Utc> {
    DateTime::from_timestamp_millis(Utc::now().timestamp_millis()).unwrap_or_default()
}

/// `date.setMonth(date.getMonth() + n)`: days past the month end overflow into the next month.
pub fn add_months(t: DateTime<Utc>, n: u32) -> Option<DateTime<Utc>> {
    let first = t.date_naive().with_day(1)?.checked_add_months(Months::new(n))?;
    let day = first.checked_add_days(Days::new(u64::from(t.day() - 1)))?;
    Some(day.and_time(t.time()).and_utc())
}

pub fn add_days(t: DateTime<Utc>, n: u64) -> Option<DateTime<Utc>> {
    t.checked_add_days(Days::new(n))
}

/// `new Date(year, month - 1, day)`: month and day may be out of range.
pub fn ymd(year: i32, month: i64, day: i64) -> Option<NaiveDate> {
    let months = i64::from(year) * 12 + month - 1;
    let year = i32::try_from(months.div_euclid(12)).ok()?;
    let month = u32::try_from(months.rem_euclid(12)).ok()? + 1;
    NaiveDate::from_ymd_opt(year, month, 1)?.checked_add_signed(chrono::Duration::try_days(day - 1)?)
}

/// The `Date` constructor maps the years 0 to 99 to 1900 to 1999.
pub fn date_year(year: i64) -> i32 {
    if (0..=99).contains(&year) { 1900 + year as i32 } else { i32::try_from(year).unwrap_or(i32::MAX) }
}

struct Scan<'a>(&'a str);

impl Scan<'_> {
    fn digits(&mut self, min: usize, max: usize) -> Option<u32> {
        let n = self.0.bytes().take(max).take_while(u8::is_ascii_digit).count();
        if n < min {
            return None;
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        head.parse().ok()
    }
    fn eat(&mut self, c: char) -> bool {
        match self.0.strip_prefix(c) {
            Some(rest) => {
                self.0 = rest;
                true
            }
            None => false,
        }
    }
}

fn parse_iso(text: &str) -> Option<DateTime<Utc>> {
    let mut s = Scan(text);
    let year = if s.eat('+') {
        s.digits(6, 6)? as i32
    } else if s.eat('-') {
        -(s.digits(6, 6)? as i32)
    } else {
        s.digits(4, 4)? as i32
    };
    let (mut month, mut day) = (1, 1);
    if s.eat('-') {
        month = s.digits(2, 2)?;
        if s.eat('-') {
            day = s.digits(2, 2)?;
        }
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date = ymd(year, month.into(), day.into())?;
    if s.0.is_empty() {
        return Some(midnight(date));
    }
    if !s.eat('T') && !s.eat('t') {
        return None;
    }
    parse_time(date, s, true)
}

/// `HH:mm[:ss[.sss]][Z|±HH[:]mm]`, optionally with AM/PM for the legacy formats.
fn parse_time(date: NaiveDate, mut s: Scan, strict: bool) -> Option<DateTime<Utc>> {
    let mut hour = s.digits(if strict { 2 } else { 1 }, 2)?;
    if !s.eat(':') {
        return None;
    }
    let minute = s.digits(2, 2)?;
    let (mut second, mut millis) = (0, 0);
    if s.eat(':') {
        second = s.digits(2, 2)?;
        if s.eat('.') {
            let n = s.0.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            millis = format!("{:0<3}", &s.0[..n])[..3].parse().ok()?;
            s.0 = &s.0[n..];
        }
    }
    if !strict {
        let rest = s.0.trim_start();
        let upper = rest.to_ascii_uppercase();
        if upper.starts_with("AM") || upper.starts_with("PM") {
            if !(1..=12).contains(&hour) {
                return None;
            }
            hour = hour % 12 + if upper.starts_with("PM") { 12 } else { 0 };
            s.0 = &rest[2..];
        }
        s.0 = s.0.trim();
    }
    if minute > 59 || second > 59 || hour > 24 || (hour == 24 && (minute, second, millis) != (0, 0, 0)) {
        return None;
    }
    let mut offset_minutes = 0i64;
    let zulu = s.eat('Z') || s.eat('z') || (!strict && (s.0 == "GMT" || s.0 == "UTC"));
    if zulu {
        if !strict {
            s.0 = "";
        }
    } else if let Some(sign) = s.0.chars().next().filter(|c| matches!(c, '+' | '-')) {
        s.eat(sign);
        let h = i64::from(s.digits(2, 2)?);
        s.eat(':');
        let m = i64::from(s.digits(2, 2)?);
        offset_minutes = (h * 60 + m) * if sign == '-' { -1 } else { 1 };
    }
    if !s.0.is_empty() {
        return None;
    }
    let base: NaiveDateTime = date.and_time(NaiveTime::MIN);
    let ms = (i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second)) * 1000 + i64::from(millis);
    base.checked_add_signed(chrono::Duration::milliseconds(ms - offset_minutes * 60_000)).map(|t| t.and_utc())
}

fn month_by_name(word: &str) -> Option<u32> {
    const NAMES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let key = word.get(..3)?.to_ascii_lowercase();
    NAMES.iter().position(|m| *m == key).map(|i| i as u32 + 1)
}

fn full_year(n: u32, digits: usize) -> i32 {
    match (digits, n) {
        (1 | 2, 0..=49) => 2000 + n as i32,
        (1 | 2, 50..=99) => 1900 + n as i32,
        _ => n as i32,
    }
}

/// The non-ISO formats V8 accepts that people actually type: `M/D/YYYY`, `YYYY/M/D`,
/// `Dec 1, 2026`, `1 Dec 2026`, with an optional weekday and time.
fn parse_legacy(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    let split = text.find(':').map(|colon| text[..colon].rfind([' ', 'T']).unwrap_or(0));
    let (date_part, time_part) = match split {
        Some(i) if i > 0 => (&text[..i], Some(&text[i + 1..])),
        Some(_) => return None,
        None => (text, None),
    };
    let mut month_name = None;
    let mut numbers: Vec<(u32, usize)> = Vec::new();
    for word in date_part.split([' ', ',', '/', '-', '.']).filter(|w| !w.is_empty()) {
        if word.bytes().all(|b| b.is_ascii_digit()) {
            numbers.push((word.parse().ok()?, word.len()));
        } else if word.bytes().all(|b| b.is_ascii_alphabetic()) {
            if let Some(m) = month_by_name(word) {
                month_name = Some(m);
            } else if !numbers.is_empty()
                || !["sun", "mon", "tue", "wed", "thu", "fri", "sat"]
                    .contains(&word.get(..3)?.to_ascii_lowercase().as_str())
            {
                return None;
            }
        } else {
            return None;
        }
    }
    let (year, month, day) = match (month_name, numbers.as_slice()) {
        (Some(m), [(d, dl), (y, l)]) if *dl <= 2 => (full_year(*y, *l), m, *d),
        (Some(m), [(y, l)]) if *l == 4 => (*y as i32, m, 1),
        (None, [(y, l), (m, _), (d, _)]) if *l >= 3 => (*y as i32, *m, *d),
        (None, [(m, _), (d, _), (y, l)]) => (full_year(*y, *l), *m, *d),
        (None, [(y, l), (m, _)]) if *l >= 3 => (full_year(*y, *l), *m, 1),
        (None, [(m, _), (d, _)]) => (2001, *m, *d),
        (None, [(0, 1)]) => (2000, 1, 1),
        (None, [(m, _)]) if (1..=12).contains(m) => (2001, *m, 1),
        // V8 reads a larger number as a year. The last JavaScript date is in the year 275760.
        (None, [(y, l)]) if (32..=275_760).contains(y) => (full_year(*y, *l), 1, 1),
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date = ymd(year, month.into(), day.into())?;
    match time_part {
        Some(t) => parse_time(date, Scan(t), false),
        None => Some(midnight(date)),
    }
}

/// `new Date(text)`; `None` is an Invalid Date.
pub fn parse_date(text: &str) -> Option<DateTime<Utc>> {
    parse_iso(text).or_else(|| {
        // An ISO-looking date followed by "T" must be valid ISO; V8 does not retry it.
        let bytes = text.as_bytes();
        if bytes.get(10) == Some(&b'T') && bytes.get(4) == Some(&b'-') {
            return None;
        }
        parse_legacy(text)
    })
}

/// `parseInt(text, 10)`.
pub fn parse_int(text: &str) -> Option<i64> {
    let t = text.trim_start();
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    let value: i64 = t[..n].parse().ok()?;
    Some(if negative { -value } else { value })
}

/// `parseFloat(text)`; NaN when no number can be read.
pub fn parse_float(text: &str) -> f64 {
    let t = text.trim_start();
    let b = t.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    if t[i..].starts_with("Infinity") {
        return if b[0] == b'-' { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let digits = |from: usize| b[from.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let whole = digits(i);
    i += whole;
    let mut fraction = 0;
    if b.get(i) == Some(&b'.') {
        fraction = digits(i + 1);
        if whole + fraction > 0 {
            i += 1 + fraction;
        }
    }
    if whole + fraction == 0 {
        return f64::NAN;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        let exponent = digits(i + 1 + sign);
        if exponent > 0 {
            i += 1 + sign + exponent;
        }
    }
    t[..i].parse().unwrap_or(f64::NAN)
}

/// `Number(value)`; NaN when it is not a number.
pub fn to_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return 0.0;
            }
            let radix = |p: &str, r| t.strip_prefix(p).map(|h| u64::from_str_radix(h, r));
            for (prefix, base) in [("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2), ("0o", 8), ("0O", 8)] {
                if let Some(parsed) = radix(prefix, base) {
                    return parsed.map_or(f64::NAN, |n| n as f64);
                }
            }
            if t.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) {
                t.parse().unwrap_or(f64::NAN)
            } else {
                match t {
                    "Infinity" | "+Infinity" => f64::INFINITY,
                    "-Infinity" => f64::NEG_INFINITY,
                    _ => f64::NAN,
                }
            }
        }
        Value::Array(a) => match a.as_slice() {
            [] => 0.0,
            [one @ (Value::String(_) | Value::Number(_) | Value::Null)] => to_number(one),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

/// Boolean conversion of a JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String.prototype.trim`: also removes the byte order mark.
pub fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// `String.prototype.length`.
pub fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Rounds like `Decimal.toDecimalPlaces(2)` (half up, away from zero).
pub fn round2(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
}

/// `Decimal.prototype.toFixed(2)`.
pub fn to_fixed2(d: Decimal) -> String {
    format!("{:.2}", round2(d))
}

/// `Number.prototype.toFixed(2)`: amounts have two decimals, so there are no ties to break.
pub fn num_to_fixed2(n: f64) -> String {
    format!("{n:.2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values were printed by Node 24 with TZ=UTC.
    #[test]
    fn parses_dates_like_v8() {
        let cases = [
            ("2026-02-30", "2026-03-02T00:00:00.000Z"),
            ("2026-02-32", "invalid"),
            ("2026-13-01", "invalid"),
            ("2026-2-3", "2026-02-03T00:00:00.000Z"),
            ("2026", "2026-01-01T00:00:00.000Z"),
            ("2026-05", "2026-05-01T00:00:00.000Z"),
            ("2026-01-01T10:00", "2026-01-01T10:00:00.000Z"),
            ("2026-01-01T10:00:00.123456Z", "2026-01-01T10:00:00.123Z"),
            ("2026-01-01 10:00:00", "2026-01-01T10:00:00.000Z"),
            ("2026-01-01T10", "invalid"),
            ("2026-01-01T24:00", "2026-01-02T00:00:00.000Z"),
            ("2026-01-01T10:00+02:00", "2026-01-01T08:00:00.000Z"),
            ("2026-01-01T10:00+0200", "2026-01-01T08:00:00.000Z"),
            ("12/31/2026", "2026-12-31T00:00:00.000Z"),
            ("1/2/26", "2026-01-02T00:00:00.000Z"),
            ("31/12/2026", "invalid"),
            ("Dec 1, 2026", "2026-12-01T00:00:00.000Z"),
            ("1 Dec 2026", "2026-12-01T00:00:00.000Z"),
            ("2026/01/05", "2026-01-05T00:00:00.000Z"),
            ("20260101", "invalid"),
            ("2026-W05", "invalid"),
            ("2026-001", "2026-01-01T00:00:00.000Z"),
            ("abc", "invalid"),
            ("5", "2001-05-01T00:00:00.000Z"),
            ("2026-01-01T10:00:00Z ", "invalid"),
            (" 2026-01-01", "2026-01-01T00:00:00.000Z"),
            ("2026-01-01x", "invalid"),
            ("Thu, 01 Jan 2026 10:00:00 GMT", "2026-01-01T10:00:00.000Z"),
            ("1/2/2026 3:04 PM", "2026-01-02T15:04:00.000Z"),
            ("", "invalid"),
            ("0", "2000-01-01T00:00:00.000Z"),
            ("01-02-2026", "2026-01-02T00:00:00.000Z"),
            ("Jan 2026", "2026-01-01T00:00:00.000Z"),
            ("2026-01-01T25:00", "invalid"),
            ("+002026-01-01", "2026-01-01T00:00:00.000Z"),
            ("2026-06-31", "2026-07-01T00:00:00.000Z"),
            ("2026.01.05", "2026-01-05T00:00:00.000Z"),
            ("1/2", "2001-01-02T00:00:00.000Z"),
            ("13/1/2026", "invalid"),
            ("2026-01-01T1000", "invalid"),
        ];
        for (text, expected) in cases {
            let got = parse_date(text).map_or("invalid".into(), iso);
            assert_eq!(got, expected, "new Date({text:?})");
        }
    }

    #[test]
    fn prints_numbers_like_javascript() {
        assert_eq!(num(10.0).to_string(), "10");
        assert_eq!(num(0.1 + 0.2).to_string(), "0.30000000000000004");
        assert_eq!(dec_num("12.50".parse().unwrap()).to_string(), "12.5");
        assert_eq!(dec_str("12.50".parse().unwrap()), "12.5");
        assert_eq!(dec_str("100.00".parse().unwrap()), "100");
        assert_eq!(parse_float("12.5abc"), 12.5);
        assert_eq!(parse_float(".5"), 0.5);
        assert!(parse_float("abc").is_nan());
        assert_eq!(parse_int("12px"), Some(12));
        assert_eq!(parse_int("x"), None);
    }

    #[test]
    fn month_overflow_rolls_into_the_next_month() {
        let jan31 = parse_date("2026-01-31").unwrap();
        assert_eq!(iso(add_months(jan31, 1).unwrap()), "2026-03-03T00:00:00.000Z");
        assert_eq!(iso(add_months(jan31, 2).unwrap()), "2026-03-31T00:00:00.000Z");
    }
}
