//! The earnings row shared by the single-ticker and U.S.-wide routes.
//!
//! Both endpoints answer with the same row shape, so the event is parsed once
//! here and each caller only differs in how it identifies the listing.

use crate::types::{date, integer, number, text, timestamp};
use crate::{EarningsEvent, Error, Result};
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

/// One calendar page: the events it held and the rows it returned.
pub(crate) type Page = (Vec<(Option<u64>, EarningsEvent)>, usize);

/// Parse one calendar page, keeping the provider's row count.
///
/// The raw count and the parsed count differ when a row cannot be read, and a
/// pager follows the raw one: a page with one unreadable row is full, not short.
pub(crate) fn parse_page(body: &[u8]) -> Result<Page> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("earnings response is not a list".to_string()))?;
    let raw = rows.len();
    let entries = rows
        .iter()
        .filter_map(|row| {
            let ticker_id = integer(row.get("ticker").and_then(|ticker| ticker.get("tickerId")))
                .and_then(|value| u64::try_from(value).ok());
            Some((ticker_id, parse_row(row)?))
        })
        .collect::<Vec<_>>();
    Ok((entries, raw))
}

/// Parse one listing's page into its own events.
pub(crate) fn parse_earnings(
    body: &[u8],
    symbol: &str,
    ticker_id: u64,
) -> Result<Vec<EarningsEvent>> {
    let mut events = parse_page(body)?
        .0
        .into_iter()
        // The route answers for the listings it was given, but only the row for
        // the requested listing describes this series. Another venue can share
        // the symbol and must not be attributed to it.
        .filter(|(row_ticker, _)| row_ticker.is_none_or(|row_ticker| row_ticker == ticker_id))
        .map(|(_, mut event)| {
            if event.symbol.is_empty() {
                event.symbol = symbol.to_string();
            }
            event
        })
        .collect::<Vec<_>>();
    events.sort_by_key(|event| (event.release_date, event.release_at));
    events.dedup_by(|left, right| {
        left.fiscal_year == right.fiscal_year && left.fiscal_quarter == right.fiscal_quarter
    });
    Ok(events)
}
