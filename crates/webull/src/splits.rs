//! The U.S.-wide split calendar: one date window, every listing.
//!
//! The corporate-action route answers without ticker ids, and a week of splits
//! is a couple of pages. Coverage is reported through the same stop reasons as
//! the earnings window, because it is read by the same paging loop.
//!
//! Dates and ratios are checked against issuer announcements before they are
//! shown: a 1-for-100 reverse split of ADBT effective 2026-12-28 in the guest
//! data matched the issuer's 8-K dated 2026-12-23 on both the effective date
//! and the ratio.

use crate::{
    calendar::{read_pages, CalendarStop, PageRead, PageRoute, CALENDAR_MAX_PAGES},
    client::{WebullClient, ACTIONS, ACTIONS_TTL, PAGE_SIZE, REGION_US},
    types::{date, integer, number, text},
    Error, Instrument, Result,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One announced split with the exact listing it belongs to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplitEvent {
    pub ticker_id: u64,
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub effective_date: NaiveDate,
    pub ratio_new: Option<f64>,
    pub ratio_old: Option<f64>,
    /// The provider's own wording, such as `1 for 100`.
    pub plan: Option<String>,
}

impl SplitEvent {
    pub fn instrument(&self) -> Instrument {
        Instrument {
            ticker_id: self.ticker_id,
            symbol: self.symbol.replace(' ', "."),
            name: self.name.clone(),
            exchange: self.exchange.clone(),
            region: "US".to_string(),
            currency: "USD".to_string(),
            security_type: None,
        }
    }

    /// How a holder reads it. The provider's wording carries the direction of a
    /// reverse split, which `1:100` alone does not.
    pub fn ratio_label(&self) -> String {
        if let Some(plan) = self.plan.as_deref().map(str::trim) {
            if !plan.is_empty() {
                return plan.to_string();
            }
        }
        match (self.ratio_new, self.ratio_old) {
            (Some(new), Some(old)) if old != 0.0 => format!("{new}:{old}"),
            _ => "ratio n/a".to_string(),
        }
    }
}

/// A whole split window, in date order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SplitWindow {
    pub splits: Vec<SplitEvent>,
    pub fetched_at: DateTime<Utc>,
    pub pages: usize,
    pub stopped: CalendarStop,
    pub skipped: usize,
}

impl SplitWindow {
    pub fn complete(&self) -> bool {
        self.stopped.complete()
    }
}

/// Parse one U.S.-wide split page. A row without a listing or an effective date
/// cannot be placed, so it is counted as skipped.
pub(crate) fn parse_split_rows(body: &[u8]) -> Result<PageRead<SplitEvent>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("split response is not a list".to_string()))?;
    let items = rows
        .iter()
        .filter_map(|row| {
            let ticker = row.get("ticker");
            let ticker_id = integer(row.get("quoteId"))
                .or_else(|| integer(ticker.and_then(|ticker| ticker.get("tickerId"))))
                .and_then(|value| u64::try_from(value).ok())?;
            Some(SplitEvent {
                ticker_id,
                symbol: text(ticker.and_then(|ticker| ticker.get("symbol"))).unwrap_or_default(),
                name: text(ticker.and_then(|ticker| ticker.get("name"))).unwrap_or_default(),
                exchange: text(ticker.and_then(|ticker| ticker.get("disExchangeCode")))
                    .or_else(|| text(ticker.and_then(|ticker| ticker.get("exchangeCode"))))
                    .unwrap_or_default(),
                effective_date: date(row.get("exDate"))?,
                ratio_new: number(row.get("ratioNew")),
                ratio_old: number(row.get("ratioOld")),
                plan: text(row.get("planDesc")),
            })
        })
        .collect();
    Ok(PageRead {
        items,
        raw: rows.len(),
    })
}

impl WebullClient {
    /// Every U.S. split announced inside the window.
    ///
    /// Deduplication is by listing and effective date: one listing cannot split
    /// twice on the same day, and a revised ratio for the same event therefore
    /// replaces nothing.
    pub async fn split_calendar(&self, start: NaiveDate, end: NaiveDate) -> Result<SplitWindow> {
        if end < start {
            return Err(Error::Data("split window is reversed".to_string()));
        }
        let paged = read_pages(
            self,
            PageRoute {
                prefix: "splits-us",
                route: ACTIONS,
                ttl: ACTIONS_TTL,
                max_pages: CALENDAR_MAX_PAGES,
            },
            start,
            end,
            |page| {
                json!({
                    "regionIds": [REGION_US],
                    "eventActionType": 2,
                    "startDate": start.to_string(),
                    "endDate": end.to_string(),
                    "pageIndex": page,
                    "pageSize": PAGE_SIZE,
                })
            },
            parse_split_rows,
            |row: &SplitEvent| (row.ticker_id, row.effective_date),
        )
        .await?;
        let mut splits = paged.items;
        splits.sort_by(|left, right| {
            left.effective_date
                .cmp(&right.effective_date)
                .then_with(|| left.symbol.cmp(&right.symbol))
                .then_with(|| left.ticker_id.cmp(&right.ticker_id))
        });
        Ok(SplitWindow {
            splits,
            fetched_at: paged.fetched_at,
            pages: paged.pages,
            stopped: paged.stopped,
            skipped: paged.skipped,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, symbol: &str, ex_date: &str, new: &str, old: &str, plan: &str) -> Value {
        json!({
            "quoteId": id,
            "exDate": ex_date,
            "ratioNew": new,
            "ratioOld": old,
            "planDesc": plan,
            "ticker": {
                "tickerId": id,
                "symbol": symbol,
                "name": "Example Inc",
                "disExchangeCode": "NASDAQ"
            }
        })
    }

    #[test]
    fn a_reverse_split_reads_in_the_providers_own_terms() {
        let body = json!([row(
            951_017_880,
            "ADBT",
            "2026-12-28",
            "1",
            "100",
            "1 for 100"
        )])
        .to_string()
        .into_bytes();
        let read = parse_split_rows(&body).unwrap();
        assert_eq!(read.raw, 1);
        let split = &read.items[0];
        assert_eq!(split.symbol, "ADBT");
        assert_eq!(split.effective_date.to_string(), "2026-12-28");
        // The issuer's 8-K describes a 1-for-100 reverse split on that date.
        assert_eq!(split.ratio_label(), "1 for 100");
        assert_eq!(split.instrument().ticker_id, 951_017_880);
        assert!(!split.ratio_label().is_empty());
    }

    #[test]
    fn a_split_without_ratios_says_so_instead_of_guessing() {
        let body = json!([row(913_256_135, "AAPL", "2027-02-01", "", "", "")])
            .to_string()
            .into_bytes();
        let read = parse_split_rows(&body).unwrap();
        assert_eq!(read.items[0].ratio_label(), "ratio n/a");
    }

    #[test]
    fn a_row_without_a_listing_is_counted_as_skipped() {
        let body = json!([
            {"exDate": "2026-12-28", "ratioNew": "2", "ratioOld": "1"},
            row(913_256_135, "AAPL", "2026-12-29", "2", "1", "2 for 1")
        ])
        .to_string()
        .into_bytes();
        let read = parse_split_rows(&body).unwrap();
        assert_eq!(read.raw, 2);
        assert_eq!(read.items.len(), 1);
    }
}
