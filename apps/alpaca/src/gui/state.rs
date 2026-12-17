//! Non-secret desktop state: watchlist, selected symbol, and timeframe.

use super::engine::{DEFAULT_SYMBOL, DEFAULT_TIMEFRAME};
use super::keybinds::Keybinds;
use super::news::NewsPrefs;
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

pub const DEFAULT_SYMBOLS: &[&str] = &["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"];
pub const MAX_SYMBOLS_PER_LIST: usize = 64;
pub const MAX_WATCHLISTS: usize = 32;
const MAX_LIST_NAME: usize = 40;
pub const REFRESH_OPTIONS: [u64; 4] = [10, 20, 30, 60];
pub const ACCOUNT_REFRESH_OPTIONS: [u64; 5] = [5, 10, 20, 30, 60];
pub const QUOTE_REFRESH_OPTIONS: [u64; 5] = [10, 15, 30, 60, 120];
pub const TEXT_SCALES: [u16; 4] = [100, 110, 125, 150];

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

pub use super::prefs::{FontPreset, LayoutPrefs, LogoProvider, NumericFont, WatchColumns};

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
    pub chart_extended_hours: bool,
    pub chart_style: super::chart_style::ChartStyle,
    pub view: ChartView,
    pub equity_range: EquityRange,
    pub equity_adjust_cashflows: bool,
    pub equity_extended_hours: bool,
    pub text_scale: u16,
    pub equity_show_stats: bool,
    pub equity_percent_view: bool,
    pub equity_benchmark: bool,
    pub keybinds: Keybinds,
    pub theme: String,
    pub look: Look,
    pub font: FontPreset,
    pub numeric_font: NumericFont,
    pub logo_provider: LogoProvider,
    pub watch_columns: WatchColumns,
    pub watch_flash: bool,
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
            chart_extended_hours: true,
            chart_style: super::chart_style::ChartStyle::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::default(),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            equity_show_stats: false,
            equity_percent_view: false,
            equity_benchmark: false,
            keybinds: Keybinds::default(),
            theme: "dark".to_string(),
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            layout: LayoutPrefs::default(),
            indicators: Vec::new(),
            news: NewsPrefs::default(),
            screens: Vec::new(),
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct UiFile {
    #[serde(default)]
    watchlists: Vec<Watchlist>,
    /// Legacy single watchlist, migrated to a list named "Main".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    watchlist: Vec<String>,
    #[serde(default)]
    selected: Option<String>,
    #[serde(default)]
    timeframe: Option<String>,
    #[serde(default)]
    feed: Option<String>,
    #[serde(default)]
    market_data: Option<String>,
    #[serde(default)]
    refresh_secs: Option<u64>,
    #[serde(default)]
    account_refresh_secs: Option<u64>,
    #[serde(default)]
    quote_refresh_secs: Option<u64>,
    #[serde(default)]
    chart_auto_scale: Option<bool>,
    #[serde(default)]
    chart_extended_hours: Option<bool>,
    #[serde(default)]
    chart_style: super::chart_style::ChartStyle,
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    equity_range: Option<String>,
    #[serde(default)]
    equity_start: Option<String>,
    #[serde(default)]
    equity_end: Option<String>,
    #[serde(default)]
    equity_adjust_cashflows: Option<bool>,
    #[serde(default)]
    equity_extended_hours: Option<bool>,
    #[serde(default)]
    text_scale: Option<u16>,
    #[serde(default)]
    equity_show_stats: Option<bool>,
    #[serde(default)]
    equity_percent_view: Option<bool>,
    #[serde(default)]
    equity_benchmark: Option<bool>,
    #[serde(default)]
    keybinds: Option<std::collections::BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    look: Option<String>,
    #[serde(default)]
    font: Option<String>,
    #[serde(default)]
    numeric_font: Option<String>,
    #[serde(default)]
    logo_provider: Option<String>,
    #[serde(default)]
    watch_columns: WatchColumns,
    #[serde(default)]
    watch_flash: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout: Option<LayoutPrefs>,
    #[serde(default)]
    indicators: Vec<IndicatorConfig>,
    #[serde(default)]
    news: Option<NewsPrefs>,
    #[serde(default)]
    screens: Vec<SavedScreen>,
    #[serde(default)]
    screener_provider: Option<String>,
    #[serde(default)]
    local_fundamentals: Option<String>,
}

