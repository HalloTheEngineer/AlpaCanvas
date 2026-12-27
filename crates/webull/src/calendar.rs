//! The U.S.-wide earnings calendar: one date window, every listing.
//!
//! The guest route answers without ticker ids, so this is the only Webull call
//! that returns listings the user does not follow. Coverage is stated rather
//! than assumed: the read ends on a raw empty page, and any other end — a page
//! cap, a repeated page, a page that failed, or a page whose rows could not be
//! read — is named instead of being presented as a complete window. Page size
//! alone proves nothing here: the route has no `hasMore` flag and echoes more
//! rows than it was asked for.
//!
//! The paging loop is shared with the split calendar, because both routes page
//! the same way and must report the same facts about how far a read got.

use crate::{
    client::{base, WebullClient, EARNINGS, EARNINGS_TTL, PAGE_SIZE, REGION_US},
    types::{date, integer, text},
    EarningsEvent, Error, Instrument, Result,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, hash::Hash, time::Duration};

/// Pages of about 100 rows. The widest window offered reads in about 11 pages,
/// so the cap leaves room for growth while still bounding a read.
pub const CALENDAR_MAX_PAGES: u32 = 60;

/// One U.S. earnings event with the exact listing it belongs to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub ticker_id: u64,
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    /// End of the provider's estimated window. Equal to
    /// `event.release_date` when the provider gave a single day.
    pub report_end: Option<NaiveDate>,
    pub event: EarningsEvent,
}

impl CalendarEvent {
    /// The listing the row names, so a click opens that exact listing.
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

    /// The fiscal quarter, labelled the same way the watchlist labels it.
    pub fn label(&self) -> String {
        format!(
            "FY{} Q{}",
            self.event.fiscal_year, self.event.fiscal_quarter
        )
    }

    /// True when the provider gave a window rather than one day, so the date is
    /// an estimate and not a confirmed report date.
    pub fn tentative(&self) -> bool {
        self.report_end
            .is_some_and(|end| end != self.event.release_date)
    }

    /// The date as a viewer reads it: one day, or the provider's window.
    pub fn date_label(&self) -> String {
        match self.report_end {
            Some(end) if self.tentative() => format!(
                "~{} – {}",
                self.event.release_date.format("%d %b"),
                end.format("%d %b")
            ),
            _ => self.event.release_date.format("%a %d %b").to_string(),
        }
    }
}

/// Why paging stopped. Only `EmptyPage` means the provider's answer was read to
/// its end; every other reason leaves the window shorter than it could be.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum CalendarStop {
    /// A page came back with no rows, which is the only natural end.
    #[default]
    EmptyPage,
    /// A page repeated rows already held, as a clamped offset would.
    RepeatedPage,
    /// The route's page cap was reached with more rows still to read.
    PageCap(u32),
    /// A page after the first failed; what was already read is kept.
    PageError(String),
    /// A page answered with rows, and none of them could be read. That is not
    /// an end of the feed, so it is never treated as one.
    UnreadablePage(usize),
}

impl CalendarStop {
    pub fn complete(&self) -> bool {
        matches!(self, Self::EmptyPage)
    }

    /// What a reader is told when the window is short.
    pub fn label(&self) -> String {
        match self {
            Self::EmptyPage => "read to its end".to_string(),
            Self::RepeatedPage => "the provider repeated a page".to_string(),
            Self::PageCap(cap) => format!("stopped at the {cap}-page cap"),
            Self::PageError(error) => format!("a later page failed: {error}"),
            Self::UnreadablePage(rows) => {
                format!("a page held {rows} rows that could not be read")
            }
        }
    }
}

/// One page as the provider sent it: the rows that parsed, and how many rows
/// the answer held. A page with rows and no parsed items is not an empty page.
pub(crate) struct PageRead<T> {
    pub items: Vec<T>,
    pub raw: usize,
}

/// What a paged read produced, whatever the rows were.
pub(crate) struct Paged<T> {
    pub items: Vec<T>,
    pub fetched_at: DateTime<Utc>,
    pub pages: usize,
    pub stopped: CalendarStop,
    /// Rows the provider sent that a caller cannot use, such as a listing row
    /// without a ticker id.
    pub skipped: usize,
}

/// Where a paged read goes and how long its pages stay fresh.
pub(crate) struct PageRoute<'a> {
    pub prefix: &'a str,
    pub route: &'a str,
    pub ttl: Duration,
    /// How many pages this read may ask for. A route with a larger stream, such
    /// as one day of dividends, needs a budget of its own.
    pub max_pages: u32,
}

