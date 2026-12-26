//! JavaScript semantics that show in tool results: how `JSON.stringify` and
//! `String()` print numbers, `toFixed(2)`, and the text of `JSON.parse` errors.

use std::io;

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{CompactFormatter, Formatter, PrettyFormatter, Serializer};

const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

/// Whole numbers become integers, and integers that a double cannot hold are rounded.
fn normalise(value: &mut Value) {
    match value {
        Value::Number(n) => {
            let n = n.as_f64().unwrap_or(f64::NAN);
            *value = if n.fract() == 0.0 && n.abs() <= MAX_SAFE { Value::from(n as i64) } else { Value::from(n) };
        }
        Value::Array(items) => items.iter_mut().for_each(normalise),
        Value::Object(map) => map.values_mut().for_each(normalise),
        _ => {}
    }
}

/// `JSON.parse(text)`; the error is the message that V8 gives.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut value: Value = serde_json::from_str(text).map_err(|e| parse_error(text, &e))?;
    normalise(&mut value);
    Ok(value)
}

fn parse_error(text: &str, error: &serde_json::Error) -> String {
    if error.is_eof() {
        return "Unexpected end of JSON input".into();
    }
    let line_start: usize = text.split_inclusive('\n').take(error.line().saturating_sub(1)).map(str::len).sum();
    let mut at = (line_start + error.column().saturating_sub(1)).min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let position = text[..at].encode_utf16().count();
    if error.to_string().starts_with("trailing characters") {
        let (line, column) = (error.line(), error.column());
        return format!(
            "Unexpected non-whitespace character after JSON at position {position} (line {line} column {column})"
        );
    }
    let Some(token) = text[at..].chars().next() else { return "Unexpected end of JSON input".into() };
    let units: Vec<u16> = text.encode_utf16().collect();
    let (from, to) = if units.len() <= 20 {
        (0, units.len())
    } else {
        (position.saturating_sub(10), (position + 10).min(units.len()))
    };
    let before = if from > 0 { "..." } else { "" };
    let after = if to < units.len() { "..." } else { "" };
    let context = String::from_utf16_lossy(&units[from..to]);
    format!("Unexpected token '{token}', {before}\"{context}\"{after} is not valid JSON")
}

/// `String(number)`.
pub fn number(n: f64) -> String {
    let size = n.abs();
    if n == 0.0 {
        "0".into()
    } else if (1e-6..1e21).contains(&size) {
        n.to_string()
    } else {
        let text = format!("{n:e}");
        if size >= 1e21 { text.replace('e', "e+") } else { text }
    }
}

/// `String(value)`.
pub fn string(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let parts: Vec<String> =
                items.iter().map(|v| if v.is_null() { String::new() } else { string(v) }).collect();
            parts.join(",")
        }
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `String(object[key])`.
pub fn field(object: &Value, key: &str) -> String {
    object.get(key).map_or_else(|| "undefined".into(), string)
}

/// `number.toFixed(2)`: an exact tie goes away from zero.
pub fn to_fixed2(n: f64) -> String {
    if n == 0.0 {
        return "0.00".into();
    }
    if n.abs() >= 1e21 {
        return number(n);
    }
    let eighths = n * 8.0;
    let tie = eighths.fract() == 0.0 && eighths % 2.0 != 0.0;
    format!(
        "{:.2}",
        if !tie {
            n
        } else if n > 0.0 {
            n.next_up()
        } else {
            n.next_down()
        }
    )
}

/// Prints doubles as JavaScript does and leaves the layout to the inner formatter.
struct JsFormatter<F>(F);

macro_rules! delegate {
    ($($name:ident($($arg:ident: $ty:ty),*)),* $(,)?) => {
        $(fn $name<W: ?Sized + io::Write>(&mut self, writer: &mut W, $($arg: $ty),*) -> io::Result<()> {
            self.0.$name(writer, $($arg),*)
        })*
    };
}

impl<F: Formatter> Formatter for JsFormatter<F> {
    fn write_f64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        writer.write_all(number(value).as_bytes())
    }
    delegate! {
        begin_array(), end_array(), begin_array_value(first: bool), end_array_value(),
        begin_object(), end_object(), begin_object_key(first: bool), end_object_key(),
        begin_object_value(), end_object_value(),
    }
}

fn write(value: &Value, formatter: impl Formatter) -> String {
    let mut out = Vec::new();
    let mut serializer = Serializer::with_formatter(&mut out, JsFormatter(formatter));
    value.serialize(&mut serializer).expect("a JSON value always serializes");
    String::from_utf8(out).expect("JSON is UTF-8")
}

/// `JSON.stringify(value)`.
pub fn stringify(value: &Value) -> String {
    write(value, CompactFormatter)
}

/// `JSON.stringify(value, null, 2)`.
pub fn stringify_pretty(value: &Value) -> String {
    write(value, PrettyFormatter::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_numbers_like_javascript() {
        for (n, text) in [
            (0.1, "0.1"),
            (-0.0, "0"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (1e-7, "1e-7"),
            (0.000001, "0.000001"),
            (1.5e-9, "1.5e-9"),
            (-12.5, "-12.5"),
        ] {
            assert_eq!(number(n), text);
        }
        assert_eq!(
            stringify(&parse("[1.0, 1e21, 1e16, 9007199254740993, -0.0]").unwrap()),
            "[1,1e+21,10000000000000000,9007199254740992,0]"
        );
    }

    #[test]
    fn rounds_ties_away_from_zero() {
        for (n, text) in [
            (0.125, "0.13"),
            (-0.125, "-0.13"),
            (1.625, "1.63"),
            (1.005, "1.00"),
            (12.345, "12.35"),
            (0.5, "0.50"),
            (2.25, "2.25"),
            (-0.0, "0.00"),
            (13.47, "13.47"),
        ] {
            assert_eq!(to_fixed2(n), text, "{n}");
        }
    }

    #[test]
    fn explains_bad_json_like_v8() {
        assert_eq!(parse("").unwrap_err(), "Unexpected end of JSON input");
        assert_eq!(parse("<html>").unwrap_err(), "Unexpected token '<', \"<html>\" is not valid JSON");
        assert_eq!(
            parse("<!DOCTYPE html><html></html>").unwrap_err(),
            "Unexpected token '<', \"<!DOCTYPE \"... is not valid JSON"
        );
        assert_eq!(
            parse("{\"a\":1} x").unwrap_err(),
            "Unexpected non-whitespace character after JSON at position 8 (line 1 column 9)"
        );
    }
}
