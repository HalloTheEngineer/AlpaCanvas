//! Persisted desktop state file: schema, loading, and defaults.

use super::{
    clean_symbol, default_watchlists, normalize, normalize_screens, normalize_watchlists,
    write_atomic, ChartView, EquityViewPrefs, FontPreset, FundamentalsSource, LayoutPrefs,
    LogoProvider, Look, MarketDataSource, NumericFont, UiState, WatchColumns, Watchlist,
    ACCOUNT_REFRESH_OPTIONS, QUOTE_REFRESH_OPTIONS, REFRESH_OPTIONS, SUPPORTED_TIMEFRAMES,
    TEXT_SCALES, UI_SCALES,
};
use crate::gui::engine::{DEFAULT_SYMBOL, DEFAULT_TIMEFRAME};
use crate::gui::keybinds::Keybinds;
use crate::gui::motion::MotionPrefs;
use crate::gui::news::NewsPrefs;
use crate::gui::watch_sort::{WatchSort, WatchSortField};
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::{EquityRange, Feed, PortfolioRange, SavedScreen, ScreenProvider, Timeframe};
use alpa_indicators::IndicatorConfig;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::fs;
use tracing::warn;

use std::io;

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct UiFile {
    #[serde(default)]
    pub(super) watchlists: Vec<Watchlist>,
    /// Legacy single watchlist, migrated to a list named "Main".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) watchlist: Vec<String>,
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
    chart_log_scale: Option<bool>,
    #[serde(default)]
    chart_extended_hours: Option<bool>,
    chart_candle_offset: Option<i64>,
    #[serde(default)]
    motion: MotionPrefs,
    #[serde(default)]
    chart_style: crate::gui::chart_style::ChartStyle,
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
    font_apply_all: Option<bool>,
    #[serde(default)]
    ui_scale: Option<u16>,
    #[serde(default)]
    equity_show_stats: Option<bool>,
    #[serde(default)]
    equity_percent_view: Option<bool>,
    #[serde(default)]
    equity_benchmark: Option<bool>,
    #[serde(default)]
    keybinds: Option<std::collections::BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    recent_tab_switching: Option<bool>,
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
    #[serde(default)]
    watch_sort: Option<String>,
    #[serde(default)]
    watch_sort_descending: Option<bool>,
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
    if let Some(log) = file.chart_log_scale {
        state.chart_log_scale = log;
    }
    state.motion = file.motion;
    if let Some(extended) = file.chart_extended_hours {
        state.chart_extended_hours = extended;
    }
    if let Some(offset) = file.chart_candle_offset {
        state.chart_candle_offset = offset.max(0);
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
    state.font_apply_all = file.font_apply_all.unwrap_or(false);
    if let Some(scale) = file.ui_scale {
        if UI_SCALES.contains(&scale) {
            state.ui_scale = scale;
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
    state.recent_tab_switching = file.recent_tab_switching.unwrap_or(false);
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
    state.watch_sort = WatchSort {
        field: file
            .watch_sort
            .as_deref()
            .and_then(WatchSortField::parse)
            .unwrap_or_default(),
        descending: file.watch_sort_descending.unwrap_or(true),
    };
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

/// Everything `ui.toml` records, named.
///
/// `save` took forty positional arguments, so swapping two of the same type
/// compiled silently. The caller fills this struct instead.
pub struct Snapshot<'a> {
    pub watchlists: &'a [Watchlist],
    pub selected: &'a str,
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
    pub motion: MotionPrefs,
    pub chart_style: crate::gui::chart_style::ChartStyle,
    pub view: ChartView,
    pub equity_range: EquityRange,
    pub equity_view: EquityViewPrefs,
    pub equity_adjust_cashflows: bool,
    pub equity_extended_hours: bool,
    pub text_scale: u16,
    pub font_apply_all: bool,
    pub ui_scale: u16,
    pub keybinds: &'a Keybinds,
    pub recent_tab_switching: bool,
    pub theme: &'a str,
    pub look: Look,
    pub font: FontPreset,
    pub numeric_font: NumericFont,
    pub logo_provider: LogoProvider,
    pub watch_columns: WatchColumns,
    pub watch_flash: bool,
    pub watch_sort: WatchSort,
    pub indicators: &'a [IndicatorConfig],
    pub news: &'a NewsPrefs,
    pub screens: &'a [SavedScreen],
    pub screener_provider: ScreenProvider,
    pub local_fundamentals: FundamentalsSource,
    pub layout: LayoutPrefs,
}

/// Why `ui.toml` could not be written.
pub use crate::gui::storage::Error as SaveError;

pub fn save(options: &ResolveOptions, snapshot: &Snapshot<'_>) -> Result<(), SaveError> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths
        .ensure()
        .map_err(crate::gui::storage::Error::directory)?;

    let mut lists = normalize_watchlists(snapshot.watchlists.to_vec());
    if lists.is_empty() {
        lists = default_watchlists();
    }
    let selected = clean_symbol(snapshot.selected).unwrap_or_else(|| {
        lists
            .iter()
            .flat_map(|list| list.symbols.iter())
            .next()
            .cloned()
            .unwrap_or_else(|| DEFAULT_SYMBOL.to_string())
    });

    let timeframe = if SUPPORTED_TIMEFRAMES.contains(&snapshot.timeframe) {
        snapshot.timeframe
    } else {
        DEFAULT_TIMEFRAME
    };
    let feed = if matches!(snapshot.feed, Feed::Iex | Feed::Sip) {
        snapshot.feed
    } else {
        Feed::Iex
    };
    let refresh_secs = if REFRESH_OPTIONS.contains(&snapshot.refresh_secs) {
        snapshot.refresh_secs
    } else {
        30
    };
    let account_refresh_secs = if ACCOUNT_REFRESH_OPTIONS.contains(&snapshot.account_refresh_secs) {
        snapshot.account_refresh_secs
    } else {
        10
    };
    let quote_refresh_secs = if QUOTE_REFRESH_OPTIONS.contains(&snapshot.quote_refresh_secs) {
        snapshot.quote_refresh_secs
    } else {
        60
    };
    let (equity_range, equity_start, equity_end) = match snapshot.equity_range {
        EquityRange::Preset { range } => (range.as_str().to_string(), None, None),
        EquityRange::Custom { start, end } if start <= end => (
            "custom".to_string(),
            Some(start.format("%Y-%m-%d").to_string()),
            Some(end.format("%Y-%m-%d").to_string()),
        ),
        _ => ("1M".to_string(), None, None),
    };
    let file = UiFile {
        watchlists: lists,
        watchlist: Vec::new(),
        selected: Some(selected),
        timeframe: Some(timeframe.as_api().to_string()),
        feed: Some(feed.as_api().to_string()),
        market_data: Some(snapshot.market_data.as_str().to_string()),
        refresh_secs: Some(refresh_secs),
        account_refresh_secs: Some(account_refresh_secs),
        quote_refresh_secs: Some(quote_refresh_secs),
        chart_auto_scale: Some(snapshot.chart_auto_scale),
        chart_log_scale: Some(snapshot.chart_log_scale),
        chart_extended_hours: Some(snapshot.chart_extended_hours),
        chart_candle_offset: Some(snapshot.chart_candle_offset.max(0)),
        motion: snapshot.motion,
        chart_style: snapshot.chart_style,
        view: Some(snapshot.view.as_str().to_string()),
        equity_range: Some(equity_range),
        equity_start,
        equity_end,
        equity_adjust_cashflows: Some(snapshot.equity_adjust_cashflows),
        equity_extended_hours: Some(snapshot.equity_extended_hours),
        text_scale: Some(snapshot.text_scale),
        font_apply_all: Some(snapshot.font_apply_all),
        ui_scale: Some(if UI_SCALES.contains(&snapshot.ui_scale) {
            snapshot.ui_scale
        } else {
            100
        }),
        equity_show_stats: Some(snapshot.equity_view.show_stats),
        equity_percent_view: Some(snapshot.equity_view.percent),
        equity_benchmark: Some(snapshot.equity_view.benchmark),
        keybinds: Some(snapshot.keybinds.to_map()),
        recent_tab_switching: Some(snapshot.recent_tab_switching),
        theme: Some(snapshot.theme.to_string()),
        look: Some(snapshot.look.as_str().to_string()),
        font: Some(snapshot.font.as_str().to_string()),
        numeric_font: Some(snapshot.numeric_font.as_str().to_string()),
        logo_provider: Some(snapshot.logo_provider.as_str().to_string()),
        watch_columns: snapshot.watch_columns.clone().sanitized(),
        watch_flash: Some(snapshot.watch_flash),
        watch_sort: Some(snapshot.watch_sort.field.as_str().to_string()),
        watch_sort_descending: Some(snapshot.watch_sort.descending),
        layout: Some(snapshot.layout.clone().sanitized()),
        indicators: alpa_indicators::normalize(snapshot.indicators.to_vec()).indicators,
        news: Some(snapshot.news.clone().normalize()),
        screens: normalize_screens(snapshot.screens.to_vec()),
        screener_provider: Some(snapshot.screener_provider.as_str().to_string()),
        local_fundamentals: Some(snapshot.local_fundamentals.as_str().to_string()),
    };
    let body = toml::to_string(&file)
        .map_err(|error| crate::gui::storage::Error::encode("ui.toml", error))?;
    let path = paths.root().join("ui.toml");
    write_atomic(&path, body.as_bytes())
        .map_err(|error| crate::gui::storage::Error::write(&path, error))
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

#[cfg(test)]
mod catalog_contract {
    use super::*;
    use crate::settings::Catalog;

    #[test]
    fn the_command_line_catalog_reads_what_the_shell_writes() {
        let file = UiFile {
            watchlists: vec![
                Watchlist {
                    id: 1,
                    name: "Main".to_string(),
                    symbols: vec!["SPY".to_string(), "AAPL".to_string()],
                },
                Watchlist {
                    id: 2,
                    name: "AI".to_string(),
                    symbols: vec!["NVDA".to_string()],
                },
            ],
            layout: Some(LayoutPrefs {
                selected_list: "AI".to_string(),
                ..LayoutPrefs::default()
            }),
            market_data: Some("tradingview".to_string()),
            ..UiFile::default()
        };
        let raw = toml::to_string(&file).expect("the shell serializes its state");
        let catalog = Catalog::parse(&raw).expect("the command line reads it");
        assert_eq!(
            catalog.select(None).expect("the open list"),
            ("AI".to_string(), vec!["NVDA".to_string()])
        );
        assert_eq!(catalog.market_data(), "tradingview");
        assert_eq!(
            catalog.select(Some("Main")).expect("a named list"),
            (
                "Main".to_string(),
                vec!["SPY".to_string(), "AAPL".to_string()]
            )
        );
    }
}
