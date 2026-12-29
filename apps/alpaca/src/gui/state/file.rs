//! Persisted desktop state file: schema, loading, and defaults.

use super::*;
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
    chart_log_scale: bool,
    chart_extended_hours: bool,
    motion: MotionPrefs,
    view: ChartView,
    equity_range: EquityRange,
    equity_adjust_cashflows: bool,
    equity_extended_hours: bool,
    text_scale: u16,
    font_apply_all: bool,
    ui_scale: u16,
    equity_view: EquityViewPrefs,
    keybinds: &Keybinds,
    recent_tab_switching: bool,
    theme: &str,
    look: Look,
    font: FontPreset,
    numeric_font: NumericFont,
    logo_provider: LogoProvider,
    watch_columns: WatchColumns,
    watch_flash: bool,
    watch_sort: WatchSort,
    indicators: &[IndicatorConfig],
    news: &NewsPrefs,
    screens: &[SavedScreen],
    screener_provider: ScreenProvider,
    local_fundamentals: FundamentalsSource,
    chart_style: crate::gui::chart_style::ChartStyle,
    layout: LayoutPrefs,
    chart_candle_offset: i64,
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
        chart_log_scale: Some(chart_log_scale),
        chart_extended_hours: Some(chart_extended_hours),
        chart_candle_offset: Some(chart_candle_offset.max(0)),
        motion,
        chart_style,
        view: Some(view.as_str().to_string()),
        equity_range: Some(equity_range),
        equity_start,
        equity_end,
        equity_adjust_cashflows: Some(equity_adjust_cashflows),
        equity_extended_hours: Some(equity_extended_hours),
        text_scale: Some(text_scale),
        font_apply_all: Some(font_apply_all),
        ui_scale: Some(if UI_SCALES.contains(&ui_scale) {
            ui_scale
        } else {
            100
        }),
        equity_show_stats: Some(equity_view.show_stats),
        equity_percent_view: Some(equity_view.percent),
        equity_benchmark: Some(equity_view.benchmark),
        keybinds: Some(keybinds.to_map()),
        recent_tab_switching: Some(recent_tab_switching),
        theme: Some(theme.to_string()),
        look: Some(look.as_str().to_string()),
        font: Some(font.as_str().to_string()),
        numeric_font: Some(numeric_font.as_str().to_string()),
        logo_provider: Some(logo_provider.as_str().to_string()),
        watch_columns: watch_columns.sanitized(),
        watch_flash: Some(watch_flash),
        watch_sort: Some(watch_sort.field.as_str().to_string()),
        watch_sort_descending: Some(watch_sort.descending),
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
