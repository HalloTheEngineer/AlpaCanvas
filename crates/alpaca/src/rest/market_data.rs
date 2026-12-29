//! Bars, multi-symbol bars, and latest quote snapshots.

use super::AlpacaClient;
use crate::error::Result;
use alpa_domain::{decimal, Adjustment, Bar, BarsResponse, Feed, Symbol, Timeframe};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

impl AlpacaClient {
    pub async fn bars(&self, symbol: &Symbol, query: &BarsQuery) -> Result<Vec<Bar>> {
        if symbol.is_crypto() {
            let mut bars = self.crypto_bars(&[symbol], query).await?;
            let mut series = bars.remove(symbol.as_str()).unwrap_or_default();
            series.reverse();
            return Ok(series);
        }
        let params = bars_params(query);
        let path = format!("/v2/stocks/{}/bars", symbol.as_str());
        let response: BarsResponse = self.get(&self.auth.data_url, &path, &params).await?;
        let mut bars = response.bars;
        bars.reverse();
        Ok(bars)
    }

    /// Fetch bars for several symbols in one request per market. Used by the
    /// watchlist quote refresh to avoid one request per symbol.
    pub async fn bars_multi(
        &self,
        symbols: &[Symbol],
        query: &BarsQuery,
    ) -> Result<HashMap<String, Vec<Bar>>> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let equities = symbols
            .iter()
            .filter(|symbol| !symbol.is_crypto())
            .collect::<Vec<_>>();
        let crypto = symbols
            .iter()
            .filter(|symbol| symbol.is_crypto())
            .collect::<Vec<_>>();
        let mut output = HashMap::new();
        let mut error = None;
        if !equities.is_empty() {
            let mut params = bars_params(query);
            let list = equities
                .iter()
                .map(|symbol| symbol.as_str())
                .collect::<Vec<_>>()
                .join(",");
            params.push(("symbols", list));
            match self
                .multi_bars_pages(&params, query.limit, equities.len())
                .await
            {
                Ok(bars) => {
                    for (symbol, mut series) in bars {
                        series.reverse();
                        output.insert(symbol, series);
                    }
                }
                Err(cause) => {
                    tracing::warn!(%cause, "equity bars batch failed");
                    error = Some(cause);
                }
            }
        }
        if !crypto.is_empty() {
            match self.crypto_bars(&crypto, query).await {
                Ok(mut series) => {
                    for bars in series.values_mut() {
                        bars.reverse();
                    }
                    output.extend(series);
                }
                Err(cause) => {
                    tracing::warn!(%cause, "crypto bars batch failed");
                    error.get_or_insert(cause);
                }
            }
        }
        if output.is_empty() {
            if let Some(error) = error {
                return Err(error);
            }
        }
        Ok(output)
    }

    /// Follow `next_page_token` on a multi-symbol bars request.
    ///
    /// Alpaca applies `limit` per symbol, so a batched request returns one
    /// page per symbol rather than all symbols in the first response. Ignoring
    /// the token silently drops every symbol except the first page's, which is
    /// why batched scans used to see only a handful of rows. Pages are merged
    /// per symbol and deduplicated by timestamp; pages are bounded so a
    /// misbehaving server cannot loop forever.
    async fn multi_bars_pages(
        &self,
        params: &[(&'static str, String)],
        per_symbol_limit: u32,
        symbols: usize,
    ) -> Result<HashMap<String, Vec<Bar>>> {
        // One page per symbol in the worst case; a little slack for partial
        // pages and the small overhead Alpaca adds.
        let max_pages = symbols.max(1).saturating_mul(2).saturating_add(4);
        let mut merged: HashMap<String, Vec<Bar>> = HashMap::new();
        let mut seen: HashMap<String, HashSet<DateTime<Utc>>> = HashMap::new();
        let mut token: Option<String> = None;
        for _ in 0..max_pages {
            let mut page_params = params.to_vec();
            if let Some(token) = token.as_deref() {
                page_params.push(("page_token", token.to_string()));
            }
            let response: MultiBarsResponse = self
                .get(&self.auth.data_url, "/v2/stocks/bars", &page_params)
                .await?;
            for (symbol, series) in response.bars {
                let entry = merged.entry(symbol.clone()).or_default();
                let times = seen.entry(symbol).or_default();
                for bar in series {
                    if times.insert(bar.time) {
                        entry.push(bar);
                    }
                }
                if entry.len() > per_symbol_limit as usize {
                    // Pages arrive newest first, so the oldest extras are
                    // beyond the requested limit.
                    entry.truncate(per_symbol_limit as usize);
                }
            }
            match response.next_page_token.filter(|token| !token.is_empty()) {
                Some(next) => token = Some(next),
                None => break,
            }
        }
        Ok(merged)
    }

    async fn crypto_bars(
        &self,
        symbols: &[&Symbol],
        query: &BarsQuery,
    ) -> Result<HashMap<String, Vec<Bar>>> {
        let params = crypto_bars_params(symbols, query);
        let response: MultiBarsResponse = self
            .get(&self.auth.data_url, "/v1beta3/crypto/us/bars", &params)
            .await?;
        Ok(response.bars)
    }

    /// Latest price and previous close for a batch of symbols.
    ///
    /// One request per market, so opening several watchlists costs two calls
    /// at most rather than two calls per symbol.
    pub async fn snapshots(
        &self,
        symbols: &[Symbol],
        feed: Feed,
    ) -> Result<HashMap<String, QuoteSnapshot>> {
        let equities = symbols
            .iter()
            .filter(|symbol| !symbol.is_crypto())
            .collect::<Vec<_>>();
        let crypto = symbols
            .iter()
            .filter(|symbol| symbol.is_crypto())
            .collect::<Vec<_>>();
        let mut output = HashMap::new();
        if !equities.is_empty() {
            let params = [
                (
                    "symbols",
                    equities
                        .iter()
                        .map(|symbol| symbol.as_str())
                        .collect::<Vec<_>>()
                        .join(","),
                ),
                ("feed", feed.as_api().to_string()),
            ];
            match self
                .get::<SnapshotResponse>(&self.auth.data_url, "/v2/stocks/snapshots", &params)
                .await
            {
                Ok(response) => output.extend(response.quotes()),
                Err(error) => tracing::warn!(%error, "stock snapshot request failed"),
            }
        }
        if !crypto.is_empty() {
            let params = [(
                "symbols",
                crypto
                    .iter()
                    .map(|symbol| symbol.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            )];
            // The crypto endpoint wraps its payload in a `snapshots` object;
            // the stock endpoint is top level.
            match self
                .get::<CryptoSnapshotResponse>(
                    &self.auth.data_url,
                    "/v1beta3/crypto/us/snapshots",
                    &params,
                )
                .await
            {
                Ok(response) => output.extend(response.quotes()),
                Err(error) => tracing::warn!(%error, "crypto snapshot request failed"),
            }
        }
        Ok(output)
    }
}

#[derive(Debug, Clone)]
pub struct BarsQuery {
    pub timeframe: Timeframe,
    pub limit: u32,
    pub feed: Feed,
    pub adjustment: Adjustment,
    pub start: Option<chrono::DateTime<chrono::Utc>>,
    pub end: Option<chrono::DateTime<chrono::Utc>>,
}

impl Default for BarsQuery {
    fn default() -> Self {
        Self {
            timeframe: Timeframe::Day1,
            limit: 30,
            feed: Feed::Iex,
            adjustment: Adjustment::All,
            start: None,
            end: None,
        }
    }
}

impl BarsQuery {
    /// Build a query with an explicit recent window.
    ///
    /// Alpaca defaults `start` to the beginning of the current day when it is
    /// omitted, which makes a daily request return just one bar regardless of
    /// `limit`. The lookback is deliberately generous to cover weekends and
    /// market holidays.
    pub fn recent(timeframe: Timeframe, limit: u32, feed: Feed) -> Self {
        let end = chrono::Utc::now();
        let start = end - chrono::TimeDelta::days(lookback_days(timeframe, limit));
        Self {
            timeframe,
            limit,
            feed,
            adjustment: Adjustment::All,
            start: Some(start),
            end: Some(end),
        }
    }

    /// Build a query for bars strictly older than `before`.
    ///
    /// Used by the chart's viewport backfill. The window is the same generous
    /// calendar span as `recent()`, shifted so it ends just before the oldest
    /// loaded bar; deduplication happens when the page is merged.
    pub fn before(
        timeframe: Timeframe,
        limit: u32,
        feed: Feed,
        before: chrono::DateTime<chrono::Utc>,
    ) -> Self {
        let end = before - chrono::TimeDelta::seconds(1);
        let start = end - chrono::TimeDelta::days(lookback_days(timeframe, limit));
        Self {
            timeframe,
            limit,
            feed,
            adjustment: Adjustment::All,
            start: Some(start),
            end: Some(end),
        }
    }
}

fn lookback_days(timeframe: Timeframe, limit: u32) -> i64 {
    let limit_i64 = i64::from(limit);
    match timeframe {
        Timeframe::Min1 => 7,
        Timeframe::Min5 => 14,
        Timeframe::Min15 => 30,
        Timeframe::Min30 => 45,
        Timeframe::Hour1 => 120,
        Timeframe::Hour4 => 400,
        Timeframe::Day1 => (limit_i64 * 2 + 10).max(30),
        Timeframe::Week1 => (limit_i64 * 14 + 30).max(120),
        Timeframe::Month1 => (limit_i64 * 62 + 30).max(400),
    }
}

fn bars_params(query: &BarsQuery) -> Vec<(&'static str, String)> {
    let mut params: Vec<(&'static str, String)> = vec![
        ("timeframe", query.timeframe.as_api().to_string()),
        ("limit", query.limit.to_string()),
        ("feed", query.feed.as_api().to_string()),
        ("adjustment", query.adjustment.as_api().to_string()),
        // Ask for the newest bars first; with sort=asc and a limit, Alpaca
        // returns the oldest bars in the requested range.
        ("sort", "desc".to_string()),
    ];
    if let Some(start) = query.start {
        params.push(("start", start.to_rfc3339()));
    }
    if let Some(end) = query.end {
        params.push(("end", end.to_rfc3339()));
    }
    params
}

fn crypto_bars_params(symbols: &[&Symbol], query: &BarsQuery) -> Vec<(&'static str, String)> {
    let mut params: Vec<(&'static str, String)> = vec![
        (
            "symbols",
            symbols
                .iter()
                .map(|symbol| symbol.as_str())
                .collect::<Vec<_>>()
                .join(","),
        ),
        ("timeframe", query.timeframe.as_api().to_string()),
        ("limit", query.limit.to_string()),
        ("sort", "desc".to_string()),
    ];
    if let Some(start) = query.start {
        params.push(("start", start.to_rfc3339()));
    }
    if let Some(end) = query.end {
        params.push(("end", end.to_rfc3339()));
    }
    params
}

#[derive(Debug, Deserialize)]
struct MultiBarsResponse {
    #[serde(default)]
    bars: HashMap<String, Vec<Bar>>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct QuoteSnapshot {
    pub price: Option<Decimal>,
    pub prev_close: Option<Decimal>,
    /// Timestamp of `price` when it comes from a trade rather than a bar.
    pub trade_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
struct SnapshotResponse {
    #[serde(flatten)]
    symbols: HashMap<String, SnapshotEntry>,
}

impl SnapshotResponse {
    fn quotes(self) -> HashMap<String, QuoteSnapshot> {
        quotes(self.symbols)
    }
}

#[derive(Debug, Deserialize)]
struct CryptoSnapshotResponse {
    #[serde(default)]
    snapshots: HashMap<String, SnapshotEntry>,
}

impl CryptoSnapshotResponse {
    fn quotes(self) -> HashMap<String, QuoteSnapshot> {
        quotes(self.snapshots)
    }
}

/// Turn one market's snapshot entries into quotes.
fn quotes(symbols: HashMap<String, SnapshotEntry>) -> HashMap<String, QuoteSnapshot> {
    symbols
        .into_iter()
        .map(|(symbol, entry)| {
            let trade = entry
                .latest_trade
                .and_then(|trade| Some((trade.p?, trade.t)));
            let price = trade
                .map(|(price, _)| price)
                .or_else(|| entry.minute_bar.and_then(|bar| bar.c))
                .or_else(|| entry.daily_bar.and_then(|bar| bar.c));
            let prev_close = entry.prev_daily_bar.and_then(|bar| bar.c);
            (
                symbol.to_ascii_uppercase(),
                QuoteSnapshot {
                    price,
                    prev_close,
                    trade_at: trade.and_then(|(_, at)| at),
                },
            )
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct SnapshotEntry {
    #[serde(default, rename = "latestTrade")]
    latest_trade: Option<SnapshotTrade>,
    #[serde(default, rename = "minuteBar")]
    minute_bar: Option<SnapshotBar>,
    #[serde(default, rename = "dailyBar")]
    daily_bar: Option<SnapshotBar>,
    #[serde(default, rename = "prevDailyBar")]
    prev_daily_bar: Option<SnapshotBar>,
}

#[derive(Debug, Deserialize)]
struct SnapshotTrade {
    t: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "decimal::opt")]
    p: Option<Decimal>,
}

#[derive(Debug, Deserialize)]
struct SnapshotBar {
    #[serde(default, deserialize_with = "decimal::opt")]
    c: Option<Decimal>,
}
