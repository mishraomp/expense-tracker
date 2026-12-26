//! One JSON object per line on stderr. stdout belongs to the stdio transport.

use chrono::{SecondsFormat, Utc};
use serde_json::{Map, Value, json};

/// `fields` must be a JSON object.
pub fn log(event: &str, fields: Value) {
    let mut line = Map::new();
    line.insert("ts".into(), json!(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)));
    line.insert("event".into(), json!(event));
    if let Value::Object(fields) = fields {
        line.extend(fields);
    }
    eprintln!("{}", crate::js::stringify(&Value::Object(line)));
}
