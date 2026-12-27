//! Engine messages, state, and shared types.

use alpa_domain::{
    Account, Asset, Bar, BenchmarkSeries, Clock, EquityRange, Feed, IntradayReporting, Market,
    NewsArticle, Order, PortfolioHistory, Position, Timeframe,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use std::time::Instant;

pub(super) const BASE_TICK_SECS: u64 = 1;
pub(super) const REFRESH_CLOSED_SECS: u64 = 120;
pub(super) const FULL_BARS_SECS: u64 = 300;
pub(super) const FULL_BARS_CLOSED_SECS: u64 = 900;
pub(super) const DISK_SAVE_SECS: u64 = 60;
pub(super) const SNAPSHOT_OPEN_SECS: u64 = 5;
pub(super) const SNAPSHOT_CLOSED_SECS: u64 = 30;
pub(super) const INVALID_SYMBOL_SECS: u64 = 300;

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub account: Option<Account>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub clock: Option<Clock>,
}

#[derive(Debug, Clone)]
pub enum Update {
    Session {
        mode: String,
        source: String,
        live: bool,
        warnings: Vec<String>,
    },
    Loading {
        symbol: String,
        timeframe: Timeframe,
    },
    Assets(Vec<Asset>),
    Bars {
        symbol: String,
        timeframe: Timeframe,
        bars: Vec<Bar>,
        at: DateTime<Utc>,
        cached: bool,
        /// Webull fallback series. It is displayed without live merges,
        /// indicators, or watchlist price effects until the primary returns.
        fallback: Option<FallbackSelection>,
    },
    /// Older history merged into an existing series after a viewport backfill.
    BarsOlder {
        symbol: String,
        timeframe: Timeframe,
        bars: Vec<Bar>,
        exhausted: bool,
    },
    /// A backfill request produced no data and should be retried later.
    BarsOlderFailed {
        symbol: String,
        timeframe: Timeframe,
    },
    Snapshot(Box<Snapshot>),
    Trade {
        symbol: String,
        price: Decimal,
        time: DateTime<Utc>,
    },
    LiveBar {
        symbol: String,
        bar: Bar,
    },
    /// A provider-native snapshot bar (TradingView) that replaces, not merges.
    TvBar {
        symbol: String,
        bar: Bar,
    },
    WatchQuote {
        symbol: String,
        source: crate::gui::state::MarketDataSource,
        price: Option<Decimal>,
        /// Last trade including pre- and post-market, when the provider
        /// reports it separately from the regular price.
        extended: Option<Decimal>,
        trade_at: Option<DateTime<Utc>>,
        extended_trade_at: Option<DateTime<Utc>>,
        last_close: Option<Decimal>,
        prior_close: Option<Decimal>,
        last_close_date: Option<chrono::NaiveDate>,
        direct_change: Option<Decimal>,
    },
    WatchPrice {
        symbol: String,
        price: Decimal,
        trade_at: Option<DateTime<Utc>>,
    },
    Settings {
        feed: Feed,
        market_data: crate::gui::state::MarketDataSource,
    },
    TradingViewAccount {
        account: Option<String>,
    },
    News {
        articles: Vec<NewsArticle>,
        errors: Vec<String>,
        at: DateTime<Utc>,
        generation: Option<u64>,
    },
    EquityLoading {
        range: EquityRange,
    },
    Equity {
        range: EquityRange,
        history: PortfolioHistory,
        cached: bool,
    },
    EquityError {
        range: EquityRange,
        message: String,
    },
    BenchmarkLoading {
        range: EquityRange,
    },
    Benchmark {
        range: EquityRange,
        series: BenchmarkSeries,
    },
    BenchmarkError {
        range: EquityRange,
        message: String,
    },
    SymbolNotFound {
        symbol: String,
        message: String,
    },
    StreamStatus {
        market: Market,
        state: StreamState,
    },
    Error(String),
    AuthError {
        message: String,
        hint: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum Command {
    Select(ChartSelection),
    Refresh,
    /// Load bars older than `before` and merge them into the cached series.
    LoadOlder {
        symbol: String,
        timeframe: Timeframe,
        before: DateTime<Utc>,
        count: u32,
    },
    SetChartExtended {
        extended: bool,
    },
    ReloadTradingViewSession {
        session: Option<alpa_tradingview::Session>,
    },
    SetWatchlist {
        symbols: Vec<String>,
    },
    RefreshNews {
        symbols: Vec<String>,
        generation: u64,
    },
    SetNews {
        prefs: crate::gui::news::NewsPrefs,
    },
    SetActive(bool),
    SetSettings {
        feed: Feed,
        market_data: crate::gui::state::MarketDataSource,
        refresh_secs: u64,
        account_refresh_secs: u64,
        quote_refresh_secs: u64,
    },
    SetEquityView {
        visible: bool,
        range: EquityRange,
        reporting: IntradayReporting,
        benchmark: bool,
    },
    Retry,
    Reauthenticate,
    Stop,
}

#[derive(Debug, Clone)]
pub enum StreamState {
    Connecting,
    Live,
    RestOnly,
    TradingView,
    Reconnecting { attempt: u32, delay_ms: u64 },
    Offline(String),
}

pub(super) enum Outcome {
    Retry,
    Stop,
}

#[derive(PartialEq, Eq)]
pub(super) enum Step {
    Continue,
    Retry,
}

/// Identify an exact chart selection, including a return to the same listing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FallbackSelection {
    pub listing: Option<u64>,
    pub generation: u64,
}

#[derive(Debug, Clone)]
pub struct ChartSelection {
    pub symbol: String,
    pub timeframe: Timeframe,
    pub(crate) fallback: FallbackSelection,
    /// The destination changed venue since its last selection.
    pub(crate) invalidate_cached_bars: bool,
}

#[derive(Clone, Copy)]
pub(super) struct RefreshTarget<'a> {
    pub symbol: &'a str,
    pub timeframe: Timeframe,
    pub feed: Feed,
    pub fallback: FallbackSelection,
    pub selection_changes: &'a tokio::sync::watch::Receiver<u64>,
}

pub(super) struct CachedSeries {
    pub bars: Vec<Bar>,
    pub updated_at: Instant,
    pub full_at: Instant,
    pub disk_saved_at: Instant,
}

pub(super) struct CachedBenchmark {
    pub series: BenchmarkSeries,
    pub fetched_at: DateTime<Utc>,
}
