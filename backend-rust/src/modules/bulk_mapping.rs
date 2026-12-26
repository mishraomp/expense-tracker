//! Suggests the record that an uploaded file belongs to, from the file name.
//! No endpoint uses this yet, as in the TypeScript backend.

use std::sync::LazyLock;

use chrono::NaiveDate;
use fancy_regex::Regex;
use uuid::Uuid;

use super::attachments::Record;

#[derive(Debug, PartialEq)]
pub struct Candidate {
    pub record: Uuid,
    pub kind: Record,
    /// 0 to 1
    pub confidence: f64,
    pub matched_on: Vec<&'static str>,
}

pub struct Entry {
    pub id: Uuid,
    pub date: NaiveDate,
    pub amount: f64,
    pub description: Option<String>,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the pattern is valid")
}

static YMD: LazyLock<Regex> = LazyLock::new(|| regex("([0-9]{4})[-/]([0-9]{2})[-/]([0-9]{2})"));
static COMPACT: LazyLock<Regex> = LazyLock::new(|| regex("([0-9]{4})([0-9]{2})([0-9]{2})"));
static MDY: LazyLock<Regex> = LazyLock::new(|| regex("([0-9]{2})[-/]([0-9]{2})[-/]([0-9]{4})"));
static DECIMAL: LazyLock<Regex> = LazyLock::new(|| regex("([0-9]+)[.,]([0-9]{2})"));
static WHOLE: LazyLock<Regex> = LazyLock::new(|| regex(r"\b[0-9]{2,}\b"));

fn dates(name: &str) -> Vec<NaiveDate> {
    let find = |r: &Regex, [y, m, d]: [usize; 3]| {
        let c = r.captures(name).ok()??;
        let n = |i: usize| c.get(i)?.as_str().parse::<u32>().ok();
        NaiveDate::from_ymd_opt(n(y)? as i32, n(m)?, n(d)?)
    };
    [find(&YMD, [1, 2, 3]), find(&COMPACT, [1, 2, 3]), find(&MDY, [3, 1, 2])].into_iter().flatten().collect()
}

fn amounts(name: &str) -> Vec<f64> {
    let decimals =
        DECIMAL.captures_iter(name).flatten().filter_map(|c| format!("{}.{}", &c[1], &c[2]).parse::<f64>().ok());
    let whole = WHOLE.find_iter(name).flatten().filter_map(|m| m.as_str().parse::<f64>().ok()).filter(|n| *n > 0.0);
    decimals.chain(whole).collect()
}

/// The entries that match the file name, best match first.
pub fn suggest(name: &str, entries: &[Entry], kind: Record) -> Vec<Candidate> {
    let (dates, amounts, lower) = (dates(name), amounts(name), name.to_lowercase());
    let mut out: Vec<Candidate> = Vec::new();
    for e in entries {
        let mut matched_on = Vec::new();
        let mut confidence = 0.0;
        if dates.contains(&e.date) {
            matched_on.push("date");
            confidence += 0.5;
        }
        if amounts.iter().any(|a| (a - e.amount).abs() < 0.01) {
            matched_on.push("amount");
            confidence += 0.3;
        }
        let words = e.description.as_deref().unwrap_or_default().to_lowercase();
        if words.split_whitespace().any(|w| w.chars().count() > 3 && lower.contains(w)) {
            matched_on.push("filename");
            confidence += 0.2;
        }
        if !matched_on.is_empty() {
            out.push(Candidate { record: e.id, kind, confidence, matched_on });
        }
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}