pub fn load(options: &ResolveOptions) -> UiState {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let path = paths.root().join("ui.toml");
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return UiState::default(),
        Err(error) => {
            warn!(%error, path = %path.display(), "could not read desktop state");
            return UiState::default();
        }
    };
    let file = match toml::from_str::<UiFile>(&raw) {
        Ok(file) => file,
        Err(error) => {
            warn!(%error, path = %path.display(), "ignoring malformed desktop state");
            return UiState::default();
        }
    };

    let watchlists = load_watchlists(&file);
    let fallback = watchlists
        .iter()
        .flat_map(|list| list.symbols.iter())
        .next()
        .cloned()
        .unwrap_or_else(|| DEFAULT_SYMBOL.to_string());
    let selected = file
        .selected
        .as_deref()
        .and_then(clean_symbol)
        .unwrap_or(fallback);
    let mut state = UiState {
        watchlists,
        selected,
        ..UiState::default()
    };
    if let Some(timeframe) = file.timeframe {
        if let Ok(timeframe) = timeframe.parse::<Timeframe>() {
            if SUPPORTED_TIMEFRAMES.contains(&timeframe) {
                state.timeframe = timeframe;
            }
        }
    }
    if let Some(feed) = file.feed {
        if let Ok(feed) = feed.parse::<Feed>() {
            if matches!(feed, Feed::Iex | Feed::Sip) {
                state.feed = feed;
            }
        }
    }
    if let Some(source) = file
        .market_data
        .as_deref()
        .and_then(MarketDataSource::parse)
    {
        state.market_data = source;
    }
    if let Some(refresh_secs) = file.refresh_secs {
        if REFRESH_OPTIONS.contains(&refresh_secs) {
            state.refresh_secs = refresh_secs;
        }
    }
    if let Some(secs) = file.account_refresh_secs {
        if ACCOUNT_REFRESH_OPTIONS.contains(&secs) {
            state.account_refresh_secs = secs;
        }
    }
    if let Some(secs) = file.quote_refresh_secs {
        if QUOTE_REFRESH_OPTIONS.contains(&secs) {
            state.quote_refresh_secs = secs;
        }
    }
    if let Some(auto) = file.chart_auto_scale {
        state.chart_auto_scale = auto;
    }
    if let Some(extended) = file.chart_extended_hours {
        state.chart_extended_hours = extended;
    }
    state.chart_style = file.chart_style.sanitized();
    if let Some(view) = file.view {
        state.view = match view.trim().to_ascii_lowercase().as_str() {
            "equity" => ChartView::Equity,
            _ => ChartView::Chart,
        };
    }
    if let Some(range) = file.equity_range {
        if range.trim().eq_ignore_ascii_case("custom") {
            let start = file
                .equity_start
                .as_deref()
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok());
            let end = file
                .equity_end
                .as_deref()
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok());
            if let (Some(start), Some(end)) = (start, end) {
                let custom = EquityRange::Custom { start, end };
                if custom.is_valid() {
                    state.equity_range = custom;
                }
            }
        } else if let Ok(range) = range.parse::<PortfolioRange>() {
            state.equity_range = EquityRange::preset(range);
        }
    }
    if let Some(adjust) = file.equity_adjust_cashflows {
        state.equity_adjust_cashflows = adjust;
    }
    if let Some(extended) = file.equity_extended_hours {
        state.equity_extended_hours = extended;
    }
    if let Some(scale) = file.text_scale {
        if TEXT_SCALES.contains(&scale) {
            state.text_scale = scale;
        }
    }
    if let Some(show_stats) = file.equity_show_stats {
        state.equity_show_stats = show_stats;
    }
    if let Some(percent) = file.equity_percent_view {
        state.equity_percent_view = percent;
    }
    if let Some(benchmark) = file.equity_benchmark {
        state.equity_benchmark = benchmark;
    }
    if let Some(keybinds) = file.keybinds.as_ref() {
        state.keybinds = Keybinds::from_map(keybinds);
    }
    if let Some(theme) = file.theme.filter(|value| !value.trim().is_empty()) {
        state.theme = theme;
    }
    if let Some(look) = file.look.as_deref().and_then(Look::parse) {
        state.look = look;
    }
    state.layout = match file.layout {
        Some(layout) => layout.sanitized(),
        None => LayoutPrefs::first_run(state.look == Look::TradingView),
    };
    state.font = file
        .font
        .as_deref()
        .and_then(FontPreset::parse)
        .unwrap_or_default();
    state.numeric_font = file
        .numeric_font
        .as_deref()
        .and_then(NumericFont::parse)
        .unwrap_or_default();
    state.logo_provider = file
        .logo_provider
        .as_deref()
        .and_then(LogoProvider::parse)
        .unwrap_or_default();
    state.watch_columns = file.watch_columns.sanitized();
    state.watch_flash = file.watch_flash.unwrap_or(true);
    let mut indicators = file.indicators;
    for warning in alpa_pine::sanitize(&mut indicators) {
        warn!(warning = %warning, "script indicator");
    }
    let normalized = alpa_indicators::normalize(indicators);
    for warning in &normalized.warnings {
        warn!(warning = %warning, "indicator configuration");
    }
    state.indicators = normalized.indicators;
    if let Some(news) = file.news {
        state.news = news.normalize();
    }
    state.screens = normalize_screens(file.screens);
    state.screener_provider = file
        .screener_provider
        .as_deref()
        .and_then(ScreenProvider::parse)
        .unwrap_or_default();
    state.local_fundamentals = file
        .local_fundamentals
        .as_deref()
        .and_then(FundamentalsSource::parse)
        .unwrap_or_default();
    state
}

