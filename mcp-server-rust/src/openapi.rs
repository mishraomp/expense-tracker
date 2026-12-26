//! One tool per operation in the API's OpenAPI document, so that the tools
//! follow the API without hand-written code. File uploads are left out: a tool
//! call has no file to attach.

use std::sync::Arc;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde_json::{Map, Value};

use crate::api_client::{ApiClient, Query};
use crate::js;
use crate::schema::{self, Kind, Schema};
use crate::tools::{Action, Tool, ToolSet};

const METHODS: [(&str, Method); 5] = [
    ("get", Method::GET),
    ("post", Method::POST),
    ("put", Method::PUT),
    ("patch", Method::PATCH),
    ("delete", Method::DELETE),
];
/// The characters that `encodeURIComponent` escapes.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');
/// Stops a schema that refers to itself.
const MAX_DEPTH: usize = 32;

enum Body {
    None,
    /// The `items` argument is the whole body.
    Array,
    Fields(Vec<String>),
}

pub struct Operation {
    api: Arc<ApiClient>,
    method: Method,
    path: String,
    path_params: Vec<String>,
    query_params: Vec<String>,
    body: Body,
}

impl Operation {
    pub async fn run(&self, args: &Value) -> Result<String, String> {
        let mut path = self.path.clone();
        for name in &self.path_params {
            let value = args.get(name).filter(|v| !v.is_null()).map(js::string).unwrap_or_default();
            path = path.replacen(&format!("{{{name}}}"), &utf8_percent_encode(&value, COMPONENT).to_string(), 1);
        }
        let query: Query =
            self.query_params.iter().filter_map(|name| Some((name.clone(), js::string(args.get(name)?)))).collect();
        let body = match &self.body {
            Body::None => None,
            Body::Array => args.get("items").cloned(),
            Body::Fields(keys) => Some(Value::Object(
                keys.iter().filter_map(|key| Some((key.clone(), args.get(key)?.clone()))).collect::<Map<_, _>>(),
            )),
        };
        let result = self.api.request_by_path(self.method.clone(), &path, query, body).await?;
        Ok(result.map_or_else(|| "OK (no content)".into(), |value| js::stringify_pretty(&value)))
    }
}

struct Components<'a>(&'a Value);

fn text<'a>(schema: &'a Value, key: &str) -> Option<&'a str> {
    schema[key].as_str().filter(|s| !s.is_empty())
}

fn list<'a>(schema: &'a Value, key: &str) -> Option<&'a [Value]> {
    schema[key].as_array().map(Vec::as_slice).filter(|items| !items.is_empty())
}

fn is_required(schema: &Value, key: &str) -> bool {
    schema["required"].as_array().is_some_and(|names| names.iter().any(|name| name == key))
}

