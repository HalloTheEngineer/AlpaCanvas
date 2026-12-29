//! Non-secret desktop state: watchlist, selected symbol, and timeframe.

use super::engine::{DEFAULT_SYMBOL, DEFAULT_TIMEFRAME};
use super::keybinds::Keybinds;
use super::motion::MotionPrefs;
use super::news::NewsPrefs;
use super::watch_sort::{WatchSort, WatchSortField};
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::{
    EquityRange, Feed, PortfolioRange, SavedScreen, ScreenProvider, Timeframe, MAX_SAVED_SCREENS,
};
use alpa_indicators::IndicatorConfig;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

mod file;

pub use file::{load, save, Snapshot};

pub const DEFAULT_SYMBOLS: &[&str] = &["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"];
pub const MAX_SYMBOLS_PER_LIST: usize = 64;
pub const MAX_WATCHLISTS: usize = 32;
const MAX_LIST_NAME: usize = 40;
pub const REFRESH_OPTIONS: [u64; 4] = [10, 20, 30, 60];
pub const ACCOUNT_REFRESH_OPTIONS: [u64; 5] = [5, 10, 20, 30, 60];
pub const QUOTE_REFRESH_OPTIONS: [u64; 5] = [10, 15, 30, 60, 120];
pub const TEXT_SCALES: [u16; 4] = [100, 110, 125, 150];
pub const UI_SCALES: [u16; 5] = [100, 125, 150, 175, 200];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watchlist {
    /// Stable in-memory identity. Not persisted.
    #[serde(skip)]
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub symbols: Vec<String>,
}

impl Watchlist {
    pub fn new(id: u64, name: impl Into<String>, symbols: Vec<String>) -> Self {
        Self {
            id,
            name: name.into(),
            symbols,
        }
    }
}

fn default_watchlists() -> Vec<Watchlist> {
    vec![Watchlist::new(
        0,
        "Main",
        DEFAULT_SYMBOLS
            .iter()
            .map(|symbol| symbol.to_string())
            .collect(),
    )]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ChartView {
    #[default]
    Chart,
    Equity,
}

impl ChartView {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chart => "chart",
            Self::Equity => "equity",
        }
    }
}

const SUPPORTED_TIMEFRAMES: [Timeframe; 5] = [
    Timeframe::Min1,
    Timeframe::Min5,
    Timeframe::Min15,
    Timeframe::Hour1,
    Timeframe::Day1,
];

/// Where chart bars and watchlist quotes come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarketDataSource {
    #[default]
    Alpaca,
    TradingView,
}

impl MarketDataSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Alpaca => "alpaca",
            Self::TradingView => "tradingview",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "alpaca" => Some(Self::Alpaca),
            "tradingview" | "tv" => Some(Self::TradingView),
            _ => None,
        }
    }
}

/// Window shell and visual language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// The existing AlpaCanvas shell with side rails and a left table pane.
    #[default]
    Classic,
    /// Compact TradingView-style shell with a drawing rail and bottom table.
    TradingView,
}

impl Look {
    pub const ALL: [Self; 2] = [Self::Classic, Self::TradingView];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::TradingView => "tradingview",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::TradingView => "TradingView-style",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "classic" | "alpa" => Some(Self::Classic),
            "tradingview" | "trading-view" | "tv" => Some(Self::TradingView),
            _ => None,
        }
    }
}

pub use alpa_domain::FundamentalsSource;

