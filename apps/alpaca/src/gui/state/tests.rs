use super::*;

use crate::gui::watch_sort::WatchSortField;
use alpa_client::ResolveOptions;
use alpa_domain::PortfolioRange;
use chrono::NaiveDate;

mod file;
mod fundamentals;
mod layout;
mod look;
mod prefs;
mod screens;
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
        &Snapshot {
            watchlists: &[list("Main", &["SPY", "QQQ", "AAPL"])],
            selected: "QQQ",
            timeframe: Timeframe::Hour1,
            feed: Feed::Sip,
            market_data: MarketDataSource::TradingView,
            refresh_secs: 60,
            account_refresh_secs: 20,
            quote_refresh_secs: 120,
            chart_auto_scale: false,
            chart_log_scale: false,
            chart_extended_hours: false,
            motion: MotionPrefs::default(),
            view: ChartView::Equity,
            equity_range: EquityRange::Custom {
                start: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
            },
            equity_adjust_cashflows: true,
            equity_extended_hours: true,
            text_scale: 125,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs {
                show_stats: true,
                percent: true,
                benchmark: true,
            },
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 12,
        },
    )
    .unwrap();

    let state = load(&options);
    assert_eq!(state.watchlists[0].name, "Main");
    assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ", "AAPL"]);
    assert_eq!(state.chart_candle_offset, 12);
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
        &Snapshot {
            watchlists: &[
                list("Main", &["SPY", "QQQ"]),
                list("Growth", &["NVDA", "AMD"]),
            ],
            selected: "NVDA",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: ChartStyle {
                candle: CandleStyle::Hollow,
                wick_width: 2,
                grid: GridStyle::Dashed,
                volume: false,
                volume_opacity: 50,
                extended_opacity: 30,
                volume_profile: Default::default(),
            },
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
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
fn candle_offset_defaults_to_zero_and_rejects_negative_values() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    assert_eq!(load(&options).chart_candle_offset, 0);

    std::fs::write(dir.path().join("ui.toml"), "chart_candle_offset = -9\n").unwrap();
    assert_eq!(load(&options).chart_candle_offset, 0);

    std::fs::write(
        dir.path().join("ui.toml"),
        "chart_candle_offset = 1000000\n",
    )
    .unwrap();
    assert_eq!(load(&options).chart_candle_offset, 1_000_000);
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
        &Snapshot {
            watchlists: &[list("Main", &["SPY"])],
            selected: "SPY",
            timeframe: Timeframe::Min5,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &keybinds,
            recent_tab_switching: false,
            theme: "catppuccin-mocha",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
        &Snapshot {
            watchlists: &[
                list("Main", &["SPY"]),
                list("main", &["QQQ"]),
                list("   ", &["AAPL"]),
                list("Growth", &["NVDA"]),
            ],
            selected: "SPY",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
        &Snapshot {
            watchlists: &[list("Main", &[" spy ", "SPY", "BAD SYMBOL", "BTC/USD", ""])],
            selected: "SPY",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
        &Snapshot {
            watchlists: &[list("Main", &["BTC-USD", "BRK-B", "ETH-USDT"])],
            selected: "BTC-USD",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
        &Snapshot {
            watchlists: &[list("Main", &["SPY", "QQQ"])],
            selected: "AAPL",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
        &Snapshot {
            watchlists: &[list("Main", &["SPY", "QQQ"])],
            selected: "BAD SYMBOL",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
        &Snapshot {
            watchlists: &[list("Main", &["SPY"])],
            selected: "SPY",
            timeframe: Timeframe::Week1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::preset(PortfolioRange::Month),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.timeframe, DEFAULT_TIMEFRAME);
}
