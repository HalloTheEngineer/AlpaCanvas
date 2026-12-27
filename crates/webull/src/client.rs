//! Anonymous guest client for Webull's public quote and earnings endpoints.
//!
//! These are the endpoints the public website calls. They return U.S. market
//! data without an account, API key, or market-data subscription. They are not
//! a documented API, so failures degrade to explicit warnings.

use crate::{
    cache::{fresh, save, stale},
    error::{Error, Result},
    types::{
        integer, number, text, timestamp, ActionKind, CorporateAction, EarningsEvent, HistoryBatch,
        HistoryInterval, Instrument, Quote, QuoteBatch,
    },
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use url::form_urlencoded;

pub(crate) const BASE: &str = "https://quotes-gw.webullfintech.com";

/// The guest API origin. `ALPA_WEBULL_BASE` points the client at a local
/// fixture server for offline tests; without it the public guest host is used.
/// The override never carries credentials, because these routes take none.
pub(crate) fn base() -> &'static str {
    static OVERRIDE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    OVERRIDE
        .get_or_init(|| {
            std::env::var("ALPA_WEBULL_BASE")
                .ok()
                .map(|value| value.trim().trim_end_matches('/').to_string())
                .filter(|value| !value.is_empty())
        })
        .as_deref()
        .unwrap_or(BASE)
}
#[allow(dead_code)]
const SEARCH: &str = "/api/search/pc/tickers";
pub(crate) const EARNINGS: &str = "/api/market/financial/earnings";
pub(crate) const ACTIONS: &str = "/api/market/financial/dividend-split";
const QUOTE: &str = "/api/bgw/quote/realtime";
const CHARTS: &str = "/api/quote/charts/query";
/// Guest daily and weekly history is stable within a few minutes.
const HISTORY_TTL: Duration = Duration::from_secs(5 * 60);
const QUOTE_SOURCE: &str = "Webull guest realtime snapshot";
/// Ticker ids per quote request, matching the earnings batch size.
const QUOTE_BATCH: usize = 25;
const SEARCH_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub(crate) const EARNINGS_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// Announced dividends and splits change rarely; the calendar is cached longer
/// than earnings.
pub(crate) const ACTIONS_TTL: Duration = Duration::from_secs(12 * 60 * 60);
const MAX_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const REGION_US: u64 = 6;
/// Tickers per batched earnings request. The endpoint filters by ticker but
/// still pages its full calendar response, so smaller chunks keep the number
/// of pages bounded for a whole watchlist.
const BATCH_TICKERS: usize = 25;
pub(crate) const PAGE_SIZE: u32 = 100;
const MAX_PAGES: u32 = 6;

/// How a bare symbol mapped to listings. Ambiguity is reported rather than
/// guessed so a chart, quote, or reminder cannot silently use the wrong one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Resolution {
    pub symbol: String,
    /// Set only when the symbol maps to one listing or one clear preference.
    pub instrument: Option<Instrument>,
    /// Every exact-symbol match, best first. Non-empty with no instrument means
    /// the symbol is ambiguous across equally preferred listings.
    #[serde(default)]
    pub candidates: Vec<Instrument>,
}

impl Resolution {
    pub fn is_ambiguous(&self) -> bool {
        self.instrument.is_none() && !self.candidates.is_empty()
    }

    pub fn is_missing(&self) -> bool {
        self.candidates.is_empty()
    }
}

pub struct WebullClient {
    http: reqwest::Client,
    cache: PathBuf,
    interval: Duration,
    next: Mutex<Instant>,
}

impl WebullClient {
    pub fn discover() -> Self {
        let cache = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("alpacanvas")
            .join("webull");
        Self::new(cache)
    }

