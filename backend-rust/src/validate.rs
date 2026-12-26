//! The part of class-validator and class-transformer that the DTOs use.
//!
//! Rules are listed in the order of the decorators in the TypeScript DTO.
//! class-validator reports them from the bottom decorator up, so messages are
//! emitted in reverse.

use std::sync::LazyLock;

use fancy_regex::Regex;
use serde_json::{Map, Value};

use crate::{error::ApiError, js};

/// Stands for NaN, which JSON cannot hold. `IsNumber` rejects it like any string.
const NAN: &str = "\u{0}NaN";

type Check = Box<dyn Fn(Option<&Value>) -> bool + Send + Sync>;

struct Rule {
    check: Check,
    message: String,
}

#[derive(Clone, Copy)]
enum When {
    /// `@IsOptional()`: skipped for null and undefined.
    Optional,
    /// `@ValidateIf(value !== undefined)`.
    Sent,
    /// `@ValidateIf(o => o.recurring === true)`.
    Recurring,
}

pub struct Field {
    name: &'static str,
    when: Vec<When>,
    transform: Option<fn(Value) -> Value>,
    rules: Vec<Rule>,
    nested: Option<fn() -> Vec<Field>>,
}

pub fn field(name: &'static str) -> Field {
    Field { name, when: Vec::new(), transform: None, rules: Vec::new(), nested: None }
}

static UUID4: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$").unwrap());
static UUID_ANY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}|00000000-0000-0000-0000-000000000000|ffffffff-ffff-ffff-ffff-ffffffffffff)$").unwrap()
});
// validator.js isISO8601.
static ISO8601: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([\+-]?\d{4}(?!\d{2}\b))((-?)((0[1-9]|1[0-2])(\3([12]\d|0[1-9]|3[01]))?|W([0-4]\d|5[0-3])(-?[1-7])?|(00[1-9]|0[1-9]\d|[12]\d{2}|3([0-5]\d|6[1-6])))([T\s]((([01]\d|2[0-3])((:?)[0-5]\d)?|24:?00)([\.,]\d+(?!:))?)?(\17[0-5]\d([\.,]\d+)?)?([zZ]|([\+-])([01]\d|2[0-3]):?([0-5]\d)?)?)?)?$").unwrap()
});
static HEX_COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new("^#[0-9A-Fa-f]{6}$").unwrap());
static SHA256: LazyLock<Regex> = LazyLock::new(|| Regex::new("(?i)^[a-f0-9]{64}$").unwrap());

fn text(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

fn number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    }
}

fn each(v: Option<&Value>, f: impl Fn(&Value) -> bool) -> bool {
    match v {
        Some(Value::Array(items)) => items.iter().all(f),
        // class-validator checks a value that is not a list as if it were the only item.
        Some(v) => f(v),
        None => false,
    }
}

