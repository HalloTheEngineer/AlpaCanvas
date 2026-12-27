//! The U.S.-wide dividend calendar for one ex-date.
//!
//! One day is a large stream — 304 unique dividends on 2026-12-28 over five
//! requests — so this view reads a single exchange-local date with a page budget
//! of its own, and says so when that budget ends the read. Deduplication is by
//! the provider's `dividendId`, so two distributions for the same listing on the
//! same day stay distinct.
//!
//! The first rows were checked against the issuers: MU's $0.15 ex 2026-12-28
//! payable 2027-01-13, and GE's $0.47 ex 2026-12-28 payable 2027-01-25, both
//! match the companies' own declarations. Weekends return no rows and the next
//! trading day returns its own.

use crate::{
    calendar::{read_pages, CalendarStop, PageRead, PageRoute},
    client::{WebullClient, ACTIONS, ACTIONS_TTL, PAGE_SIZE, REGION_US},
    types::{date, integer, number, text},
    Error, Instrument, Result,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Pages one ex-date may read. The measured day needed five; the rest is room
/// for growth, and a read that reaches it is reported as capped.
pub const DIVIDEND_MAX_PAGES: u32 = 12;

/// One cash distribution with the exact listing it belongs to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DividendEvent {
    pub ticker_id: u64,
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    /// The provider's own id for this distribution. Two distributions for one
    /// listing are two rows, not one.
    pub id: String,
    pub ex_date: NaiveDate,
    pub pay_date: Option<NaiveDate>,
    pub amount: Option<f64>,
    pub currency: Option<String>,
    pub plan: Option<String>,
}

impl DividendEvent {
    pub fn instrument(&self) -> Instrument {
        Instrument {
            ticker_id: self.ticker_id,
            symbol: self.symbol.replace(' ', "."),
            name: self.name.clone(),
            exchange: self.exchange.clone(),
            region: "US".to_string(),
            currency: self.currency.clone().unwrap_or_else(|| "USD".to_string()),
            security_type: None,
        }
    }

    /// The cash amount as declared, with the currency it is paid in.
    pub fn amount_label(&self) -> String {
        let amount = match self.amount {
            Some(amount) => trim_amount(amount),
            None => return "amount n/a".to_string(),
        };
        match self.currency.as_deref() {
            Some(currency) => format!("{amount} {currency}"),
            None => amount,
        }
    }

    /// When the cash is paid, if the provider said so.
    pub fn pay_label(&self) -> String {
        self.pay_date.map_or_else(
            || "—".to_string(),
            |date| date.format("%a %d %b").to_string(),
        )
    }
}

/// The amount as declared, without rounding it to a fixed number of places.
///
/// A declared 0.15 reads as 0.15 and a declared 0.1332237 keeps all seven
/// places. Rust's shortest round-trip formatting gives back exactly the
/// decimal that parsed, so rounding here would be the only thing that loses
/// digits the provider sent.
fn trim_amount(amount: f64) -> String {
    format!("{amount}")
}

/// One exchange-local ex-date, in symbol order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DividendWindow {
    pub dividends: Vec<DividendEvent>,
    pub date: NaiveDate,
    pub fetched_at: DateTime<Utc>,
    pub pages: usize,
    pub stopped: CalendarStop,
    pub skipped: usize,
}

impl DividendWindow {
    pub fn complete(&self) -> bool {
        self.stopped.complete()
    }
}

