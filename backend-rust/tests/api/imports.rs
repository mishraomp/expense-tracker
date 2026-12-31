use std::io::{Cursor, Read, Write};

use expense_tracker_api::{csv, modules::import};
use serde_json::{Value, json};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::support::*;

fn pack(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn workbook(rows: &str) -> Vec<u8> {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let pkg = "http://schemas.openxmlformats.org/package/2006/relationships";
    pack(&[
        (
            "_rels/.rels",
            &format!(
                r#"<Relationships xmlns="{pkg}"><Relationship Id="r" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml",
            &format!(
                r#"<workbook xmlns="{main}" xmlns:r="{rel}"><sheets><sheet name="One" sheetId="1" r:id="r1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            &format!(
                r#"<Relationships xmlns="{pkg}"><Relationship Id="r1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            &format!(r#"<worksheet xmlns="{main}"><sheetData>{rows}</sheetData></worksheet>"#),
        ),
    ])
}

#[test]
fn csv_and_workbook_rows_are_read() {
    let t = csv::parse(b"date,amount,category,description\n2025-01-01,10,Utilities,Test").unwrap();
    assert_eq!((t.get(0, "date"), t.get(0, "amount")), ("2025-01-01", "10"));
    let text = |cell: &str, t: &str| format!(r#"<c r="{cell}" t="inlineStr"><is><t>{t}</t></is></c>"#);
    let rows = format!(
        r#"<row r="1">{}{}{}</row><row r="2">{}<c r="B2"><v>10</v></c>{}</row>"#,
        text("A1", "Date"),
        text("B1", "Amount"),
        text("C1", "Category"),
        text("A2", "2025-01-01"),
        text("C2", "Utilities"),
    );
    let t = import::parse_workbook(&workbook(&rows)).unwrap();
    assert_eq!((t.get(0, "date"), t.get(0, "amount"), t.get(0, "category")), ("2025-01-01", "10", "Utilities"));
}

/// Runs a CSV file through the import and returns the finished session.
async fn run(api: &Api, text: &str) -> Value {
    let session = import::create_session(&api.db, id(ALICE), "a.csv", "csv").await.unwrap();
    import::process(&api.db, session.id, id(ALICE), &csv::parse(text.as_bytes()).unwrap()).await.unwrap();
    import::find_session(&api.db, session.id).await.unwrap().unwrap().json()
}

#[tokio::test]
async fn a_row_reports_everything_that_is_wrong() {
    let api = Api::new().await;
    let rows = "date,amount,category,subcategory,description,tags\ninvalid,abc,,,,\n2026-01-01,5,Food & Dining,,,\n";
    let session = run(&api, rows).await;
    assert_eq!((&session["status"], &session["failedRows"]), (&json!("failed"), &json!(2)));
    let first = session["errorDetails"][0].to_string();
    assert!(
        first.contains("Amount must be") && first.contains("Invalid date") && first.contains("Category is required")
    );
    assert_eq!(
        session["errorDetails"][1],
        json!({ "row": 3, "errors": ["Subcategory is required", "Description is required", "At least one tag is required"] })
    );
}

#[tokio::test]
async fn a_complete_row_is_stored_with_its_tags() {
    let api = Api::new().await;
    let rows = "date,amount,category,subcategory,description,tags\n01/02/2026,5,food & dining,groceries,Imported milk,costco;Weekly\n";
    let session = run(&api, rows).await;
    assert_eq!((&session["status"], &session["successfulRows"]), (&json!("completed"), &json!(1)), "{session}");
    let stored = "SELECT e.date || ' ' || e.subcategory_id || ' ' || e.source || ' ' || count(*) FROM expenses e
        JOIN expense_tags t ON t.expense_id = e.id WHERE description = 'Imported milk' GROUP BY e.id";
    assert_eq!(api.value(stored).await, format!("2026-01-02 {GROCERIES} imported 2"));
    // The same row again is a duplicate.
    assert_eq!(run(&api, rows).await["successfulRows"], 0);
}

const EXPENSES: &str = "date,amount,category,subcategory,description,tags\n";

#[tokio::test]
async fn full_import_creates_categories_subcategories_budgets_and_expenses() {
    let api = Api::new().await;
    let zip = pack(&[
        ("categories.csv", "name,type,color_code,icon,budget_amount,budget_period\nMyCat,custom,#fff,x,100,monthly\n"),
        ("subcategories.csv", "category,name,budget_amount,budget_period\nMyCat,MySub,50,annual\n"),
        ("expenses.csv", &format!("{EXPENSES}2026-01-01,5,MyCat,MySub,Milk,Costco\n")),
    ]);
    let answer = api.upload("POST", "/import/full", ("file", "a.zip", "application/zip"), &zip, &[]).await;
    assert_eq!(answer.status, 202, "{}", answer.body);
    assert_eq!(
        answer.body,
        json!({ "categoriesCreated": 1, "categoriesUpdated": 0, "subcategoriesUpserted": 1, "expensesCreated": 1, "expensesSkipped": 0 })
    );
    let budgets =
        "SELECT string_agg(b.amount || ' ' || coalesce(c.name, s.name), ', ' ORDER BY b.amount) FROM budgets b
        LEFT JOIN categories c ON c.id = b.category_id LEFT JOIN subcategories s ON s.id = b.subcategory_id
        WHERE b.created_at > '2026-02-01'";
    assert_eq!(api.value(budgets).await, "50.00 MySub, 100.00 MyCat");
}

#[tokio::test]
async fn full_import_makes_tags_counts_skipped_rows_and_ignores_duplicates() {
    let api = Api::new().await;
    let rows = "2026-01-01,5,Food & Dining,Groceries,Milk,Costco;Brand new\n2026-01-02,6,Food & Dining,,No subcategory,Costco\n";
    let zip = pack(&[("expenses.csv", &format!("{EXPENSES}{rows}"))]);
    let first = import::import_archive(&api.db, id(ALICE), &zip).await.unwrap();
    assert_eq!((first.expenses_created, first.expenses_skipped), (1, 1));
    assert_eq!(api.value("SELECT count(*) FROM tags WHERE name = 'Brand new'").await, "1");
    let second = import::import_archive(&api.db, id(ALICE), &zip).await.unwrap();
    assert_eq!(second.expenses_created, 0);
}

#[tokio::test]
async fn export_has_three_files_that_can_be_imported_again() {
    let api = Api::new().await;
    let data = expense_tracker_api::modules::export::archive(&api.db, id(ALICE)).await.unwrap();
    let mut zip = ZipArchive::new(Cursor::new(&data)).unwrap();
    let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["categories.csv", "expenses.csv", "subcategories.csv"]);
    let mut text = String::new();
    zip.by_name("expenses.csv").unwrap().read_to_string(&mut text).unwrap();
    assert_eq!(csv::parse(text.as_bytes()).unwrap().rows.len(), 31);
    let again = import::import_archive(&api.db, id(ALICE), &data).await.unwrap();
    assert_eq!(again.expenses_created, 0);
}

const ZIP: (&str, &str, &str) = ("file", "a.zip", "application/zip");
const XLSX: (&str, &str, &str) = ("file", "a.xlsx", "application/octet-stream");
const CSV: (&str, &str, &str) = ("file", "a.csv", "text/csv");

/// Uploads a table and waits until its import ends.
async fn upload_and_wait(api: &Api, text: &str) -> Value {
    let made = api.upload("POST", "/import/upload", CSV, text.as_bytes(), &[]).await;
    assert_eq!(made.status, 202, "{}", made.body);
    let path = format!("/import/{}", made.body["id"].as_str().unwrap());
    for _ in 0..100 {
        let session = api.get(&path).await.body;
        if session["status"] != "processing" {
            return session;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the import did not end");
}

#[tokio::test]
async fn an_archive_that_unpacks_to_too_much_text_is_refused() {
    let api = Api::new().await;
    let zip = pack(&[("expenses.csv", &format!("{EXPENSES}{}", "0".repeat(11 << 20)))]);
    assert!(zip.len() < 1 << 20);
    let answer = api.upload("POST", "/import/full", ZIP, &zip, &[]).await;
    assert_eq!(answer.status, 400, "{}", answer.body);
}

#[tokio::test]
async fn an_archive_with_too_many_rows_is_refused_before_anything_is_stored() {
    let api = Api::new().await;
    let zip = pack(&[("categories.csv", "name\nNever stored\n"), ("expenses.csv", &"0\n".repeat(60_000))]);
    assert_eq!(api.upload("POST", "/import/full", ZIP, &zip, &[]).await.status, 400);
    assert_eq!(api.value("SELECT count(*) FROM categories WHERE name = 'Never stored'").await, "0");
}

#[tokio::test]
async fn a_workbook_that_grows_too_much_in_memory_is_refused() {
    let api = Api::new().await;
    let far_cell = r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="100"><c r="XFD100"><v>1</v></c></row>"#;
    for rows in [far_cell.to_owned(), " ".repeat(21 << 20)] {
        let answer = api.upload("POST", "/import/upload", XLSX, &workbook(&rows), &[]).await;
        assert_eq!(answer.status, 400, "{}", answer.body);
    }
    // The refused files do not leave a session that never ends.
    assert_eq!(api.value("SELECT count(*) FROM import_sessions WHERE status = 'processing'").await, "0");
}

#[tokio::test]
async fn an_amount_the_database_cannot_hold_fails_only_its_own_row() {
    let api = Api::new().await;
    let row = |amount: &str, text: &str| format!("2026-01-02,{amount},Food & Dining,Groceries,{text},Costco\n");
    let rows = [row("99999999.99", "Largest"), row("99999999.995", "Too large"), row("0.001", "Too small")].concat();
    let session = upload_and_wait(&api, &format!("{EXPENSES}{rows}")).await;
    assert_eq!((&session["status"], &session["successfulRows"]), (&json!("completed"), &json!(1)), "{session}");
    assert_eq!(
        session["errorDetails"],
        json!([
            { "row": 3, "errors": ["Amount must not be greater than 99999999.99"] },
            { "row": 4, "errors": ["Amount must be a positive number"] },
        ])
    );
}

#[tokio::test]
async fn an_amount_with_a_separator_or_a_day_that_does_not_exist_fails_its_row() {
    let api = Api::new().await;
    let row = |date: &str, amount: &str, text: &str| format!("{date},{amount},food & dining,groceries,{text},costco\n");
    let rows = [
        row("2026-01-02", "\"1,234.56\"", "Separator"),
        row("25/12/2025", "5", "Month"),
        row("2025-02-30", "5", "Day"),
        row("01/02/2026", "5", "Good"),
    ]
    .concat();
    let session = run(&api, &format!("{EXPENSES}{rows}")).await;
    assert_eq!(
        (&session["status"], &session["successfulRows"], &session["failedRows"]),
        (&json!("completed"), &json!(1), &json!(3)),
        "{session}"
    );
    assert_eq!(
        session["errorDetails"],
        json!([
            { "row": 2, "errors": ["Amount must be a positive number"] },
            { "row": 3, "errors": ["Invalid date format (expected MM/DD/YYYY or YYYY-MM-DD)"] },
            { "row": 4, "errors": ["Invalid date format (expected MM/DD/YYYY or YYYY-MM-DD)"] },
        ])
    );
    assert_eq!(api.value("SELECT count(*) FROM expenses WHERE description = 'Separator'").await, "0");
}

#[tokio::test]
async fn an_import_that_breaks_is_marked_as_failed() {
    let api = Api::new().await;
    // PostgreSQL refuses text with a NUL character.
    let session = upload_and_wait(&api, &format!("{EXPENSES}2026-01-02,5,Fo\0od,Groceries,Milk,Costco\n")).await;
    assert_eq!(
        (&session["status"], &session["totalRows"], &session["successfulRows"], &session["failedRows"]),
        (&json!("failed"), &json!(1), &json!(0), &json!(1)),
        "{session}"
    );
}

/// axum limits a body to 2 MB unless told otherwise; an import file may be larger.
#[tokio::test]
async fn an_upload_above_two_megabytes_is_accepted_up_to_its_limit() {
    let api = Api::new().await;
    let send = async |megabytes: usize| {
        // One row, with its size in a column that the import does not read.
        let mut csv = b"date,amount,category,description,notes\n2025-01-01,10,Utilities,Test,".to_vec();
        csv.resize(megabytes << 20, b'x');
        api.upload("POST", "/import/upload", ("file", "big.csv", "text/csv"), &csv, &[]).await
    };
    let ok = send(3).await;
    assert!(ok.status < 300, "{}", ok.body);
    assert_eq!(send(11).await.status, 413);
}
