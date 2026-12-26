//! The small hand-written tool set that the Claude Desktop extension ships.

use std::sync::Arc;

use chrono::Local;
use reqwest::Method;
use serde_json::{Map, Value, json};

use crate::api_client::{ApiClient, Query};
use crate::category_lookup::{self as lookup, CategoryCache};
use crate::js;
use crate::schema::{self, DATE, NOT_BLANK, Num, Schema, Text};
use crate::tools::{Action, Tool, ToolSet, money};

#[derive(Clone, Copy)]
enum Which {
    AddExpense,
    ListExpenses,
    GetExpense,
    UpdateExpense,
    RemoveExpense,
    GetExpenseTotals,
    ListCategories,
    ListSubcategories,
    ListTags,
}

/// The API client and the category cache, shared by all tools of a process.
#[derive(Clone)]
pub struct Shared {
    pub api: Arc<ApiClient>,
    pub categories: Arc<CategoryCache>,
}

impl Shared {
    pub fn new(api: ApiClient) -> Self {
        Shared { api: Arc::new(api), categories: Arc::default() }
    }
}

pub struct Curated {
    which: Which,
    shared: Shared,
}

fn name() -> Schema {
    schema::text(Text { min: Some(1), ..Text::default() })
}

fn date() -> Schema {
    schema::text(Text { pattern: Some((DATE, None)), ..Text::default() })
}

fn date_with_hint() -> Schema {
    schema::text(Text { pattern: Some((DATE, Some("Use YYYY-MM-DD"))), ..Text::default() })
}

fn description() -> Schema {
    schema::text(Text { pattern: Some((NOT_BLANK, None)), max: Some(500), ..Text::default() })
}

fn tag_names() -> Schema {
    schema::array(name(), Some(1), Some(10))
}

fn amount() -> Schema {
    schema::number(Num { positive: true, ..Num::default() })
}

fn int(min: i64, max: Option<i64>) -> Schema {
    schema::number(Num { int: true, min: Some(min), max, ..Num::default() }).optional()
}

pub fn tools(shared: &Shared) -> ToolSet {
    let list: Vec<(Which, &str, &str, &str, Schema)> = vec![
        (
            Which::AddExpense,
            "add_expense",
            "Add expense",
            "Add a new expense by category name (e.g. \"Food\") — no need to look up category IDs first. \
             Date defaults to today if not given. A subcategory, a description and at least one existing \
             tag are required: look them up with list_subcategories and list_tags, and ask the user if unsure.",
            schema::object(vec![
                ("amount", amount().describe("Expense amount, e.g. 12.50")),
                ("categoryName", name().describe("Category name, e.g. 'Food'")),
                ("subcategoryName", name().describe("Subcategory name under that category")),
                ("date", date_with_hint().optional().describe("Date as YYYY-MM-DD. Defaults to today if omitted.")),
                ("description", description().describe("Merchant and what was bought")),
                ("tagNames", tag_names().describe("Names of existing tags")),
            ]),
        ),
        (
            Which::ListExpenses,
            "list_expenses",
            "List / search expenses",
            "List recent expenses, optionally filtered by category name and/or date range. Use this to find \
             an expense's id before calling update_expense or remove_expense. \
             'search' only filters within the fetched page, not the whole history — narrow with dates or \
             increase pageSize if you cannot find something.",
            schema::object(vec![
                ("categoryName", schema::string().optional()),
                ("startDate", date().optional()),
                ("endDate", date().optional()),
                ("search", schema::string().optional().describe("Case-insensitive substring match on description")),
                ("page", int(1, None)),
                ("pageSize", int(1, Some(100))),
            ]),
        ),
        (
            Which::GetExpense,
            "get_expense",
            "Get expense details",
            "Get full details for one expense by id.",
            schema::object(vec![("id", schema::uuid())]),
        ),
        (
            Which::UpdateExpense,
            "update_expense",
            "Update an expense",
            "Update one or more fields of an existing expense by id. Only the fields you provide are changed. \
             Use list_expenses first to find the id. The saved expense must have a subcategory, a description \
             and a tag, so an older incomplete one needs the missing ones too. Send categoryName with subcategoryName.",
            schema::object(vec![
                ("id", schema::uuid()),
                ("amount", amount().optional()),
                ("categoryName", name().optional()),
                ("subcategoryName", name().optional()),
                ("date", date_with_hint().optional()),
                ("description", description().optional()),
                ("tagNames", tag_names().optional().describe("Replaces the tags; names of existing tags")),
            ]),
        ),
        (
            Which::RemoveExpense,
            "remove_expense",
            "Remove an expense",
            "Soft-delete an expense by id. Use list_expenses first to find the id.",
            schema::object(vec![("id", schema::uuid())]),
        ),
        (
            Which::GetExpenseTotals,
            "get_expense_totals",
            "Get expense totals",
            "Get the total spent (and count) for a period and/or category, e.g. \"how much have I spent \
             on Food this month?\" Also reports the budget amount for that category/period if one is set.",
            schema::object(vec![
                ("categoryName", schema::string().optional()),
                ("startDate", date().optional()),
                ("endDate", date().optional()),
                ("filterYear", int(1900, Some(2100))),
                ("filterMonth", int(1, Some(12))),
            ]),
        ),
        (
            Which::ListCategories,
            "list_categories",
            "List categories",
            "List all available expense category names. Use this to disambiguate when a spoken category \
             name might not match exactly (e.g. confirm 'Food' vs 'Fast Food' with the user).",
            schema::object(vec![]),
        ),
        (
            Which::ListSubcategories,
            "list_subcategories",
            "List subcategories",
            "List the subcategory names under a category. Use before adding an expense.",
            schema::object(vec![("categoryName", name())]),
        ),
        (
            Which::ListTags,
            "list_tags",
            "List tags",
            "List the existing tag names. Use before adding an expense.",
            schema::object(vec![]),
        ),
    ];
    let mut tools = ToolSet::default();
    for (which, name, title, description, schema) in list {
        let action = Action::Curated(Curated { which, shared: shared.clone() });
        let (name, title, description) = (name.into(), title.into(), description.into());
        tools.register(Tool { name, title, description, schema, action }).expect("the names above are unique");
    }
    tools
}

