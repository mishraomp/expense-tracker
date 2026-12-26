//! A small subset of zod: it checks tool arguments, words the errors the same
//! way, and prints the same JSON Schema (key order included).

use serde_json::{Map, Value, json};

const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

/// A pattern that a string must match. `source` is the JavaScript source text.
#[derive(Clone, Copy)]
pub struct Pattern {
    pub source: &'static str,
    pub matches: fn(&str) -> bool,
}

pub const DATE: Pattern = Pattern { source: r"^\d{4}-\d{2}-\d{2}$", matches: |s| shaped(s, "dddd-dd-dd") };
pub const NOT_BLANK: Pattern = Pattern { source: r"\S", matches: |s| s.chars().any(|c| !js_space(c)) };
const UUID_SOURCE: &str = "^([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-8][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}|00000000-0000-0000-0000-000000000000|ffffffff-ffff-ffff-ffff-ffffffffffff)$";

fn js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// `d` is a decimal digit, `x` a hexadecimal digit; anything else is literal.
fn shaped(text: &str, shape: &str) -> bool {
    text.len() == shape.len()
        && text.bytes().zip(shape.bytes()).all(|(c, s)| match s {
            b'd' => c.is_ascii_digit(),
            b'x' => c.is_ascii_hexdigit(),
            _ => c == s,
        })
}