    pub fn new(cache_root: impl Into<PathBuf>) -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent(concat!(
                    "AlpaCanvas/",
                    env!("CARGO_PKG_VERSION"),
                    " (Webull guest research)"
                ))
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            cache: cache_root.into(),
            interval: Duration::from_millis(150),
            next: Mutex::new(Instant::now()),
        }
    }

    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// Resolve a symbol, preferring an exact U.S. listing.
    ///
    /// This stays lenient because the earnings calendar needs one ticker id for
    /// a bare symbol. Callers that show or store a listing should use
    /// resolution, which reports ambiguous matches instead of guessing.
    pub async fn lookup(&self, symbol: &str) -> Result<Option<Instrument>> {
        let resolution = self.resolution(symbol).await?;
        Ok(resolution
            .instrument
            .or_else(|| resolution.candidates.into_iter().next()))
    }

    /// Every exact-symbol match, best first, with ambiguity reported.
    pub async fn resolution(&self, symbol: &str) -> Result<Resolution> {
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() {
            return Err(Error::Data("symbol is empty".to_string()));
        }
        let rows = self.search(&symbol).await?;
        let resolution = resolve_rows(symbol.clone(), rows);
        if !resolution.is_missing() {
            return Ok(resolution);
        }
        // Webull indexes share classes with a space ("BRK B"), so a dotted or
        // dashed symbol needs one more query before it counts as missing.
        let spaced = normalize_symbol(&symbol);
        if spaced == symbol {
            return Ok(resolution);
        }
        let rows = self.search(&spaced).await?;
        Ok(resolve_rows(symbol, rows))
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Instrument>> {
        let base = base();
        let keyword = query.trim();
        if keyword.is_empty() {
            return Ok(Vec::new());
        }
        let encoded = form_urlencoded::byte_serialize(keyword.as_bytes()).collect::<String>();
        let url = format!("{base}{SEARCH}?brokerId=8&keyword={encoded}&pageIndex=1&pageSize=20");
        let name = format!("search-{:x}.json", digest(keyword));
        let (rows, _) = self
            .cached_parsed(&name, SEARCH_TTL, &url, None, parse_search)
            .await?;
        Ok(rows)
    }

    /// One snapshot per listing. Rows the provider omits are reported in
    /// missing rather than filled with a stale or sibling price.
    pub async fn quotes(&self, instruments: &[Instrument]) -> Result<QuoteBatch> {
        let base = base();
        let mut unique = BTreeMap::new();
        for instrument in instruments {
            unique.entry(instrument.ticker_id).or_insert(instrument);
        }
        let ids = unique.keys().copied().collect::<Vec<_>>();
        let mut quotes = Vec::new();
        for chunk in ids.chunks(QUOTE_BATCH) {
            let joined = chunk
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let url = format!("{base}{QUOTE}?ids={joined}&includeQuote=1&includeSecu=1");
            let body = self.send(&url, None).await?;
            quotes.extend(parse_quotes(&body, chunk)?);
        }
        // The quote row omits a few identity fields that the search row had;
        // fill them from the resolved listing rather than leaving them blank.
        for quote in &mut quotes {
            let Some(instrument) = unique.get(&quote.ticker_id) else {
                continue;
            };
            if quote.symbol.is_empty() {
                quote.symbol = instrument.symbol.clone();
            }
            if quote.name.is_empty() {
                quote.name = instrument.name.clone();
            }
            if quote.currency.is_empty() {
                quote.currency = instrument.currency.clone();
            }
            if quote.exchange == "Unknown" {
                quote.exchange = instrument.exchange.clone();
            }
            if quote.security_type.is_none() {
                quote.security_type = instrument.security_type.clone();
            }
        }
        quotes.sort_by_key(|quote| quote.ticker_id);
        let answered = quotes
            .iter()
            .map(|quote| quote.ticker_id)
            .collect::<std::collections::HashSet<_>>();
        let missing = ids
            .into_iter()
            .filter(|ticker_id| !answered.contains(ticker_id))
            .collect::<Vec<_>>();
        Ok(QuoteBatch {
            source: QUOTE_SOURCE.to_string(),
            fetched_at: Utc::now(),
            quotes,
            missing,
        })
    }

    /// Verified daily or weekly history for one listing. Intraday intervals are
    /// deliberately absent: the guest route answers them with a single bar.
    pub async fn history(
        &self,
        instrument: &Instrument,
        interval: HistoryInterval,
    ) -> Result<HistoryBatch> {
        let base = base();
        let url = format!(
            "{base}{CHARTS}?tickerIds={}&type={}",
            instrument.ticker_id,
            interval.type_code()
        );
        let name = format!(
            "bars-{}-{}.json",
            instrument.ticker_id,
            interval.type_code()
        );
        let ((bars, timezone, has_more), fetched_at) = self
            .cached_parsed(&name, HISTORY_TTL, &url, None, |body| {
                crate::history::parse_history(body, instrument.ticker_id)
            })
            .await?;
        Ok(HistoryBatch {
            source: interval.source().to_string(),
            fetched_at,
            interval,
            timezone,
            has_more,
            bars,
        })
    }

    /// Earnings history and the next scheduled event for one ticker.
    pub async fn earnings(
        &self,
        instrument: &Instrument,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Vec<EarningsEvent>> {
        let (events, _) = self.earnings_with_fetch(instrument, start, end).await?;
        Ok(events)
    }

    /// Same as earnings, plus when the served body was fetched. A cached body
    /// keeps its original fetch time, so callers can tell a stale schedule from
    /// a freshly requested one.
    pub async fn earnings_with_fetch(
        &self,
        instrument: &Instrument,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<(Vec<EarningsEvent>, DateTime<Utc>)> {
        let base = base();
        if end < start {
            return Err(Error::Data("earnings window is reversed".to_string()));
        }
        let payload = json!({
            "regionIds": [REGION_US],
            "tickerIds": [instrument.ticker_id],
            "startDate": start.to_string(),
            "endDate": end.to_string(),
            "sortType": 1,
            "pageIndex": 1,
            "pageSize": 100,
            "timePeriods": [1, 2, 3, 4],
        });
        let name = format!("earnings-{}-{}-{}.json", instrument.ticker_id, start, end);
        let (events, fetched_at) = self
            .cached_parsed(
                &name,
                EARNINGS_TTL,
                &format!("{base}{EARNINGS}"),
                Some(&payload),
                |body| parse_earnings(body, &instrument.symbol, instrument.ticker_id),
            )
            .await?;
        Ok((events, fetched_at))
    }

    /// Anonymous dividends and splits announced inside a window.
    ///
    /// The guest route answers one action type per request, so a dividend and a
    /// split pass are merged. Every action keeps its own ex-date; the returned
    /// fetch time is the oldest of the served bodies.
    pub async fn corporate_actions_with_fetch(
        &self,
        instrument: &Instrument,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<(Vec<CorporateAction>, DateTime<Utc>)> {
        let (mut grouped, fetched_at) = self
            .corporate_actions_many(
                std::slice::from_ref(instrument),
                start,
                end,
                &[ActionKind::Dividend, ActionKind::Split],
            )
            .await?;
        let actions = grouped.remove(&instrument.ticker_id).unwrap_or_default();
        Ok((actions, fetched_at))
    }

    /// Anonymous corporate actions for several listings at once.
    ///
    /// The guest route answers one action type per request, so `kinds` decides
    /// which passes run; a dividend reminder needs no split pass. Rows are
    /// grouped by ticker id; a listing with no announced action in the window is
    /// simply absent from the map.
    pub async fn corporate_actions_many(
        &self,
        instruments: &[Instrument],
        start: NaiveDate,
        end: NaiveDate,
        kinds: &[ActionKind],
    ) -> Result<(BTreeMap<u64, Vec<CorporateAction>>, DateTime<Utc>)> {
        let base = base();
        if end < start {
            return Err(Error::Data(
                "corporate-action window is reversed".to_string(),
            ));
        }
        let mut unique = BTreeMap::new();
        for instrument in instruments {
            unique.entry(instrument.ticker_id).or_insert(instrument);
        }
        let requested = unique.keys().copied().collect::<Vec<_>>();
        let mut fetched_at = Utc::now();
        let mut grouped: BTreeMap<u64, Vec<CorporateAction>> = BTreeMap::new();
        for chunk in requested.chunks(BATCH_TICKERS) {
            for (kind, action_type) in kinds.iter().map(|kind| match kind {
                ActionKind::Dividend => (ActionKind::Dividend, 1),
                ActionKind::Split => (ActionKind::Split, 2),
            }) {
                let payload = json!({
                    "regionIds": [REGION_US],
                    "tickerIds": chunk,
                    "eventActionType": action_type,
                    "startDate": start.to_string(),
                    "endDate": end.to_string(),
                    "pageIndex": 1,
                    "pageSize": PAGE_SIZE,
                });
                let key = chunk
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                let name = format!(
                    "actions-batch-{:x}-{action_type}-{start}-{end}.json",
                    digest(&key)
                );
                let (rows, served_at) = self
                    .cached_parsed(
                        &name,
                        ACTIONS_TTL,
                        &format!("{base}{ACTIONS}"),
                        Some(&payload),
                        |body| crate::actions::parse_action_rows(body, kind),
                    )
                    .await?;
                fetched_at = fetched_at.min(served_at);
                for mut action in rows {
                    if !requested.contains(&action.ticker_id) {
                        continue;
                    }
                    if action.symbol.is_empty() {
                        if let Some(instrument) = unique.get(&action.ticker_id) {
                            action.symbol = instrument.symbol.clone();
                        }
                    }
                    grouped.entry(action.ticker_id).or_default().push(action);
                }
            }
        }
        for actions in grouped.values_mut() {
            actions.sort_by_key(|action| action.ex_date);
        }
        Ok((grouped, fetched_at))
    }

    /// Next scheduled event and recent quarters for several tickers at once.
    ///
    /// Results are grouped by Webull ticker id. A ticker with no scheduled or
    /// reported quarter in the window is absent from the map rather than an
    /// error, so callers can tell "no event" from "request failed".
    pub async fn earnings_many(
        &self,
        instruments: &[Instrument],
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<(BTreeMap<u64, Vec<EarningsEvent>>, DateTime<Utc>)> {
        let base = base();
        if end < start {
            return Err(Error::Data("earnings window is reversed".to_string()));
        }
        // The oldest page is the honest age of the whole snapshot.
        let mut fetched_at = Utc::now();
        let mut unique = BTreeMap::new();
        for instrument in instruments {
            unique.entry(instrument.ticker_id).or_insert(instrument);
        }
        let mut grouped: BTreeMap<u64, Vec<EarningsEvent>> = BTreeMap::new();
        let ids = unique.keys().copied().collect::<Vec<_>>();
        for chunk in ids.chunks(BATCH_TICKERS) {
            let key = chunk
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",");
            for page in 1..=MAX_PAGES {
                let payload = json!({
                    "regionIds": [REGION_US],
                    "tickerIds": chunk,
                    "startDate": start.to_string(),
                    "endDate": end.to_string(),
                    "sortType": 1,
                    "pageIndex": page,
                    "pageSize": PAGE_SIZE,
                    "timePeriods": [1, 2, 3, 4],
                });
                let name = format!(
                    "earnings-batch-{:x}-{start}-{end}-p{page}.json",
                    digest(&key)
                );
                let (rows, served_at) = self
                    .cached_parsed(
                        &name,
                        EARNINGS_TTL,
                        &format!("{base}{EARNINGS}"),
                        Some(&payload),
                        parse_earnings_entries,
                    )
                    .await?;
                fetched_at = fetched_at.min(served_at);
                let returned = rows.len();
                for (ticker_id, mut event) in rows {
                    let Some(ticker_id) = ticker_id else {
                        continue;
                    };
                    if !chunk.contains(&ticker_id) {
                        continue;
                    }
                    if let Some(instrument) = unique.get(&ticker_id) {
                        if event.symbol.is_empty() {
                            event.symbol = instrument.symbol.clone();
                        }
                    }
                    grouped.entry(ticker_id).or_default().push(event);
                }
                if returned < PAGE_SIZE as usize {
                    break;
                }
            }
        }
        for events in grouped.values_mut() {
            events.sort_by_key(|event| (event.release_date, event.release_at));
            events.dedup_by(|left, right| {
                left.fiscal_year == right.fiscal_year && left.fiscal_quarter == right.fiscal_quarter
            });
        }
        Ok((grouped, fetched_at))
    }

    /// Read one guest body through the cache and parse it before storing it.
    ///
    /// A body is saved only when it parses. An HTTP 200 with an unexpected
    /// shape therefore cannot replace a good entry and keep failing until it
    /// expires, and a cached body that no longer parses is dropped rather than
    /// served.
    pub(crate) async fn cached_parsed<T>(
        &self,
        name: &str,
        ttl: Duration,
        url: &str,
        payload: Option<&Value>,
        parse: impl Fn(&[u8]) -> Result<T>,
    ) -> Result<(T, DateTime<Utc>)> {
        // A fixture origin gets its own entries, so a test run can never leave
        // data behind that a later real read would treat as current.
        let name = &namespaced(name);
        let path = self.cache.join(name);
        if let Some(parsed) = fresh_parsed(&path, ttl, &parse) {
            return Ok(parsed);
        }
        match self.send(url, payload).await {
            Ok(body) => {
                let value = parse(&body)?;
                if let Err(error) = save(&self.cache, name, &body) {
                    tracing::warn!(%error, "Webull cache write failed");
                }
                Ok((value, Utc::now()))
            }
            Err(error) => {
                // An expired body keeps its own timestamp: it is a fallback,
                // not a fresh observation. Only a body that still parses is
                // worth serving, and the provider error is what a caller should
                // see when nothing usable is left.
                let Ok(fetched) = stale(&path) else {
                    return Err(error);
                };
                match parse(&fetched.body) {
                    Ok(value) => Ok((value, fetched.fetched_at)),
                    Err(_) => Err(error),
                }
            }
        }
    }

    async fn send(&self, url: &str, payload: Option<&Value>) -> Result<Vec<u8>> {
        self.wait().await;
        let request = match payload {
            Some(payload) => self
                .http
                .post(url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .body(payload.to_string()),
            None => self.http.get(url).header("Accept", "application/json"),
        };
        let response = request
            .send()
            .await
            .map_err(|error| Error::Http(error.to_string()))?;
        let status = response.status();
        if matches!(status.as_u16(), 401 | 403) {
            return Err(Error::Auth);
        }
        if status.as_u16() == 429 {
            return Err(Error::RateLimit);
        }
        if !status.is_success() {
            return Err(Error::Http(format!("HTTP {}", status.as_u16())));
        }
        if response.content_length().unwrap_or(0) as usize > MAX_BYTES {
            return Err(Error::Data("Webull response is too large".to_string()));
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| Error::Http(error.to_string()))?;
        if body.len() > MAX_BYTES {
            return Err(Error::Data("Webull response is too large".to_string()));
        }
        Ok(body.to_vec())
    }

    async fn wait(&self) {
        if self.interval.is_zero() {
            return;
        }
        let mut next = self.next.lock().await;
        let now = Instant::now();
        if *next > now {
            tokio::time::sleep(*next - now).await;
        }
        *next = Instant::now() + self.interval;
    }
}

/// Preferred U.S. venues: a listing on one of these wins over OTC and foreign
/// rows with the same symbol.
const PREFERRED_EXCHANGES: [&str; 4] = ["NASDAQ", "NYSE", "AMEX", "NYSE ARCA"];

fn listing_tier(instrument: &Instrument) -> (bool, bool) {
    (
        instrument.region != "US",
        !PREFERRED_EXCHANGES.contains(&instrument.exchange.as_str()),
    )
}

/// Webull writes share classes as "BRK B"; callers may type "BRK.B" or
/// "BRK-B". Normalize separators before comparing.
fn normalize_symbol(value: &str) -> String {
    value
        .trim()
        .to_ascii_uppercase()
        .replace(['.', '-', '/'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Match exact symbols and decide whether one listing is clearly intended.
pub(crate) fn resolve_rows(symbol: String, rows: Vec<Instrument>) -> Resolution {
    let wanted = normalize_symbol(&symbol);
    let mut candidates = rows
        .into_iter()
        .filter(|row| normalize_symbol(&row.symbol) == wanted)
        .collect::<Vec<_>>();
    candidates.sort_by_key(|row| (listing_tier(row), row.ticker_id));
    let instrument = match candidates.len() {
        0 => None,
        1 => candidates.first().cloned(),
        _ => {
            let first = listing_tier(&candidates[0]);
            let second = listing_tier(&candidates[1]);
            // Two equally preferred listings (for example the same symbol on
            // two U.S. venues) cannot be told apart from the symbol alone.
            (first != second).then(|| candidates[0].clone())
        }
    };
    Resolution {
        symbol: symbol.trim().to_ascii_uppercase(),
        instrument,
        candidates,
    }
}

pub(crate) fn parse_search(body: &[u8]) -> Result<Vec<Instrument>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = match value.get("data") {
        Some(Value::Array(rows)) => rows.as_slice(),
        // An unknown keyword returns just {"hasMore":false}.
        None | Some(Value::Null) if value.get("hasMore").is_some() => return Ok(Vec::new()),
        _ => return Err(Error::Data("search response has no data".to_string())),
    };
    let mut instruments = rows
        .iter()
        .filter_map(|row| {
            let ticker_id = integer(row.get("tickerId"))? as u64;
            let symbol = text(row.get("symbol"))?;
            let name = text(row.get("name")).unwrap_or_else(|| symbol.clone());
            Some(Instrument {
                ticker_id,
                symbol,
                name,
                exchange: text(row.get("disExchangeCode"))
                    .or_else(|| text(row.get("exchangeCode")))
                    .unwrap_or_else(|| "Unknown".to_string()),
                region: text(row.get("regionCode")).unwrap_or_default(),
                currency: text(row.get("currencyCode")).unwrap_or_default(),
                security_type: text(row.get("template")),
            })
        })
        .collect::<Vec<_>>();
    instruments.sort_by(|left, right| {
        left.symbol
            .cmp(&right.symbol)
            .then(left.exchange.cmp(&right.exchange))
    });
    Ok(instruments)
}

/// Parse one calendar page into events tagged with their Webull ticker id.
pub(crate) fn parse_earnings_entries(body: &[u8]) -> Result<Vec<(Option<u64>, EarningsEvent)>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("earnings response is not a list".to_string()))?;
    let entries = rows
        .iter()
        .filter_map(|row| {
            let ticker_id = integer(row.get("ticker").and_then(|ticker| ticker.get("tickerId")))
                .and_then(|value| u64::try_from(value).ok());
            Some((ticker_id, crate::earnings::parse_row(row)?))
        })
        .collect::<Vec<_>>();
    Ok(entries)
}

/// Parse one quote batch, keeping only ticker ids that were requested.
pub(crate) fn parse_quotes(body: &[u8], wanted: &[u64]) -> Result<Vec<Quote>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("quote response is not a list".to_string()))?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let ticker_id = integer(row.get("tickerId"))? as u64;
            if !wanted.contains(&ticker_id) {
                return None;
            }
            Some(Quote {
                ticker_id,
                symbol: text(row.get("symbol")).unwrap_or_default(),
                name: text(row.get("name")).unwrap_or_default(),
                exchange: text(row.get("disExchangeCode"))
                    .or_else(|| text(row.get("exchangeCode")))
                    .unwrap_or_else(|| "Unknown".to_string()),
                currency: text(row.get("currencyCode")).unwrap_or_default(),
                security_type: text(row.get("template")),
                price: number(row.get("close")),
                previous_close: number(row.get("preClose")),
                change: number(row.get("change")),
                change_ratio: number(row.get("changeRatio")),
                extended_price: number(row.get("pPrice")),
                extended_change_ratio: number(row.get("pChRatio")),
                volume: integer(row.get("volume")).and_then(|value| u64::try_from(value).ok()),
                market_value: number(row.get("marketValue")),
                quote_at: timestamp(row.get("tradeTime")),
                trade_status: text(row.get("tradeStatus")),
            })
        })
        .collect())
}