pub use super::prefs::{
    FontPreset, LayoutPrefs, LogoProvider, NumericFont, WatchColumn, WatchColumns,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EquityViewPrefs {
    pub show_stats: bool,
    pub percent: bool,
    pub benchmark: bool,
}

#[derive(Clone, Debug)]
pub struct UiState {
    pub watchlists: Vec<Watchlist>,
    pub selected: String,
    pub timeframe: Timeframe,
    pub feed: Feed,
    pub market_data: MarketDataSource,
    pub refresh_secs: u64,
    pub account_refresh_secs: u64,
    pub quote_refresh_secs: u64,
    pub chart_auto_scale: bool,
    pub chart_log_scale: bool,
    pub chart_extended_hours: bool,
    pub chart_candle_offset: i64,
    pub chart_style: super::chart_style::ChartStyle,
    pub motion: MotionPrefs,
    pub view: ChartView,
    pub equity_range: EquityRange,
    pub equity_adjust_cashflows: bool,
    pub equity_extended_hours: bool,
    pub text_scale: u16,
    pub font_apply_all: bool,
    pub ui_scale: u16,
    pub equity_show_stats: bool,
    pub equity_percent_view: bool,
    pub equity_benchmark: bool,
    pub keybinds: Keybinds,
    pub recent_tab_switching: bool,
    pub theme: String,
    pub look: Look,
    pub font: FontPreset,
    pub numeric_font: NumericFont,
    pub logo_provider: LogoProvider,
    pub watch_columns: WatchColumns,
    pub watch_flash: bool,
    pub watch_sort: WatchSort,
    pub layout: LayoutPrefs,
    pub indicators: Vec<IndicatorConfig>,
    pub news: NewsPrefs,
    pub screens: Vec<SavedScreen>,
    pub screener_provider: ScreenProvider,
    /// Optional fundamentals source for local scans.
    pub local_fundamentals: FundamentalsSource,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            watchlists: default_watchlists(),
            selected: DEFAULT_SYMBOL.to_string(),
            timeframe: DEFAULT_TIMEFRAME,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            chart_candle_offset: 0,
            chart_style: super::chart_style::ChartStyle::default(),
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::default(),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_show_stats: false,
            equity_percent_view: false,
            equity_benchmark: false,
            keybinds: Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark".to_string(),
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            layout: LayoutPrefs::default(),
            indicators: Vec::new(),
            news: NewsPrefs::default(),
            screens: Vec::new(),
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
        }
    }
}

fn normalize_screens(screens: Vec<SavedScreen>) -> Vec<SavedScreen> {
    let mut output: Vec<SavedScreen> = Vec::new();
    for screen in screens {
        let Some(name) = SavedScreen::clean_name(&screen.name) else {
            continue;
        };
        if output
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        output.push(SavedScreen {
            name,
            query: screen.query.normalize(),
            provider: screen.provider,
        });
        if output.len() >= MAX_SAVED_SCREENS {
            break;
        }
    }
    output
}

fn normalize_watchlists(lists: Vec<Watchlist>) -> Vec<Watchlist> {
    let mut output: Vec<Watchlist> = Vec::new();
    for list in lists {
        if output.len() >= MAX_WATCHLISTS {
            break;
        }
        let name = clean_name(&list.name);
        if name.is_empty() {
            continue;
        }
        if output
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        output.push(Watchlist::new(0, name, normalize(list.symbols)));
    }
    output
}

fn clean_name(name: &str) -> String {
    let name = name
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>();
    name.chars().take(MAX_LIST_NAME).collect()
}

const CRYPTO_BASES: &[&str] = &[
    "AAVE", "ADA", "APT", "ARB", "ATOM", "AVAX", "BCH", "BNB", "BTC", "DOGE", "DOT", "ETC", "ETH",
    "FIL", "LINK", "LTC", "MATIC", "NEAR", "OP", "SHIB", "SOL", "SUI", "TON", "TRX", "UNI", "XLM",
    "XRP",
];

fn normalize_crypto_dash(symbol: String) -> String {
    let Some((base, quote)) = symbol.split_once('-') else {
        return symbol;
    };
    if !matches!(quote, "USD" | "USDC" | "USDT") || !CRYPTO_BASES.contains(&base) {
        return symbol;
    }
    format!("{base}/{quote}")
}

/// Normalize a symbol. Exchange-qualified forms such as `XETR:SAP` are
/// accepted for TradingView listings; US tickers stay bare.
pub(crate) fn clean_symbol(value: &str) -> Option<String> {
    let symbol = normalize_crypto_dash(value.trim().to_ascii_uppercase());
    if symbol.is_empty() || symbol.len() > 24 {
        return None;
    }
    let (prefix, tail) = match symbol.split_once(':') {
        Some((prefix, tail)) => (Some(prefix), tail),
        None => (None, symbol.as_str()),
    };
    if let Some(prefix) = prefix {
        if prefix.is_empty()
            || prefix.len() > 10
            || !prefix
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            return None;
        }
    }
    if tail.is_empty()
        || tail.contains(':')
        || !tail.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '/')
        })
    {
        return None;
    }
    Some(symbol)
}

fn normalize(symbols: Vec<String>) -> Vec<String> {
    let mut output = Vec::new();
    for symbol in symbols {
        let Some(symbol) = clean_symbol(&symbol) else {
            continue;
        };
        if !output.contains(&symbol) {
            output.push(symbol);
        }
        if output.len() >= MAX_SYMBOLS_PER_LIST {
            break;
        }
    }
    output
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("ui.toml.tmp");

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
    }

    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