#[allow(clippy::too_many_arguments)]
pub fn save(
    options: &ResolveOptions,
    watchlists: &[Watchlist],
    selected: &str,
    timeframe: Timeframe,
    feed: Feed,
    market_data: MarketDataSource,
    refresh_secs: u64,
    account_refresh_secs: u64,
    quote_refresh_secs: u64,
    chart_auto_scale: bool,
    chart_extended_hours: bool,
    view: ChartView,
    equity_range: EquityRange,
    equity_adjust_cashflows: bool,
    equity_extended_hours: bool,
    text_scale: u16,
    equity_view: EquityViewPrefs,
    keybinds: &Keybinds,
    theme: &str,
    look: Look,
    font: FontPreset,
    numeric_font: NumericFont,
    logo_provider: LogoProvider,
    watch_columns: WatchColumns,
    watch_flash: bool,
    indicators: &[IndicatorConfig],
    news: &NewsPrefs,
    screens: &[SavedScreen],
    screener_provider: ScreenProvider,
    local_fundamentals: FundamentalsSource,
    chart_style: super::chart_style::ChartStyle,
    layout: LayoutPrefs,
) -> Result<(), String> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.ensure().map_err(|error| error.to_string())?;

    let mut watchlists = normalize_watchlists(watchlists.to_vec());
    if watchlists.is_empty() {
        watchlists = default_watchlists();
    }
    let selected = clean_symbol(selected).unwrap_or_else(|| {
        watchlists
            .iter()
            .flat_map(|list| list.symbols.iter())
            .next()
            .cloned()
            .unwrap_or_else(|| DEFAULT_SYMBOL.to_string())
    });

    let timeframe = if SUPPORTED_TIMEFRAMES.contains(&timeframe) {
        timeframe
    } else {
        DEFAULT_TIMEFRAME
    };
    let feed = if matches!(feed, Feed::Iex | Feed::Sip) {
        feed
    } else {
        Feed::Iex
    };
    let refresh_secs = if REFRESH_OPTIONS.contains(&refresh_secs) {
        refresh_secs
    } else {
        30
    };
    let account_refresh_secs = if ACCOUNT_REFRESH_OPTIONS.contains(&account_refresh_secs) {
        account_refresh_secs
    } else {
        10
    };
    let quote_refresh_secs = if QUOTE_REFRESH_OPTIONS.contains(&quote_refresh_secs) {
        quote_refresh_secs
    } else {
        60
    };
    let (equity_range, equity_start, equity_end) = match equity_range {
        EquityRange::Preset { range } => (range.as_str().to_string(), None, None),
        EquityRange::Custom { start, end } if start <= end => (
            "custom".to_string(),
            Some(start.format("%Y-%m-%d").to_string()),
            Some(end.format("%Y-%m-%d").to_string()),
        ),
        _ => ("1M".to_string(), None, None),
    };
    let file = UiFile {
        watchlists,
        watchlist: Vec::new(),
        selected: Some(selected),
        timeframe: Some(timeframe.as_api().to_string()),
        feed: Some(feed.as_api().to_string()),
        market_data: Some(market_data.as_str().to_string()),
        refresh_secs: Some(refresh_secs),
        account_refresh_secs: Some(account_refresh_secs),
        quote_refresh_secs: Some(quote_refresh_secs),
        chart_auto_scale: Some(chart_auto_scale),
        chart_extended_hours: Some(chart_extended_hours),
        chart_style,
        view: Some(view.as_str().to_string()),
        equity_range: Some(equity_range),
        equity_start,
        equity_end,
        equity_adjust_cashflows: Some(equity_adjust_cashflows),
        equity_extended_hours: Some(equity_extended_hours),
        text_scale: Some(text_scale),
        equity_show_stats: Some(equity_view.show_stats),
        equity_percent_view: Some(equity_view.percent),
        equity_benchmark: Some(equity_view.benchmark),
        keybinds: Some(keybinds.to_map()),
        theme: Some(theme.to_string()),
        look: Some(look.as_str().to_string()),
        font: Some(font.as_str().to_string()),
        numeric_font: Some(numeric_font.as_str().to_string()),
        logo_provider: Some(logo_provider.as_str().to_string()),
        watch_columns: watch_columns.sanitized(),
        watch_flash: Some(watch_flash),
        layout: Some(layout.sanitized()),
        indicators: alpa_indicators::normalize(indicators.to_vec()).indicators,
        news: Some(news.clone().normalize()),
        screens: normalize_screens(screens.to_vec()),
        screener_provider: Some(screener_provider.as_str().to_string()),
        local_fundamentals: Some(local_fundamentals.as_str().to_string()),
    };
    let body = toml::to_string(&file).map_err(|error| error.to_string())?;
    let path = paths.root().join("ui.toml");
    write_atomic(&path, body.as_bytes()).map_err(|error| error.to_string())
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

fn load_watchlists(file: &UiFile) -> Vec<Watchlist> {
    let mut lists = if !file.watchlists.is_empty() {
        normalize_watchlists(file.watchlists.clone())
    } else {
        let legacy = normalize(file.watchlist.clone());
        if legacy.is_empty() {
            Vec::new()
        } else {
            vec![Watchlist::new(0, "Main", legacy)]
        }
    };
    if lists.is_empty() {
        lists = default_watchlists();
    }
    for (index, list) in lists.iter_mut().enumerate() {
        list.id = index as u64;
    }
    lists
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
