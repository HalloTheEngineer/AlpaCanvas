use super::*;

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
            screens: std::slice::from_ref(&screen),
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
            screens: &screens,
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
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