fn is_uuid(s: &str) -> bool {
    s == "00000000-0000-0000-0000-000000000000"
        || s == "ffffffff-ffff-ffff-ffff-ffffffffffff"
        || (shaped(s, "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx")
            && matches!(s.as_bytes()[14], b'1'..=b'8')
            && matches!(s.as_bytes()[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B'))
}

#[derive(Clone, Default)]
pub struct Text {
    pub min: Option<usize>,
    pub max: Option<usize>,
    /// A pattern and, if it is not zod's own, the error message.
    pub pattern: Option<(Pattern, Option<&'static str>)>,
    pub uuid: bool,
}

#[derive(Clone, Default)]
pub struct Num {
    pub int: bool,
    pub positive: bool,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

#[derive(Clone)]
pub enum Kind {
    String(Text),
    Number(Num),
    Boolean,
    Enum(Vec<String>),
    Literal(Value),
    Unknown,
    Array {
        items: Box<Schema>,
        min: Option<usize>,
        max: Option<usize>,
    },
    /// `loose` keeps keys that the shape does not name; otherwise they are dropped.
    Object {
        fields: Vec<(String, Schema)>,
        loose: bool,
    },
    Record(Box<Schema>),
    Union(Vec<Schema>),
    Intersection(Box<Schema>, Box<Schema>),
    Nullable(Box<Schema>),
}

#[derive(Clone)]
pub struct Schema {
    pub kind: Kind,
    description: Option<String>,
    pub optional: bool,
    /// A description set after `.optional()`: zod prints it before the type.
    outer_description: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Issue {
    pub path: Vec<String>,
    pub message: String,
    /// Set for a wrong type only.
    pub expected: Option<&'static str>,
}

impl Issue {
    /// The issue as zod puts it in the message of a `ZodError`.
    fn to_json(&self) -> Value {
        match self.expected {
            Some(expected) => {
                json!({"expected": expected, "code": "invalid_type", "path": self.path, "message": self.message})
            }
            None => json!({"code": "custom", "path": self.path, "message": self.message}),
        }
    }
}

/// `ZodError.message`.
pub fn zod_message(issues: &[Issue]) -> String {
    crate::js::stringify_pretty(&issues.iter().map(Issue::to_json).collect())
}

/// `path: message` for each issue, as the MCP SDK reports bad arguments.
pub fn issue_text(issues: &[Issue]) -> String {
    let parts: Vec<String> = issues
        .iter()
        .map(|i| if i.path.is_empty() { i.message.clone() } else { format!("{}: {}", i.path.join("."), i.message) })
        .collect();
    parts.join(", ")
}

fn type_name(value: Option<&Value>) -> &'static str {
    match value {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

struct Check<'a> {
    path: &'a mut Vec<String>,
    issues: &'a mut Vec<Issue>,
}

impl Check<'_> {
    fn fail(&mut self, message: impl Into<String>) {
        self.issues.push(Issue { path: self.path.clone(), message: message.into(), expected: None });
    }

    fn wrong_type(&mut self, expected: &'static str, value: Option<&Value>) {
        let message = format!("Invalid input: expected {expected}, received {}", type_name(value));
        self.issues.push(Issue { path: self.path.clone(), message, expected: Some(expected) });
    }

    fn child(&mut self, key: String, schema: &Schema, value: Option<&Value>) -> Option<Value> {
        self.path.push(key);
        let out = schema.check(value, self);
        self.path.pop();
        out
    }
}

pub fn string() -> Schema {
    Schema::new(Kind::String(Text::default()))
}

pub fn text(rules: Text) -> Schema {
    Schema::new(Kind::String(rules))
}

pub fn uuid() -> Schema {
    text(Text { uuid: true, ..Text::default() })
}

pub fn number(rules: Num) -> Schema {
    Schema::new(Kind::Number(rules))
}

pub fn array(items: Schema, min: Option<usize>, max: Option<usize>) -> Schema {
    Schema::new(Kind::Array { items: Box::new(items), min, max })
}

pub fn object(fields: Vec<(&str, Schema)>) -> Schema {
    let fields = fields.into_iter().map(|(name, schema)| (name.to_string(), schema)).collect();
    Schema::new(Kind::Object { fields, loose: false })
}

pub fn loose_object(fields: Vec<(&str, Schema)>) -> Schema {
    let mut schema = object(fields);
    if let Kind::Object { loose, .. } = &mut schema.kind {
        *loose = true;
    }
    schema
}

impl Schema {
    pub fn new(kind: Kind) -> Self {
        Schema { kind, description: None, optional: false, outer_description: None }
    }

    pub fn describe(mut self, text: impl Into<String>) -> Self {
        let slot = if self.optional { &mut self.outer_description } else { &mut self.description };
        *slot = Some(text.into());
        self
    }

    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// Checks `value` and returns the cleaned copy that the tool receives.
    pub fn parse(&self, value: Option<&Value>) -> Result<Value, Vec<Issue>> {
        let (mut path, mut issues) = (Vec::new(), Vec::new());
        let out = self.check(value, &mut Check { path: &mut path, issues: &mut issues });
        if issues.is_empty() { Ok(out.unwrap_or(Value::Null)) } else { Err(issues) }
    }

    fn check(&self, value: Option<&Value>, at: &mut Check) -> Option<Value> {
        if value.is_none() && self.optional {
            return None;
        }
        match &self.kind {
            Kind::Unknown => {}
            Kind::String(rules) => match value {
                Some(Value::String(s)) => check_text(s, rules, at),
                _ => at.wrong_type("string", value),
            },
            Kind::Number(rules) => match value {
                Some(Value::Number(n)) => check_number(n.as_f64().unwrap_or(f64::NAN), rules, at),
                _ => at.wrong_type("number", value),
            },
            Kind::Boolean => {
                if !matches!(value, Some(Value::Bool(_))) {
                    at.wrong_type("boolean", value);
                }
            }
            Kind::Enum(options) => {
                if !value.and_then(Value::as_str).is_some_and(|s| options.iter().any(|o| o == s)) {
                    let quoted: Vec<String> = options.iter().map(|o| format!("\"{o}\"")).collect();
                    at.fail(match quoted.as_slice() {
                        [one] => format!("Invalid input: expected {one}"),
                        many => format!("Invalid option: expected one of {}", many.join("|")),
                    });
                }
            }
            Kind::Literal(expected) => {
                if value != Some(expected) {
                    at.fail(format!("Invalid input: expected {expected}"));
                }
            }
            Kind::Array { items, min, max } => {
                let Some(Value::Array(list)) = value else {
                    at.wrong_type("array", value);
                    return None;
                };
                let out =
                    list.iter().enumerate().filter_map(|(i, v)| at.child(i.to_string(), items, Some(v))).collect();
                if min.is_some_and(|min| list.len() < min) {
                    at.fail(format!("Too small: expected array to have >={} items", min.unwrap_or_default()));
                }
                if max.is_some_and(|max| list.len() > max) {
                    at.fail(format!("Too big: expected array to have <={} items", max.unwrap_or_default()));
                }
                return Some(Value::Array(out));
            }
            Kind::Object { fields, loose } => {
                let Some(Value::Object(map)) = value else {
                    at.wrong_type("object", value);
                    return None;
                };
                let mut out = Map::new();
                for (name, field) in fields {
                    if let Some(v) = at.child(name.clone(), field, map.get(name)) {
                        out.insert(name.clone(), v);
                    }
                }
                if *loose {
                    for (key, v) in map.iter().filter(|(key, _)| !fields.iter().any(|(name, _)| name == *key)) {
                        out.insert(key.clone(), v.clone());
                    }
                }
                return Some(Value::Object(out));
            }
            Kind::Record(values) => {
                let Some(Value::Object(map)) = value else {
                    at.wrong_type("record", value);
                    return None;
                };
                let entries = map.iter().filter_map(|(k, v)| Some((k.clone(), at.child(k.clone(), values, Some(v))?)));
                return Some(Value::Object(entries.collect()));
            }
            Kind::Union(options) => {
                let found = options.iter().find_map(|option| {
                    let mut issues = Vec::new();
                    let out = option.check(value, &mut Check { path: at.path, issues: &mut issues });
                    issues.is_empty().then_some(out)
                });
                match found {
                    Some(out) => return out,
                    None => at.fail("Invalid input"),
                }
            }
            Kind::Intersection(left, right) => {
                return match (left.check(value, at), right.check(value, at)) {
                    (Some(Value::Object(mut a)), Some(Value::Object(b))) => {
                        a.extend(b);
                        Some(Value::Object(a))
                    }
                    (a, b) => a.or(b),
                };
            }
            Kind::Nullable(inner) => {
                if value != Some(&Value::Null) {
                    return inner.check(value, at);
                }
            }
        }
        value.cloned()
    }

    /// The JSON Schema of a tool's arguments, as `tools/list` shows it.
    pub fn input_schema(&self) -> Value {
        let mut out = Map::new();
        out.insert("type".into(), json!("object"));
        out.insert("$schema".into(), json!("https://json-schema.org/draft/2020-12/schema"));
        out.extend(self.to_json());
        Value::Object(out)
    }

    fn to_json(&self) -> Map<String, Value> {
        let mut out = Map::new();
        if let Some(text) = &self.outer_description {
            out.insert("description".into(), json!(text));
        }
        for (key, value) in self.kind.to_json() {
            out.insert(key, value);
        }
        if let (Some(text), None) = (&self.description, &self.outer_description) {
            out.insert("description".into(), json!(text));
        }
        compact_type_union(&mut out);
        out
    }
}

/// `anyOf: [{type: a}, {type: b}]` becomes `type: [a, b]`.
fn compact_type_union(schema: &mut Map<String, Value>) {
    let Some(Value::Array(options)) = schema.get("anyOf") else { return };
    let mut types: Vec<Value> = Vec::new();
    for option in options {
        let only_type = option.as_object().filter(|o| o.len() == 1).and_then(|o| o.get("type"));
        let Some(found) = only_type else { return };
        for one in found.as_array().map_or(std::slice::from_ref(found), Vec::as_slice) {
            if !types.contains(one) {
                types.push(one.clone());
            }
        }
    }
    schema.shift_remove("anyOf");
    let types = if types.len() == 1 { types.remove(0) } else { Value::Array(types) };
    schema.insert("type".into(), types);
}

impl Kind {
    fn to_json(&self) -> Map<String, Value> {
        let any_of = |options: Vec<Value>| json!({ "anyOf": options });
        let value = match self {
            Kind::Unknown => json!({}),
            Kind::Boolean => json!({"type": "boolean"}),
            Kind::Enum(options) => json!({"type": "string", "enum": options}),
            Kind::Literal(value) => json!({"type": type_name(Some(value)), "const": value}),
            Kind::String(rules) => {
                let mut out = json!({"type": "string"});
                if let Some(min) = rules.min {
                    out["minLength"] = json!(min);
                }
                if let Some(max) = rules.max {
                    out["maxLength"] = json!(max);
                }
                if rules.uuid {
                    out["format"] = json!("uuid");
                    out["pattern"] = json!(UUID_SOURCE);
                }
                if let Some((pattern, _)) = rules.pattern {
                    out["pattern"] = json!(pattern.source);
                }
                out
            }
            Kind::Number(rules) => {
                let mut out = json!({"type": if rules.int { "integer" } else { "number" }});
                if rules.positive {
                    out["exclusiveMinimum"] = json!(0);
                }
                if let Some(min) = rules.min.or(rules.int.then_some(-(MAX_SAFE as i64))) {
                    out["minimum"] = json!(min);
                }
                if let Some(max) = rules.max.or(rules.int.then_some(MAX_SAFE as i64)) {
                    out["maximum"] = json!(max);
                }
                out
            }
            Kind::Array { items, min, max } => {
                let mut out = json!({});
                if let Some(min) = min {
                    out["minItems"] = json!(min);
                }
                if let Some(max) = max {
                    out["maxItems"] = json!(max);
                }
                out["type"] = json!("array");
                out["items"] = Value::Object(items.to_json());
                out
            }
            Kind::Object { fields, loose } => {
                let properties: Map<String, Value> =
                    fields.iter().map(|(name, field)| (name.clone(), Value::Object(field.to_json()))).collect();
                let required: Vec<&String> = fields.iter().filter(|(_, f)| !f.optional).map(|(name, _)| name).collect();
                let mut out = json!({"type": "object", "properties": properties});
                if !required.is_empty() {
                    out["required"] = json!(required);
                }
                if *loose {
                    out["additionalProperties"] = json!({});
                }
                out
            }
            Kind::Record(values) => {
                json!({"type": "object", "propertyNames": {"type": "string"}, "additionalProperties": values.to_json()})
            }
            Kind::Union(options) => any_of(options.iter().map(|o| Value::Object(o.to_json())).collect()),
            Kind::Intersection(left, right) => json!({"allOf": [left.to_json(), right.to_json()]}),
            Kind::Nullable(inner) => any_of(vec![Value::Object(inner.to_json()), json!({"type": "null"})]),
        };
        match value {
            Value::Object(map) => map,
            _ => Map::new(),
        }
    }
}

fn check_text(s: &str, rules: &Text, at: &mut Check) {
    let length = s.chars().count();
    if let Some(min) = rules.min.filter(|min| length < *min) {
        at.fail(format!("Too small: expected string to have >={min} characters"));
    }
    if rules.uuid && !is_uuid(s) {
        at.fail("Invalid UUID");
    }
    if let Some((pattern, message)) = &rules.pattern
        && !(pattern.matches)(s)
    {
        at.fail(
            message.map_or_else(|| format!("Invalid string: must match pattern /{}/", pattern.source), str::to_string),
        );
    }
    if let Some(max) = rules.max.filter(|max| length > *max) {
        at.fail(format!("Too big: expected string to have <={max} characters"));
    }
}

fn check_number(n: f64, rules: &Num, at: &mut Check) {
    if rules.int {
        if n.fract() != 0.0 {
            let message = "Invalid input: expected int, received number".to_string();
            at.issues.push(Issue { path: at.path.clone(), message, expected: Some("int") });
            return;
        }
        if n.abs() > MAX_SAFE {
            at.fail(if n > 0.0 {
                format!("Too big: expected int to be <={MAX_SAFE}")
            } else {
                format!("Too small: expected int to be >=-{MAX_SAFE}")
            });
            return;
        }
    }
    if rules.positive && n <= 0.0 {
        at.fail("Too small: expected number to be >0");
    }
    if let Some(min) = rules.min.filter(|min| n < *min as f64) {
        at.fail(format!("Too small: expected number to be >={min}"));
    }
    if let Some(max) = rules.max.filter(|max| n > *max as f64) {
        at.fail(format!("Too big: expected number to be <={max}"));
    }
}