impl Field {
    fn rule(
        mut self,
        message: &str,
        default: String,
        check: impl Fn(Option<&Value>) -> bool + Send + Sync + 'static,
    ) -> Self {
        let message = if message.is_empty() { format!("{} {default}", self.name) } else { message.into() };
        self.rules.push(Rule { check: Box::new(check), message });
        self
    }
    fn each_rule(
        mut self,
        message: &str,
        default: String,
        check: impl Fn(Option<&Value>) -> bool + Send + Sync + 'static,
    ) -> Self {
        let message =
            if message.is_empty() { format!("each value in {} {default}", self.name) } else { message.into() };
        self.rules.push(Rule { check: Box::new(check), message });
        self
    }
    pub fn optional(mut self) -> Self {
        self.when.push(When::Optional);
        self
    }
    pub fn when_sent(mut self) -> Self {
        self.when.push(When::Sent);
        self
    }
    pub fn when_recurring(mut self) -> Self {
        self.when.push(When::Recurring);
        self
    }
    /// `@Type(() => Number)`
    pub fn as_number(mut self) -> Self {
        self.transform = Some(|v| {
            if v.is_null() {
                return v;
            }
            let n = js::to_number(&v);
            if n.is_finite() { js::num(n) } else { Value::from(NAN) }
        });
        self
    }
    /// `@Type(() => Boolean)`
    pub fn as_boolean(mut self) -> Self {
        self.transform = Some(|v| if v.is_null() { v } else { Value::Bool(js::truthy(&v)) });
        self
    }
    /// `@Transform` that turns a comma-separated string into a list.
    pub fn split(mut self, f: fn(Value) -> Value) -> Self {
        self.transform = Some(f);
        self
    }
    /// `@ValidateNested({ each: true })` with `@Type(() => Dto)`.
    pub fn nested(mut self, dto: fn() -> Vec<Field>) -> Self {
        self.nested = Some(dto);
        self
    }
    pub fn string(self, m: &str) -> Self {
        self.rule(m, "must be a string".into(), |v| text(v).is_some_and(|s| s != NAN))
    }
    pub fn not_empty(self, m: &str) -> Self {
        self.rule(m, "should not be empty".into(), |v| !matches!(v, None | Some(Value::Null)) && text(v) != Some(""))
    }
    pub fn max_length(self, max: usize, m: &str) -> Self {
        self.rule(m, format!("must be shorter than or equal to {max} characters"), move |v| {
            text(v).is_some_and(|s| js::len16(s) <= max)
        })
    }
    pub fn length(mut self, min: usize, max: usize) -> Self {
        // @Length reports a different message for each way it can fail.
        let name = self.name;
        let fits = move |v: Option<&Value>| text(v).map(js::len16);
        self.rules.push(Rule {
            check: Box::new(move |v| fits(v).is_none_or(|n| n <= max)),
            message: format!("{name} must be shorter than or equal to {max} characters"),
        });
        self.rules.push(Rule {
            check: Box::new(
                move |v| if v.is_none_or(Value::is_null) { min == 0 } else { fits(v).is_none_or(|n| n >= min) },
            ),
            message: format!("{name} must be longer than or equal to {min} characters"),
        });
        self.rules.push(Rule {
            check: Box::new(move |v| v.is_none_or(Value::is_null) || fits(v).is_some()),
            message: format!(
                "{name} must be longer than or equal to {min} and shorter than or equal to {max} characters"
            ),
        });
        self
    }
    pub fn number(self, m: &str) -> Self {
        self.rule(m, "must be a number conforming to the specified constraints".into(), |v| number(v).is_some())
    }
    pub fn int(self, m: &str) -> Self {
        self.rule(m, "must be an integer number".into(), |v| number(v).is_some_and(|n| n.fract() == 0.0))
    }
    pub fn positive(self, m: &str) -> Self {
        self.rule(m, "must be a positive number".into(), |v| number(v).is_some_and(|n| n > 0.0))
    }
    pub fn min(self, min: f64, m: &str) -> Self {
        self.rule(m, format!("must not be less than {min}"), move |v| number(v).is_some_and(|n| n >= min))
    }
    pub fn max(self, max: f64, m: &str) -> Self {
        self.rule(m, format!("must not be greater than {max}"), move |v| number(v).is_some_and(|n| n <= max))
    }
    pub fn boolean(self, m: &str) -> Self {
        self.rule(m, "must be a boolean value".into(), |v| matches!(v, Some(Value::Bool(_))))
    }
    pub fn uuid4(self, m: &str) -> Self {
        self.rule(m, "must be a UUID".into(), |v| text(v).is_some_and(|s| UUID4.is_match(s).unwrap_or(false)))
    }
    /// `@IsUUID()` without a version.
    pub fn uuid(self) -> Self {
        self.rule("", "must be a UUID".into(), |v| text(v).is_some_and(|s| UUID_ANY.is_match(s).unwrap_or(false)))
    }
    pub fn each_uuid4(self, m: &str) -> Self {
        self.each_rule(m, "must be a UUID".into(), |v| {
            each(v, |i| i.as_str().is_some_and(|s| UUID4.is_match(s).unwrap_or(false)))
        })
    }
    pub fn each_string(self, m: &str) -> Self {
        self.each_rule(m, "must be a string".into(), |v| each(v, Value::is_string))
    }
    pub fn date_string(self, m: &str) -> Self {
        self.rule(m, "must be a valid ISO 8601 date string".into(), |v| {
            text(v).is_some_and(|s| ISO8601.is_match(s).unwrap_or(false))
        })
    }
    pub fn one_of(self, allowed: &'static [&'static str], m: &str) -> Self {
        self.rule(m, format!("must be one of the following values: {}", allowed.join(", ")), move |v| {
            text(v).is_some_and(|s| allowed.contains(&s))
        })
    }
    pub fn each_one_of(self, allowed: &'static [&'static str], m: &str) -> Self {
        self.each_rule(m, format!("must be one of the following values: {}", allowed.join(", ")), move |v| {
            each(v, |i| i.as_str().is_some_and(|s| allowed.contains(&s)))
        })
    }
    /// `@IsEnum(['monthly', 'annual'] as any)`: an array has no named keys, so the
    /// message lists no values.
    pub fn budget_period(self) -> Self {
        self.rule("", "must be one of the following values: ".into(), |v| matches!(text(v), Some("monthly" | "annual")))
    }
    pub fn array(self, m: &str) -> Self {
        self.rule(m, "must be an array".into(), |v| matches!(v, Some(Value::Array(_))))
    }
    pub fn array_not_empty(self, m: &str) -> Self {
        self.rule(m, "should not be empty".into(), |v| matches!(v, Some(Value::Array(a)) if !a.is_empty()))
    }
    pub fn array_max(self, max: usize, m: &str) -> Self {
        self.rule(
            m,
            format!("must contain no more than {max} elements"),
            move |v| matches!(v, Some(Value::Array(a)) if a.len() <= max),
        )
    }
    pub fn not_blank(self, m: &str) -> Self {
        self.rule(m, r"must match /\S/ regular expression".into(), |v| {
            text(v).is_some_and(|s| s.chars().any(|c| !c.is_whitespace() && c != '\u{feff}'))
        })
    }
    pub fn hex_color(self) -> Self {
        self.rule("colorCode must be a valid hex color (e.g., #FF5733)", String::new(), |v| {
            text(v).is_some_and(|s| HEX_COLOR.is_match(s).unwrap_or(false))
        })
    }
    pub fn sha256(self) -> Self {
        self.rule("checksum must be 64 hex chars (sha256)", String::new(), |v| {
            text(v).is_some_and(|s| SHA256.is_match(s).unwrap_or(false))
        })
    }

    fn applies(&self, value: Option<&Value>, all: &Map<String, Value>) -> bool {
        // Several conditions on one property combine with AND.
        self.when.iter().all(|w| match w {
            When::Optional => !matches!(value, None | Some(Value::Null)),
            When::Sent => value.is_some(),
            When::Recurring => all.get("recurring") == Some(&Value::Bool(true)),
        })
    }
}