impl<'a> Components<'a> {
    fn resolve(&self, schema: &'a Value) -> &'a Value {
        match text(schema, "$ref") {
            Some(target) => &self.0[target.rsplit('/').next().unwrap_or_default()],
            None => schema,
        }
    }

    fn schema(&self, raw: &'a Value, depth: usize) -> Schema {
        if depth > MAX_DEPTH {
            return Schema::new(Kind::Unknown);
        }
        let schema = self.resolve(raw);
        let each = |options: &'a [Value]| options.iter().map(|o| self.schema(o, depth + 1)).collect::<Vec<_>>();
        let union = |mut options: Vec<Schema>| {
            if options.len() == 1 { options.remove(0) } else { Schema::new(Kind::Union(options)) }
        };
        let kind = schema["type"].as_str().unwrap_or_default();
        let base = if let Some(options) = list(schema, "oneOf").or_else(|| list(schema, "anyOf")) {
            union(each(options))
        } else if let Some(options) = list(schema, "allOf") {
            let join = |a, b| Schema::new(Kind::Intersection(Box::new(a), Box::new(b)));
            each(options).into_iter().reduce(join).unwrap_or(Schema::new(Kind::Unknown))
        } else if let Some(values) = list(schema, "enum") {
            match values.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<_>>>() {
                Some(names) => Schema::new(Kind::Enum(names)),
                None => union(values.iter().map(|v| Schema::new(Kind::Literal(v.clone()))).collect()),
            }
        } else if kind == "array" {
            let items = &schema["items"];
            let items = if items.is_null() { Schema::new(Kind::Unknown) } else { self.schema(items, depth + 1) };
            schema::array(items, None, None)
        } else if kind == "object" || schema["properties"].is_object() {
            if schema["additionalProperties"].is_object() {
                Schema::new(Kind::Record(Box::new(self.schema(&schema["additionalProperties"], depth + 1))))
            } else {
                Schema::new(Kind::Object { fields: self.fields(schema, depth + 1), loose: true })
            }
        } else {
            match kind {
                "integer" | "number" => schema::number(Default::default()),
                "boolean" => Schema::new(Kind::Boolean),
                _ => schema::string(),
            }
        };
        if schema["nullable"] == true { Schema::new(Kind::Nullable(Box::new(base))) } else { base }
    }

    fn fields(&self, schema: &'a Value, depth: usize) -> Vec<(String, Schema)> {
        let properties = schema["properties"].as_object();
        let field = |(key, value)| (String::clone(key), self.field(value, is_required(schema, key), depth));
        properties.into_iter().flatten().map(field).collect()
    }

    fn field(&self, raw: &'a Value, required: bool, depth: usize) -> Schema {
        let mut field = self.schema(raw, depth);
        if let Some(description) = text(self.resolve(raw), "description") {
            field = field.describe(description);
        }
        if required { field } else { field.optional() }
    }
}

/// `ExpensesController_getTotals_v1` becomes `expenses_get_totals`.
pub fn tool_name(operation_id: &str) -> String {
    let mut name = operation_id.replacen("Controller_", "_", 1);
    if let Some((start, version)) = name.rsplit_once("_v")
        && !version.is_empty()
        && version.bytes().all(|c| c.is_ascii_digit())
    {
        name = start.to_string();
    }
    let mut out = String::new();
    let mut previous = ' ';
    for c in name.chars() {
        if c.is_ascii_uppercase() && (previous.is_ascii_lowercase() || previous.is_ascii_digit()) {
            out.push('_');
        }
        out.push(c);
        previous = c;
    }
    out.to_lowercase()
}

fn operation_tool(
    api: &Arc<ApiClient>,
    (path, method, method_name): (&str, &Method, &str),
    operation: &Value,
    components: &Components,
) -> Tool {
    let name = tool_name(operation["operationId"].as_str().unwrap_or_default());
    let mut fields: Vec<(String, Schema)> = Vec::new();
    let mut set = |key: &str, schema: Schema| match fields.iter_mut().find(|(name, _)| name == key) {
        Some(field) => field.1 = schema,
        None => fields.push((key.to_string(), schema)),
    };

    let (mut path_params, mut query_params) = (Vec::new(), Vec::new());
    for param in operation["parameters"].as_array().into_iter().flatten() {
        let place = param["in"].as_str().unwrap_or_default();
        let param_name = param["name"].as_str().unwrap_or_default();
        match place {
            "path" => path_params.push(param_name.to_string()),
            "query" => query_params.push(param_name.to_string()),
            _ => continue,
        }
        // A missing schema means a string, and so does `Value::Null` here.
        let field = components.field(&param["schema"], param["required"] == true, 0);
        let description = param["description"].as_str().map(str::to_string);
        set(param_name, field.describe(description.unwrap_or_else(|| format!("{place} parameter \"{param_name}\""))));
    }

    let raw = &operation["requestBody"]["content"]["application/json"]["schema"];
    let schema = components.resolve(raw);
    let body = if schema["type"] == "array" {
        set("items", components.field(schema, true, 0).describe("Request body array"));
        Body::Array
    } else {
        let body_fields = components.fields(schema, 0);
        let keys: Vec<String> = body_fields.iter().map(|(key, _)| key.clone()).collect();
        for (key, field) in body_fields {
            set(&key, field);
        }
        if keys.is_empty() { Body::None } else { Body::Fields(keys) }
    };

    let summary = text(operation, "summary");
    let description = text(operation, "description")
        .or(summary)
        .map(str::to_string)
        .unwrap_or_else(|| format!("{} {path} (auto-generated from the OpenAPI spec)", method_name.to_uppercase()));
    let action = Action::Operation(Operation {
        api: api.clone(),
        method: method.clone(),
        path: path.to_string(),
        path_params,
        query_params,
        body,
    });
    let title = summary.unwrap_or(&name).to_string();
    Tool { name, title, description, schema: Schema::new(Kind::Object { fields, loose: false }), action }
}

/// Adds a tool for every operation that takes JSON or nothing. Returns how many.
pub fn register(tools: &mut ToolSet, api: &Arc<ApiClient>, document: &Value) -> Result<usize, String> {
    let components = Components(&document["components"]["schemas"]);
    let paths = document["paths"].as_object().ok_or("The OpenAPI document has no paths")?;
    let mut registered = 0;
    for (path, operations) in paths {
        for (method_name, method) in &METHODS {
            let operation = &operations[*method_name];
            if text(operation, "operationId").is_none() {
                continue;
            }
            let content = operation["requestBody"]["content"].as_object();
            if content.is_some_and(|types| !types.is_empty() && !types.contains_key("application/json")) {
                continue;
            }
            tools.register(operation_tool(api, (path, method, method_name), operation, &components))?;
            registered += 1;
        }
    }
    Ok(registered)
}
