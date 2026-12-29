//! The state file itself: permissions, feed and cadence fallbacks, custom
//! ranges, and indicator round-trips.

use super::*;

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
        &Snapshot {
            watchlists: &[list("Main", &["SPY"])],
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
            indicators: std::slice::from_ref(&indicator),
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