fn collect(input: &mut Map<String, Value>, fields: &[Field], path: &str, out: &mut Vec<String>) {
    for f in fields {
        if let Some(t) = f.transform
            && let Some(v) = input.remove(f.name)
        {
            let v = t(v);
            input.insert(f.name.into(), v);
        }
    }
    for key in input.keys() {
        if !fields.iter().any(|f| f.name == key) {
            out.push(format!("{path}property {key} should not exist"));
        }
    }
    let snapshot = input.clone();
    for f in fields {
        let value = snapshot.get(f.name);
        if !f.applies(value, &snapshot) {
            continue;
        }
        let mut own = Vec::new();
        for r in f.rules.iter().rev() {
            if !(r.check)(value) {
                own.push(format!("{path}{}", r.message));
            }
        }
        if let Some(dto) = f.nested {
            let base = format!("{path}{}.", f.name);
            match input.get_mut(f.name) {
                Some(Value::Array(items)) => {
                    let fields = dto();
                    for (i, item) in items.iter_mut().enumerate() {
                        match item {
                            Value::Object(o) => collect(o, &fields, &format!("{base}{i}."), &mut own),
                            _ => own.push(format!(
                                "{path}{0}.each value in nested property {0} must be either object or array",
                                f.name
                            )),
                        }
                    }
                }
                Some(Value::Object(o)) => collect(o, &dto(), &base, &mut own),
                Some(Value::Null) | None => {}
                Some(_) => {
                    own.push(format!("{path}each value in nested property {} must be either object or array", f.name))
                }
            }
        }
        out.extend(own);
    }
}

/// Validates a body or query in place, applying the transforms.
pub fn validate(input: &mut Map<String, Value>, fields: &[Field]) -> Result<(), ApiError> {
    let mut errors = Vec::new();
    collect(input, fields, "", &mut errors);
    if errors.is_empty() { Ok(()) } else { Err(ApiError::bad_request(errors)) }
}
