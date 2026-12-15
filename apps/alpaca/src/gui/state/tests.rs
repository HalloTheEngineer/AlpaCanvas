use super::*;

mod fundamentals;
mod look;
mod prefs;
use crate::gui::chart_style::{CandleStyle, ChartStyle, GridStyle};
use crate::gui::keybinds::{Action, Binding};
use alpa_client::{Backend, EnvSnapshot};
use alpa_domain::{
    FilterOp, SavedScreen, ScreenField, ScreenFilter, ScreenProvider, ScreenQuery, ScreenSort,
    ScreenValue,
};
use std::path::PathBuf;

fn options(dir: &std::path::Path) -> ResolveOptions {
    ResolveOptions {
        profile: None,
        config_dir: Some(PathBuf::from(dir)),
        backend: Backend::File,
        env: EnvSnapshot::default(),
    }
}

fn list(name: &str, symbols: &[&str]) -> Watchlist {
    Watchlist::new(
        0,
        name,
        symbols.iter().map(|symbol| symbol.to_string()).collect(),
    )
}

#[test]
fn round_trips_watchlist_selection_and_timeframe() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &["SPY", "QQQ", "AAPL"])],
        "QQQ",
        Timeframe::Hour1,
        Feed::Sip,
        MarketDataSource::TradingView,
        60,
        20,
        120,
        false,
        false,
        ChartView::Equity,
        EquityRange::Custom {
            start: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
        },
        true,
        true,
        125,
        EquityViewPrefs {
            show_stats: true,
            percent: true,
            benchmark: true,
        },
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();

    let state = load(&options);
    assert_eq!(state.watchlists[0].name, "Main");
    assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ", "AAPL"]);
    assert_eq!(state.selected, "QQQ");
    assert_eq!(state.timeframe, Timeframe::Hour1);
    assert_eq!(state.feed, Feed::Sip);
    assert_eq!(state.market_data, MarketDataSource::TradingView);
    assert_eq!(state.refresh_secs, 60);
    assert_eq!(state.account_refresh_secs, 20);
    assert_eq!(state.quote_refresh_secs, 120);
    assert!(!state.chart_auto_scale);
    assert!(!state.chart_extended_hours);
    assert_eq!(state.view, ChartView::Equity);
    assert_eq!(
        state.equity_range,
        EquityRange::Custom {
            start: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
        }
    );
    assert!(state.equity_adjust_cashflows);
    assert!(state.equity_extended_hours);
    assert_eq!(state.text_scale, 125);
    assert!(state.equity_show_stats);
    assert!(state.equity_percent_view);
    assert!(state.equity_benchmark);
}

#[test]
fn round_trips_multiple_named_watchlists() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[
            list("Main", &["SPY", "QQQ"]),
            list("Growth", &["NVDA", "AMD"]),
        ],
        "NVDA",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        ChartStyle {
            candle: CandleStyle::Hollow,
            wick_width: 2,
            grid: GridStyle::Dashed,
            volume: false,
            volume_opacity: 50,
            extended_opacity: 30,
        },
    )
    .unwrap();
    let raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(raw.contains("[[watchlists]]"));
    assert!(!raw.contains("watchlist ="));
    assert!(raw.contains("[chart_style]"));
    assert!(raw.contains("candle = \"hollow\""));

    let state = load(&options);
    assert_eq!(state.watchlists.len(), 2);
    assert_eq!(state.watchlists[0].name, "Main");
    assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ"]);
    assert_eq!(state.watchlists[1].name, "Growth");
    assert_eq!(state.watchlists[1].symbols, vec!["NVDA", "AMD"]);
    assert_eq!(state.selected, "NVDA");
    assert_eq!(state.chart_style.candle, CandleStyle::Hollow);
    assert_eq!(state.chart_style.wick_width, 2);
    assert_eq!(state.chart_style.grid, GridStyle::Dashed);
    assert!(!state.chart_style.volume);
    assert_eq!(state.chart_style.volume_opacity, 50);
    assert_eq!(state.chart_style.extended_opacity, 30);
}

#[test]
fn loads_custom_keybinds_and_ignores_unknown_actions() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(
        dir.path().join("ui.toml"),
        "[keybinds]\n\"chart.fit\" = [\"Ctrl+G\"]\n\"unknown.action\" = [\"X\"]\n",
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.keybinds.display(Action::FitChart), "Ctrl+G");
    assert_eq!(state.keybinds.display(Action::Search), "Ctrl+F, /");
}

#[test]
fn round_trips_custom_keybinds() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let mut keybinds = Keybinds::default();
    keybinds
        .set_binding(Action::FitChart, Binding::parse("Ctrl+G").unwrap())
        .unwrap();
    save(
        &options,
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Min5,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &keybinds,
        "catppuccin-mocha",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.keybinds.display(Action::FitChart), "Ctrl+G");
    assert_eq!(state.theme, "catppuccin-mocha");
}

#[test]
fn legacy_watchlist_migrates_to_main_list() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(
        dir.path().join("ui.toml"),
        r#"watchlist = ["spy", "QQQ", "QQQ"]
selected = "SPY"
"#,
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.watchlists.len(), 1);
    assert_eq!(state.watchlists[0].name, "Main");
    assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ"]);
}

#[test]
fn empty_and_duplicate_list_names_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[
            list("Main", &["SPY"]),
            list("main", &["QQQ"]),
            list("   ", &["AAPL"]),
            list("Growth", &["NVDA"]),
        ],
        "SPY",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.watchlists.len(), 2);
    assert_eq!(state.watchlists[0].name, "Main");
    assert_eq!(state.watchlists[1].name, "Growth");
}