/// Page a guest calendar route until it answers with no rows.
///
/// The loop stops early on a repeated page, keeps the rows already read when a
/// later page fails, and never mistakes a page it cannot parse for the end of
/// the feed. Deduplication is by `key`, so an overlapping page is harmless.
pub(crate) async fn read_pages<T, K>(
    client: &WebullClient,
    page_route: PageRoute<'_>,
    start: NaiveDate,
    end: NaiveDate,
    payload: impl Fn(u32) -> Value,
    parse: impl Fn(&[u8]) -> Result<PageRead<T>>,
    key: impl Fn(&T) -> K,
) -> Result<Paged<T>>
where
    K: Hash + Eq,
{
    let PageRoute {
        prefix,
        route,
        ttl,
        max_pages,
    } = page_route;
    let base = base();
    let mut paged = Paged {
        items: Vec::new(),
        fetched_at: Utc::now(),
        pages: 0,
        stopped: CalendarStop::EmptyPage,
        skipped: 0,
    };
    let mut seen: HashSet<K> = HashSet::new();
    for page in 1..=max_pages {
        // Counted before the request, so a page that fails is still reported as
        // a page that was asked for.
        paged.pages = page as usize;
        let fetched = match client
            .cached(
                &format!("{prefix}-{start}-{end}-p{page}.json"),
                ttl,
                &format!("{base}{route}"),
                Some(&payload(page)),
            )
            .await
        {
            Ok(fetched) => fetched,
            // Past the first page the window is still usable: keep it and say
            // which page is missing.
            Err(error) if page > 1 => {
                paged.stopped = CalendarStop::PageError(error.to_string());
                break;
            }
            Err(error) => return Err(error),
        };
        paged.fetched_at = paged.fetched_at.min(fetched.fetched_at);
        let read = match parse(&fetched.body) {
            Ok(read) => read,
            Err(error) if page > 1 => {
                paged.stopped = CalendarStop::PageError(error.to_string());
                break;
            }
            Err(error) => return Err(error),
        };
        if read.raw == 0 {
            paged.stopped = CalendarStop::EmptyPage;
            break;
        }
        if read.items.is_empty() {
            // Rows came back and none could be read. The feed has not ended;
            // this page simply cannot be used. Its rows count as skipped, so
            // the unreadable total does not depend on which page it was.
            paged.skipped += read.raw;
            paged.stopped = CalendarStop::UnreadablePage(read.raw);
            break;
        }
        paged.skipped += read.raw - read.items.len();
        let mut added = 0;
        for item in read.items {
            if seen.insert(key(&item)) {
                paged.items.push(item);
                added += 1;
            }
        }
        if added == 0 {
            // The provider clamped the offset and repeated what was already read.
            paged.stopped = CalendarStop::RepeatedPage;
            break;
        }
        if page == max_pages {
            paged.stopped = CalendarStop::PageCap(max_pages);
        }
    }
    Ok(paged)
}

/// A whole date window, in date order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalendarWindow {
    pub events: Vec<CalendarEvent>,
    /// The oldest observation behind the window, so a cache hit is not reported
    /// as a fresh read.
    pub fetched_at: DateTime<Utc>,
    /// Requests made, including the empty page that ended the read.
    pub pages: usize,
    pub stopped: CalendarStop,
    /// Rows the provider sent that could not be attributed to a listing.
    pub skipped: usize,
}

impl CalendarWindow {
    pub fn complete(&self) -> bool {
        self.stopped.complete()
    }
}

/// Parse one U.S.-wide page. The route nests the listing under `ticker`, and a
/// row without one cannot be attributed, so it is counted as skipped rather
/// than dropped silently.
pub(crate) fn parse_calendar_rows(body: &[u8]) -> Result<PageRead<CalendarEvent>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("earnings response is not a list".to_string()))?;
    let items = rows
        .iter()
        .filter_map(|row| {
            let ticker = row.get("ticker")?;
            let ticker_id =
                integer(ticker.get("tickerId")).and_then(|value| u64::try_from(value).ok())?;
            Some(CalendarEvent {
                ticker_id,
                symbol: text(ticker.get("symbol")).unwrap_or_default(),
                name: text(ticker.get("name")).unwrap_or_default(),
                exchange: text(ticker.get("disExchangeCode"))
                    .or_else(|| text(ticker.get("exchangeCode")))
                    .unwrap_or_default(),
                report_end: date(row.get("endDate")),
                event: crate::earnings::parse_row(row)?,
            })
        })
        .collect();
    Ok(PageRead {
        items,
        raw: rows.len(),
    })
}

