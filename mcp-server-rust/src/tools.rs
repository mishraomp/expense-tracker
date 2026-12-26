//! The set of tools that one server offers, and how a tool call runs.

use std::time::Instant;

use serde_json::{Value, json};

use crate::curated::Curated;
use crate::js;
use crate::log::log;
use crate::openapi::Operation;
use crate::schema::{Schema, issue_text};

pub enum Action {
    Curated(Curated),
    Operation(Operation),
}

pub struct Tool {
    pub name: String,
    pub title: String,
    pub description: String,
    pub schema: Schema,
    pub action: Action,
}

impl Tool {
    fn definition(&self) -> Value {
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": self.schema.input_schema(),
        })
    }

    /// Runs the tool with checked arguments. `Err` is a message for the model.
    async fn run(&self, args: &Value) -> Value {
        let start = Instant::now();
        let outcome = match &self.action {
            Action::Curated(tool) => tool.run(args).await,
            Action::Operation(operation) => operation.run(args).await,
        };
        let elapsed = start.elapsed().as_millis() as u64;
        // A failed API operation is an ordinary result; only the curated tools log it as an error.
        match (&outcome, &self.action) {
            (Err(error), Action::Curated(_)) => log(
                "tool_call_error",
                json!({"tool": self.name, "arguments": args, "error": error, "durationMs": elapsed}),
            ),
            (Ok(text) | Err(text), _) => {
                log("tool_call", json!({"tool": self.name, "arguments": args, "result": text, "durationMs": elapsed}));
            }
        }
        match outcome {
            Ok(text) => json!({"content": [{"type": "text", "text": text}]}),
            Err(text) => error_result(&text),
        }
    }
}

fn error_result(text: &str) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

#[derive(Default)]
pub struct ToolSet(Vec<Tool>);

impl ToolSet {
    /// Fails if the name is taken, as in the MCP SDK.
    pub fn register(&mut self, tool: Tool) -> Result<(), String> {
        if self.get(&tool.name).is_some() {
            return Err(format!("Tool {} is already registered", tool.name));
        }
        self.0.push(tool);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&Tool> {
        self.0.iter().find(|tool| tool.name == name)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The answer to `tools/list`.
    pub fn definitions(&self) -> Value {
        self.0.iter().map(Tool::definition).collect()
    }

    /// Checks the arguments and runs the tool. `None`: there is no such tool.
    pub async fn call(&self, name: &str, args: Option<&Value>) -> Option<Value> {
        let tool = self.get(name)?;
        let empty = json!({});
        Some(match tool.schema.parse(Some(args.unwrap_or(&empty))) {
            Ok(args) => tool.run(&args).await,
            Err(issues) => error_result(&format!(
                "Input validation error: Invalid arguments for tool {name}: {}",
                issue_text(&issues)
            )),
        })
    }
}

/// `$12.50`
pub fn money(amount: &Value) -> Result<String, String> {
    match amount.as_f64() {
        Some(n) => Ok(format!("${}", js::to_fixed2(n))),
        None => Err(format!("Expected an amount, received {}", js::string(amount))),
    }
}