#[test]
fn malformed_state_falls_back_to_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(dir.path().join("ui.toml"), "not = [valid").unwrap();
    let state = load(&options);
    assert_eq!(state.watchlists, UiState::default().watchlists);
    assert_eq!(state.selected, DEFAULT_SYMBOL);
    assert_eq!(state.timeframe, DEFAULT_TIMEFRAME);
}

#[test]
fn invalid_and_duplicate_symbols_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &[" spy ", "SPY", "BAD SYMBOL", "BTC/USD", ""])],
        "SPY",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.watchlists[0].symbols, vec!["SPY", "BTC/USD"]);
}

#[test]
fn legacy_crypto_dash_symbols_are_normalized() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &["BTC-USD", "BRK-B", "ETH-USDT"])],
        "BTC-USD",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(
        state.watchlists[0].symbols,
        vec!["BTC/USD", "BRK-B", "ETH/USDT"]
    );
    assert_eq!(state.selected, "BTC/USD");
}

#[test]
fn selection_outside_watchlists_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &["SPY", "QQQ"])],
        "AAPL",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.selected, "AAPL");
}

#[test]
fn invalid_selection_falls_back_to_first_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &["SPY", "QQQ"])],
        "BAD SYMBOL",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.selected, "SPY");
}

#[test]
fn unsupported_timeframe_falls_back_to_default() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Week1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.timeframe, DEFAULT_TIMEFRAME);
}

#[test]
fn unsupported_feed_and_cadence_fall_back_to_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(
        dir.path().join("ui.toml"),
        r#"watchlist = ["SPY"]
selected = "SPY"
feed = "otc"
refresh_secs = 7
account_refresh_secs = 7
quote_refresh_secs = 7
view = "garbage"
equity_range = "9Y"
"#,
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.feed, Feed::Iex);
    assert_eq!(state.refresh_secs, 30);
    assert_eq!(state.account_refresh_secs, 10);
    assert_eq!(state.quote_refresh_secs, 60);
    assert!(state.chart_extended_hours);
    assert_eq!(state.view, ChartView::Chart);
    assert_eq!(state.equity_range, EquityRange::default());
}

#[test]
fn invalid_custom_range_falls_back_to_default() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(
        dir.path().join("ui.toml"),
        r#"watchlist = ["SPY"]
selected = "SPY"
equity_range = "custom"
equity_start = "2026-02-01"
equity_end = "2026-01-01"
equity_adjust_cashflows = true
equity_extended_hours = true
"#,
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.equity_range, EquityRange::default());
    assert!(state.equity_adjust_cashflows);
    assert!(state.equity_extended_hours);
}

#[cfg(unix)]
#[test]
fn state_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let mode = std::fs::metadata(dir.path().join("ui.toml"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn round_trips_indicator_configs_and_skips_invalid_entries() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let indicator = IndicatorConfig {
        id: "ema-21".to_string(),
        params: alpa_indicators::IndicatorParams::Ema { period: 21 },
        label: None,
        color: Some("#89b4fa".to_string()),
        width: 2.0,
        visible: true,
        plots: vec![alpa_indicators::PlotConfig {
            color: Some("#f38ba8".to_string()),
            width: Some(2.5),
            visible: Some(true),
        }],
    };
    save(
        &options,
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Min5,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        std::slice::from_ref(&indicator),
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.indicators, vec![indicator]);

    let mut raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    raw.push_str(
        r#"
[[indicators]]
id = "broken"
kind = "rsi"
period = 1
"#,
    );
    std::fs::write(dir.path().join("ui.toml"), raw).unwrap();
    let state = load(&options);
    assert_eq!(state.indicators.len(), 1);
    assert_eq!(state.indicators[0].id, "ema-21");
}

#[test]
fn round_trips_saved_screens() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let screen = SavedScreen {
        name: "Large caps".to_string(),
        provider: alpa_domain::ScreenProvider::TradingView,
        query: ScreenQuery {
            filters: vec![ScreenFilter {
                field: ScreenField::MarketCap,
                op: FilterOp::Greater,
                value: ScreenValue::number(1e9),
            }],
            sort: ScreenSort {
                field: ScreenField::Pe,
                descending: false,
            },
            limit: 50,
            offset: 0,
        },
    };
    save(
        &options,
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        std::slice::from_ref(&screen),
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.screens.len(), 1);
    assert_eq!(state.screens[0].name, "Large caps");
    assert_eq!(state.screens[0].query, screen.query);
    let raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(raw.contains("Large caps"));
    assert!(raw.contains("market_cap"));
}

#[test]
fn saved_screens_are_capped_and_deduplicated() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let screens = (0..(MAX_SAVED_SCREENS + 3))
        .map(|index| SavedScreen {
            name: format!("Screen {index}"),
            query: ScreenQuery::default(),
            provider: alpa_domain::ScreenProvider::TradingView,
        })
        .collect::<Vec<_>>();
    save(
        &options,
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        true,
        ChartView::Chart,
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        "dark",
        Look::Classic,
        FontPreset::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        &[],
        &NewsPrefs::default(),
        &screens,
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.screens.len(), MAX_SAVED_SCREENS);
    let names = state
        .screens
        .iter()
        .map(|screen| screen.name.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let unique = names.iter().collect::<std::collections::HashSet<_>>();
    assert_eq!(names.len(), unique.len());
}