impl WebullClient {
    /// Every U.S. earnings event scheduled or reported inside the window.
    ///
    /// Deduplication is by listing and fiscal quarter, which is what makes a
    /// page overlap harmless. The provider returns newest first and has no
    /// `hasMore` flag, so paging continues until a page returns no rows.
    pub async fn earnings_calendar(
        &self,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<CalendarWindow> {
        if end < start {
            return Err(Error::Data("earnings window is reversed".to_string()));
        }
        let paged = read_pages(
            self,
            PageRoute {
                prefix: "earnings-us",
                route: EARNINGS,
                ttl: EARNINGS_TTL,
                max_pages: CALENDAR_MAX_PAGES,
            },
            start,
            end,
            |page| {
                json!({
                    "regionIds": [REGION_US],
                    "startDate": start.to_string(),
                    "endDate": end.to_string(),
                    "sortType": 1,
                    "pageIndex": page,
                    "pageSize": PAGE_SIZE,
                    "timePeriods": [1, 2, 3, 4],
                })
            },
            parse_calendar_rows,
            |row: &CalendarEvent| {
                (
                    row.ticker_id,
                    row.event.fiscal_year,
                    row.event.fiscal_quarter,
                )
            },
        )
        .await?;
        Ok(CalendarWindow {
            events: finish(paged.items),
            fetched_at: paged.fetched_at,
            pages: paged.pages,
            stopped: paged.stopped,
            skipped: paged.skipped,
        })
    }
}

/// Put the events in date order before a window is handed to a caller.
fn finish(mut events: Vec<CalendarEvent>) -> Vec<CalendarEvent> {
    events.sort_by(|left, right| {
        left.event
            .release_date
            .cmp(&right.event.release_date)
            .then_with(|| left.symbol.cmp(&right.symbol))
            .then_with(|| left.ticker_id.cmp(&right.ticker_id))
    });
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, symbol: &str, date: &str, year: i32, quarter: i32) -> Value {
        json!({
            "earningsReleaseId": id,
            "quoteId": id,
            "startDate": date,
            "endDate": date,
            "year": year,
            "quarter": quarter,
            "isUpcoming": 1,
            "ticker": {
                "tickerId": id,
                "symbol": symbol,
                "name": "Example Inc",
                "disExchangeCode": "NASDAQ"
            }
        })
    }

    #[test]
    fn a_page_keeps_the_exact_listing_and_skips_rows_without_one() {
        let body = json!([
            row(913_256_135, "AAPL", "2027-01-27", 2027, 1),
            {"startDate": "2027-01-28", "year": 2027, "quarter": 1}
        ])
        .to_string()
        .into_bytes();
        let read = parse_calendar_rows(&body).unwrap();
        assert_eq!(read.raw, 2);
        assert_eq!(read.items.len(), 1);
        let row = &read.items[0];
        assert_eq!(row.ticker_id, 913_256_135);
        assert_eq!(row.exchange, "NASDAQ");
        assert_eq!(row.label(), "FY2027 Q1");
        assert_eq!(row.instrument().symbol, "AAPL");
        // A one-day row is not tentative.
        assert!(!row.tentative());
        assert_eq!(row.date_label(), "Wed 27 Jan");
    }

    #[test]
    fn share_class_symbols_stay_chartable() {
        let body = json!([row(916_040_668, "BRK B", "2027-02-01", 2026, 4)])
            .to_string()
            .into_bytes();
        let rows = parse_calendar_rows(&body).unwrap().items;
        assert_eq!(rows[0].instrument().symbol, "BRK.B");
    }

    #[test]
    fn a_page_of_rows_that_cannot_be_read_is_not_an_end() {
        // Two rows, neither attributable to a listing.
        let body = json!([
            {"startDate": "2027-01-27", "year": 2027, "quarter": 1},
            {"startDate": "2027-01-28", "year": 2027, "quarter": 1}
        ])
        .to_string()
        .into_bytes();
        let read = parse_calendar_rows(&body).unwrap();
        assert_eq!(read.raw, 2);
        assert!(read.items.is_empty());
        // The loop treats that as an unreadable page, with the count kept.
        let stop = CalendarStop::UnreadablePage(read.raw);
        assert!(!stop.complete());
        assert!(stop.label().contains("2 rows"));
    }

    #[test]
    fn a_provider_window_reads_as_a_tentative_range() {
        let body = json!([{
            "startDate": "2027-01-08",
            "endDate": "2027-01-14",
            "year": 2026,
            "quarter": 4,
            "ticker": {"tickerId": 913_256_135, "symbol": "AAPL", "disExchangeCode": "NASDAQ"}
        }])
        .to_string()
        .into_bytes();
        let rows = parse_calendar_rows(&body).unwrap().items;
        assert!(rows[0].tentative());
        assert_eq!(rows[0].date_label(), "~08 Jan – 14 Jan");
    }

    #[test]
    fn only_an_empty_page_means_the_window_is_complete() {
        let assert_complete = |stop: CalendarStop, complete: bool| {
            let window = CalendarWindow {
                stopped: stop,
                ..CalendarWindow::default()
            };
            assert_eq!(window.complete(), complete);
        };
        assert_complete(CalendarStop::EmptyPage, true);
        // A short page proves nothing: the route echoes more rows than asked.
        assert_complete(CalendarStop::RepeatedPage, false);
        assert_complete(CalendarStop::PageCap(60), false);
        assert_complete(CalendarStop::PageError("HTTP 500".to_string()), false);
        assert!(CalendarStop::PageCap(12).label().contains("12-page cap"));
        assert!(CalendarStop::PageError("HTTP 500".to_string())
            .label()
            .contains("HTTP 500"));
    }
}
