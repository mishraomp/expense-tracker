//! GST and PST calculation (`tax-calculation.service.ts`). Taxes are added on top of the amount.

use axum::{Router, extract::State, routing::get};
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, ok},
    js::{self, round2},
};

pub fn routes() -> Router<App> {
    Router::new().route("/tax-rates", get(find))
}

async fn find(State(app): State<App>, user: User) -> ApiResult {
    let rates = rates_for_user(&app.db, user.id).await?;
    ok(json!({ "gstRate": js::dec_num(rates.gst_rate), "pstRate": js::dec_num(rates.pst_rate) }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Rates {
    pub gst_rate: Decimal,
    pub pst_rate: Decimal,
}

impl Default for Rates {
    fn default() -> Self {
        Self { gst_rate: Decimal::new(500, 2), pst_rate: Decimal::new(700, 2) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tax {
    pub gst: Decimal,
    pub pst: Decimal,
}

/// The user's own rates, else the system default, else 5% and 7%.
pub async fn rates_for_user(db: &PgPool, user: Uuid) -> Result<Rates, sqlx::Error> {
    let own = sqlx::query_as("SELECT gst_rate, pst_rate FROM tax_defaults WHERE user_id = $1 LIMIT 1")
        .bind(user)
        .fetch_optional(db)
        .await?;
    if let Some(rates) = own {
        return Ok(rates);
    }
    let system = sqlx::query_as(
        "SELECT gst_rate, pst_rate FROM tax_defaults WHERE is_default AND region IS NULL AND user_id IS NULL LIMIT 1",
    )
    .fetch_optional(db)
    .await?;
    Ok(system.unwrap_or_default())
}

/// Fails if the amount is too large to calculate with. The database cannot hold such an amount either.
pub fn line(amount: Decimal, gst: bool, pst: bool, rates: Rates) -> Result<Tax, ApiError> {
    let part = |on: bool, rate: Decimal| {
        if !on {
            return Ok(Decimal::ZERO);
        }
        let product = amount.checked_mul(rate).ok_or_else(|| ApiError::internal("amount is too large to tax"))?;
        Ok::<_, ApiError>(round2(product / Decimal::ONE_HUNDRED))
    };
    Ok(Tax { gst: part(gst, rates.gst_rate)?, pst: part(pst, rates.pst_rate)? })
}

/// Totals of lines that were rounded one by one.
pub fn total(lines: &[Tax]) -> Tax {
    lines.iter().fold(Tax { gst: Decimal::ZERO, pst: Decimal::ZERO }, |sum, t| Tax {
        gst: sum.gst + t.gst,
        pst: sum.pst + t.pst,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn line_taxes() {
        let r = Rates::default();
        assert_eq!(line(d("100"), true, true, r).unwrap(), Tax { gst: d("5"), pst: d("7") });
        assert_eq!(line(d("100"), true, false, r).unwrap(), Tax { gst: d("5"), pst: d("0") });
        assert_eq!(line(d("100"), false, true, r).unwrap(), Tax { gst: d("0"), pst: d("7") });
        assert_eq!(line(d("100"), false, false, r).unwrap(), Tax { gst: d("0"), pst: d("0") });
        assert_eq!(line(d("0"), true, true, r).unwrap(), Tax { gst: d("0"), pst: d("0") });
        // 10.10 * 5% = 0.505 rounds half up.
        assert_eq!(line(d("10.10"), true, false, r).unwrap().gst, d("0.51"));
        assert_eq!(line(d("33.33"), true, true, r).unwrap(), Tax { gst: d("1.67"), pst: d("2.33") });
        let custom = Rates { gst_rate: d("6.5"), pst_rate: d("8.25") };
        assert_eq!(line(d("99999999.99"), true, true, custom).unwrap(), Tax { gst: d("6500000"), pst: d("8250000") });
    }

    #[test]
    fn an_amount_that_is_too_large_is_an_error() {
        assert!(line(Decimal::MAX, true, false, Rates::default()).is_err());
        assert!(line(Decimal::MAX, false, false, Rates::default()).is_ok());
    }

    #[test]
    fn expense_totals_add_rounded_lines() {
        let r = Rates::default();
        let lines = [line(d("10.10"), true, false, r).unwrap(), line(d("10.10"), true, true, r).unwrap()];
        assert_eq!(total(&lines), Tax { gst: d("1.02"), pst: d("0.71") });
        assert_eq!(total(&[]), Tax { gst: d("0"), pst: d("0") });
    }
}