pub(crate) fn parse_earnings(
    body: &[u8],
    symbol: &str,
    ticker_id: u64,
) -> Result<Vec<EarningsEvent>> {
    let mut events = parse_earnings_entries(body)?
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

/// A fresh cached body that still parses.
///
/// An entry that no longer matches the parser is deleted rather than served:
/// a provider can change a shape between releases, and a stale-but-readable
/// body is better than a body every caller rejects.
pub(crate) fn fresh_parsed<T>(
    path: &std::path::Path,
    ttl: Duration,
    parse: impl Fn(&[u8]) -> Result<T>,
) -> Option<(T, DateTime<Utc>)> {
    let fetched = fresh(path, ttl)?;
    match parse(&fetched.body) {
        Ok(value) => Some((value, fetched.fetched_at)),
        Err(_) => {
            let _ = std::fs::remove_file(path);
            None
        }
    }
}

/// Cache key for this origin. The public host keeps the plain name; an
/// override is namespaced by its own address.
fn namespaced(name: &str) -> String {
    if base() == BASE {
        name.to_string()
    } else {
        format!("{:x}-{name}", digest(base()))
    }
}

pub(crate) fn digest(value: &str) -> u64 {
    let hash = Sha256::digest(value.as_bytes());
    u64::from_be_bytes(hash[..8].try_into().expect("sha256 prefix"))
}