/// A string argument that is present and not empty.
fn given<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args[key].as_str().filter(|s| !s.is_empty())
}

/// Query parameters for the arguments that are present, under the same names.
fn query(args: &Value, keys: &[&str]) -> Query {
    keys.iter().filter_map(|key| Some((key.to_string(), js::string(args.get(*key)?)))).collect()
}

/// `Food / Groceries`
fn category_text(expense: &Value) -> String {
    let category = expense["category"]["name"].as_str().unwrap_or("Uncategorized");
    let subcategory = expense["subcategory"]["name"].as_str().filter(|s| !s.is_empty());
    subcategory.map_or_else(|| category.to_string(), |sub| format!("{category} / {sub}"))
}

fn or_none_found(names: String, message: &str) -> String {
    if names.is_empty() { message.into() } else { names }
}

impl Curated {
    pub async fn run(&self, args: &Value) -> Result<String, String> {
        match self.which {
            Which::AddExpense => self.add_expense(args).await,
            Which::ListExpenses => self.list_expenses(args).await,
            Which::GetExpense => self.get_expense(args).await,
            Which::UpdateExpense => self.update_expense(args).await,
            Which::RemoveExpense => self.remove_expense(args).await,
            Which::GetExpenseTotals => self.get_expense_totals(args).await,
            Which::ListCategories => {
                let rows = self.shared.categories.categories(&self.shared.api).await?;
                Ok(if rows.is_empty() { "No categories found.".into() } else { lookup::names(&rows) })
            }
            Which::ListSubcategories => {
                let category_id = self.category_id(given(args, "categoryName")).await?.unwrap_or_default();
                let rows = lookup::subcategories(&self.shared.api, &category_id).await?;
                Ok(or_none_found(lookup::names(&rows), "No subcategories found."))
            }
            Which::ListTags => {
                Ok(or_none_found(lookup::names(&lookup::tags(&self.shared.api).await?), "No tags found."))
            }
        }
    }

    async fn api(&self, method: Method, path: &str, query: Query, body: Option<Value>) -> Result<Value, String> {
        Ok(self.shared.api.request(method, path, query, body).await?.unwrap_or(Value::Null))
    }

    async fn category_id(&self, name: Option<&str>) -> Result<Option<String>, String> {
        match name {
            Some(name) => self.shared.categories.category_id(&self.shared.api, name).await.map(Some),
            None => Ok(None),
        }
    }

    async fn add_expense(&self, args: &Value) -> Result<String, String> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let date = args["date"].as_str().unwrap_or(&today);
        let mut expense = Map::new();
        for key in ["amount", "categoryName", "subcategoryName", "date", "description", "tagNames"] {
            if key == "date" {
                expense.insert(key.into(), json!(date));
            } else if let Some(value) = args.get(key) {
                expense.insert(key.into(), value.clone());
            }
        }
        expense.insert("source".into(), json!("api"));
        let body = json!({ "expenses": [expense] });
        let result = self.api(Method::POST, "/expenses/bulk", vec![], Some(body)).await?;

