use super::*;

#[test]
fn local_fundamentals_default_to_off_and_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    // A state file written before 0.42.0 has no key and stays off.
    fs::write(dir.path().join("ui.toml"), "timeframe = \"1Day\"\n").unwrap();
    let state = load(&options);
    assert_eq!(state.local_fundamentals, FundamentalsSource::None);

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
            local_fundamentals: FundamentalsSource::TradingView,
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.local_fundamentals, FundamentalsSource::TradingView);
    let raw = fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(
        raw.contains("local_fundamentals = \"tradingview\""),
        "{raw}"
    );

    assert_eq!(
        FundamentalsSource::parse("nope"),
        None,
        "unknown values fall back to off on load"
    );
    // A malformed value never enables an unofficial network source.
    fs::write(
        dir.path().join("ui.toml"),
        "local_fundamentals = \"bogus\"\n",
    )
    .unwrap();
    assert_eq!(load(&options).local_fundamentals, FundamentalsSource::None);
}