/// Parse one U.S.-wide dividend page. A row without a listing, an ex-date, or a
/// distribution id cannot be placed or deduplicated, so it is counted as
/// skipped instead of being guessed at.
pub(crate) fn parse_dividend_rows(body: &[u8]) -> Result<PageRead<DividendEvent>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("dividend response is not a list".to_string()))?;
    let items = rows
        .iter()
        .filter_map(|row| {
            let ticker = row.get("ticker");
            let ticker_id = integer(row.get("quoteId"))
                .or_else(|| integer(ticker.and_then(|ticker| ticker.get("tickerId"))))
                .and_then(|value| u64::try_from(value).ok())?;
            Some(DividendEvent {
                ticker_id,
                symbol: text(ticker.and_then(|ticker| ticker.get("symbol"))).unwrap_or_default(),
                name: text(ticker.and_then(|ticker| ticker.get("name"))).unwrap_or_default(),
                exchange: text(ticker.and_then(|ticker| ticker.get("disExchangeCode")))
                    .or_else(|| text(ticker.and_then(|ticker| ticker.get("exchangeCode"))))
                    .unwrap_or_default(),
                id: text(row.get("dividendId"))?,
                ex_date: date(row.get("exDate"))?,
                pay_date: date(row.get("payDate")),
                amount: number(row.get("dividendAmount")),
                currency: text(ticker.and_then(|ticker| ticker.get("currencyCode"))),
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
    /// Every U.S. dividend going ex on one exchange-local date.
    pub async fn dividend_calendar(&self, date: NaiveDate) -> Result<DividendWindow> {
        let paged = read_pages(
            self,
            PageRoute {
                prefix: "dividends-us",
                route: ACTIONS,
                ttl: ACTIONS_TTL,
                max_pages: DIVIDEND_MAX_PAGES,
            },
            date,
            date,
            |page| {
                json!({
                    "regionIds": [REGION_US],
                    "eventActionType": 1,
                    "startDate": date.to_string(),
                    "endDate": date.to_string(),
                    "pageIndex": page,
                    "pageSize": PAGE_SIZE,
                })
            },
            parse_dividend_rows,
            |row: &DividendEvent| row.id.clone(),
        )
        .await?;
        let mut dividends = paged.items;
        dividends.sort_by(|left, right| {
            left.symbol
                .cmp(&right.symbol)
                .then_with(|| left.ticker_id.cmp(&right.ticker_id))
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(DividendWindow {
            dividends,
            date,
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

    fn row(id: &str, symbol: &str, ex: &str, amount: &str, pay: &str) -> Value {
        json!({
            "quoteId": 913_256_135,
            "dividendId": id,
            "exDate": ex,
            "payDate": pay,
            "dividendAmount": amount,
            "planDesc": format!("Dividend USD {amount}"),
            "ticker": {
                "tickerId": 913_256_135,
                "symbol": symbol,
                "name": "Example Inc",
                "disExchangeCode": "NASDAQ",
                "currencyCode": "USD"
            }
        })
    }

    #[test]
    fn an_amount_keeps_its_declared_precision() {
        let body = json!([
            row("1", "MU", "2026-12-28", "0.15", "2027-01-13"),
            row("2", "SATA", "2026-12-28", "0.0502", "2026-12-29")
        ])
        .to_string()
        .into_bytes();
        let read = parse_dividend_rows(&body).unwrap();
        assert_eq!(read.raw, 2);
        assert_eq!(read.items[0].amount_label(), "0.15 USD");
        assert_eq!(read.items[1].amount_label(), "0.0502 USD");
        assert_eq!(read.items[0].pay_label(), "Wed 13 Jan");
        assert_eq!(read.items[0].id, "1");
    }

    #[test]
    fn two_distributions_for_one_listing_stay_distinct() {
        let body = json!([
            row("1", "GE", "2026-12-28", "0.47", "2027-01-25"),
            row("2", "GE", "2026-12-28", "0.10", "2027-01-25")
        ])
        .to_string()
        .into_bytes();
        let read = parse_dividend_rows(&body).unwrap();
        assert_eq!(read.items.len(), 2);
        assert_ne!(read.items[0].id, read.items[1].id);
    }

    #[test]
    fn a_row_without_an_id_is_counted_as_skipped() {
        let body = json!([
            {"quoteId": 913_256_135, "exDate": "2026-12-28", "dividendAmount": "0.5"},
            row("9", "MU", "2026-12-28", "0.15", "2027-01-13")
        ])
        .to_string()
        .into_bytes();
        let read = parse_dividend_rows(&body).unwrap();
        assert_eq!(read.raw, 2);
        assert_eq!(read.items.len(), 1);
    }

    #[test]
    fn a_long_amount_keeps_every_declared_place() {
        // 2026-12-28's AAAB really is declared with seven places. Rounding to
        // four would have shown 0.1332 for a distribution declared 0.1332237.
        let body = json!([row("4", "AAAB", "2026-12-28", "0.1332237", "2026-12-29")])
            .to_string()
            .into_bytes();
        let read = parse_dividend_rows(&body).unwrap();
        assert_eq!(read.items[0].amount_label(), "0.1332237 USD");
        assert!((read.items[0].amount.unwrap() - 0.133_223_7).abs() < f64::EPSILON);
    }

    #[test]
    fn a_whole_amount_does_not_grow_a_decimal_tail() {
        let body = json!([row("5", "XYZ", "2026-12-28", "1.0", "2027-01-02")])
            .to_string()
            .into_bytes();
        let read = parse_dividend_rows(&body).unwrap();
        assert_eq!(read.items[0].amount_label(), "1 USD");
    }

    #[test]
    fn a_distribution_without_an_amount_says_so() {
        let body = json!([row("3", "XYZ", "2026-12-28", "", "2027-01-02")])
            .to_string()
            .into_bytes();
        let read = parse_dividend_rows(&body).unwrap();
        assert_eq!(read.items[0].amount_label(), "amount n/a");
    }
}