        if result["summary"]["created"] == 1 {
            let category = js::field(args, "categoryName");
            let subcategory = given(args, "subcategoryName").map(|s| format!(" / {s}")).unwrap_or_default();
            return Ok(format!(
                "Added {} to {category}{subcategory} on {date}. Expense id: {}",
                money(&args["amount"])?,
                result["created"][0]["id"].as_str().unwrap_or("undefined")
            ));
        }
        if result["summary"]["duplicates"].as_f64().is_some_and(|n| n > 0.0) {
            let reason = result["duplicates"][0]["reason"].as_str().unwrap_or("undefined");
            return Ok(format!("Not added — this looks like a duplicate of an existing expense: {reason}"));
        }
        let error = result["failed"][0]["error"].as_str().unwrap_or("unknown error");
        Ok(format!("Could not add the expense: {error}"))
    }

    async fn list_expenses(&self, args: &Value) -> Result<String, String> {
        let mut query = query(args, &["startDate", "endDate", "page", "pageSize"]);
        if let Some(id) = self.category_id(given(args, "categoryName")).await? {
            query.insert(0, ("categoryId".into(), id));
        }
        let result = self.api(Method::GET, "/expenses", query, None).await?;
        let needle = given(args, "search").map(str::to_lowercase);
        let matches = |row: &&Value| match &needle {
            Some(needle) => row["description"].as_str().is_some_and(|d| d.to_lowercase().contains(needle)),
            None => true,
        };
        let mut lines = Vec::new();
        for row in result["data"].as_array().into_iter().flatten().filter(matches) {
            let description = given(row, "description").map(|d| format!(" — {d}")).unwrap_or_default();
            lines.push(format!(
                "- {} | {} | {} | {}{description}",
                js::field(row, "id"),
                js::field(row, "date"),
                money(&row["amount"])?,
                category_text(row)
            ));
        }
        if lines.is_empty() {
            return Ok("No expenses matched.".into());
        }
        let page = |key: &str| js::field(&result["pagination"], key);
        Ok(format!(
            "Showing {} of {} total (page {}/{}).\n{}",
            lines.len(),
            page("total"),
            page("page"),
            page("totalPages"),
            lines.join("\n")
        ))
    }

    async fn get_expense(&self, args: &Value) -> Result<String, String> {
        let path = format!("/expenses/{}", js::field(args, "id"));
        let expense = self.api(Method::GET, &path, vec![], None).await?;
        let description = given(&expense, "description").map(|d| format!("\nDescription: {d}")).unwrap_or_default();
        Ok(format!(
            "{} (total with tax: {}) on {} — {}{description}\nId: {}",
            money(&expense["amount"])?,
            money(&expense["totalWithTax"])?,
            js::field(&expense, "date"),
            category_text(&expense),
            js::field(&expense, "id")
        ))
    }

    async fn update_expense(&self, args: &Value) -> Result<String, String> {
        let category_id = self.category_id(given(args, "categoryName")).await?;
        let subcategory_id = match (given(args, "subcategoryName"), &category_id) {
            (Some(name), Some(category_id)) => Some(lookup::subcategory_id(&self.shared.api, category_id, name).await?),
            _ => None,
        };
        let tag_ids = match args["tagNames"].as_array() {
            Some(names) => Some(lookup::tag_ids(&self.shared.api, names).await?),
            None => None,
        };
        let fields = [
            ("amount", args.get("amount").cloned()),
            ("categoryId", category_id.map(Value::from)),
            ("subcategoryId", subcategory_id.map(Value::from)),
            ("date", args.get("date").cloned()),
            ("description", args.get("description").cloned()),
            ("tagIds", tag_ids.map(Value::from)),
        ];
        let body: Map<String, Value> = fields.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect();
        let path = format!("/expenses/{}", js::field(args, "id"));
        let updated = self.api(Method::PUT, &path, vec![], Some(Value::Object(body))).await?;
        Ok(format!(
            "Updated. Now: {} on {} — {}",
            money(&updated["amount"])?,
            js::field(&updated, "date"),
            category_text(&updated)
        ))
    }

    async fn remove_expense(&self, args: &Value) -> Result<String, String> {
        let id = js::field(args, "id");
        self.api(Method::DELETE, &format!("/expenses/{id}"), vec![], None).await?;
        Ok(format!("Removed expense {id}."))
    }

    async fn get_expense_totals(&self, args: &Value) -> Result<String, String> {
        let category = given(args, "categoryName");
        let mut query = query(args, &["startDate", "endDate", "filterYear", "filterMonth"]);
        if let Some(id) = self.category_id(category).await? {
            query.insert(0, ("categoryId".into(), id));
        }
        let totals = self.api(Method::GET, "/expenses/totals", query, None).await?;
        let scope = category.map(|c| format!(" on {c}")).unwrap_or_default();
        let (total, count) = (money(&totals["total"])?, js::field(&totals, "count"));
        let budget = match totals.get("budgetAmount") {
            Some(amount) => format!(" Budget: {} ({}).", money(amount)?, js::field(&totals, "budgetPeriod")),
            None => String::new(),
        };
        Ok(format!("Spent {total} across {count} expense(s){scope}.{budget}"))
    }
}
