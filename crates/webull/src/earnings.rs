//! The earnings row shared by the single-ticker and U.S.-wide routes.
//!
//! Both endpoints answer with the same row shape, so the event is parsed once
//! here and each caller only differs in how it identifies the listing.

use crate::types::{date, integer, number, text, timestamp};
use crate::EarningsEvent;
use serde_json::Value;

/// One event, or nothing when the row cannot be dated or placed in a quarter.
pub(crate) fn parse_row(row: &Value) -> Option<EarningsEvent> {
    let release_at = timestamp(row.get("startDateTime"));
    let release_date =
        date(row.get("startDate")).or_else(|| release_at.map(|at| at.date_naive()))?;
    let ticker = row.get("ticker");
    Some(EarningsEvent {
        symbol: text(ticker.and_then(|ticker| ticker.get("symbol"))).unwrap_or_default(),
        fiscal_year: integer(row.get("year"))? as i32,
        fiscal_quarter: integer(row.get("quarter"))? as i32,
        release_date,
        release_at,
        actual_eps: number(row.get("eps")),
        estimated_eps: number(row.get("epsEstimate")),
        actual_revenue: number(row.get("revenue")),
        estimated_revenue: number(row.get("revenueEstimate")),
        estimate_date: date(row.get("epsEstimateDate")),
        upcoming: integer(row.get("isUpcoming")).is_some_and(|value| value == 1),
        time_period: integer(row.get("timePeriod")).and_then(|value| u8::try_from(value).ok()),
    })
}
