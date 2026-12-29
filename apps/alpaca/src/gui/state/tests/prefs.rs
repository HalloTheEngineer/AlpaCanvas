use super::*;

#[test]
fn font_and_logo_preferences_parse_and_default() {
    assert_eq!(FontPreset::default(), FontPreset::Inter);
    assert_eq!(
        FontPreset::parse("JetBrains Mono"),
        Some(FontPreset::JetBrainsMono)
    );
    assert_eq!(
        FontPreset::parse("jetbrains"),
        Some(FontPreset::JetBrainsMono)
    );
    assert_eq!(FontPreset::parse("system"), Some(FontPreset::System));
    assert_eq!(
        FontPreset::parse("IBM Plex Sans"),
        Some(FontPreset::IbmPlexSans)
    );
    assert_eq!(
        FontPreset::parse("source sans"),
        Some(FontPreset::SourceSans3)
    );
    assert_eq!(FontPreset::parse("geist sans"), Some(FontPreset::GeistSans));
    assert_eq!(FontPreset::parse("nope"), None);
    assert_eq!(FontPreset::ALL.len(), 6);
    assert_eq!(FontPreset::Inter.ui_family(), Some("Inter"));
    assert_eq!(NumericFont::default(), NumericFont::JetBrainsMono);
    assert_eq!(
        NumericFont::parse("match interface"),
        Some(NumericFont::MatchInterface)
    );
    assert_eq!(
        NumericFont::parse("system-mono"),
        Some(NumericFont::SystemMono)
    );
    assert_eq!(
        NumericFont::parse("IBM Plex Mono"),
        Some(NumericFont::IbmPlexMono)
    );
    assert_eq!(NumericFont::parse("fira code"), Some(NumericFont::FiraCode));
    assert_eq!(
        NumericFont::parse("Source Code Pro"),
        Some(NumericFont::SourceCodePro)
    );
    assert_eq!(
        NumericFont::parse("Geist Mono"),
        Some(NumericFont::GeistMono)
    );
    assert_eq!(NumericFont::ALL.len(), 7);
    assert_eq!(LogoProvider::default(), LogoProvider::Elbstream);
    assert_eq!(LogoProvider::parse("tv"), Some(LogoProvider::TradingView));
    assert_eq!(
        LogoProvider::parse("elbstream"),
        Some(LogoProvider::Elbstream)
    );
    assert_eq!(LogoProvider::ALL.len(), 2);
}

#[test]
fn watch_columns_clamp_to_the_resize_range() {
    let columns = WatchColumns {
        symbol: 5,
        last: 5,
        chg: 500,
        ext: 60,
        earn: 400,
        ..WatchColumns::default()
    }
    .sanitized();
    assert_eq!(columns.symbol, WatchColumns::SYMBOL_MIN);
    assert_eq!(columns.last, WatchColumns::LAST_MIN);
    assert_eq!(columns.chg, WatchColumns::MAX);
    assert_eq!(columns.ext, 60);
    assert_eq!(columns.earn, WatchColumns::MAX);
    let defaults = WatchColumns::default();
    assert_eq!(defaults.symbol, 64);
    assert_eq!(defaults.last, 54);
    assert_eq!(defaults.chg, 44);
    assert_eq!(defaults.ext, 44);
    assert_eq!(defaults.earn, 52);
    assert!(!defaults.needs_metrics(), "market columns start hidden");
}

#[test]
fn legacy_symbol_width_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    fs::write(
        dir.path().join("ui.toml"),
        "[watch_columns]
symbol = 200
last = 58
chg = 46
ext = 46
",
    )
    .unwrap();
    assert_eq!(load(&options).watch_columns.symbol, 200);
}

#[test]
fn watch_flash_defaults_on_and_persists_off() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    assert!(load(&options).watch_flash);

    fs::write(
        dir.path().join("ui.toml"),
        "watch_flash = false
",
    )
    .unwrap();
    assert!(!load(&options).watch_flash);

    fs::write(
        dir.path().join("ui.toml"),
        "watch_flash = true
",
    )
    .unwrap();
    assert!(load(&options).watch_flash);
}

#[test]
fn recent_tab_switching_defaults_off_and_loads_on() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    assert!(!load(&options).recent_tab_switching);

    fs::write(dir.path().join("ui.toml"), "recent_tab_switching = true\n").unwrap();
    assert!(load(&options).recent_tab_switching);
}

#[test]
fn motion_preferences_default_on_and_persist_off() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    assert!(load(&options).motion.watchlist_animations);
    assert!(load(&options).motion.scroll);

    fs::write(
        dir.path().join("ui.toml"),
        "[motion]
watchlist_animations = false
scroll = false
",
    )
    .unwrap();
    let state = load(&options);
    assert!(!state.motion.watchlist_animations);
    assert!(!state.motion.scroll);
    assert!(state.motion.page_fade);
}

#[test]
fn display_preferences_round_trip_and_unknown_values_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let columns = WatchColumns {
        symbol: 104,
        last: 80,
        chg: 52,
        ext: 44,
        earn: 62,
        ..WatchColumns::default()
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
            motion: MotionPrefs {
                watchlist_animations: false,
                scroll: false,
                ..MotionPrefs::default()
            },
            view: ChartView::Chart,
            equity_range: EquityRange::default(),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: true,
            ui_scale: 150,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: true,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::JetBrainsMono,
            numeric_font: NumericFont::MatchInterface,
            logo_provider: LogoProvider::TradingView,
            watch_columns: columns.clone(),
            watch_flash: false,
            watch_sort: WatchSort {
                field: WatchSortField::MarketCap,
                descending: false,
            },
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

    let body = fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(!body.contains("[watch_columns]\nsymbol ="));
    let state = load(&options);
    assert_eq!(state.font, FontPreset::JetBrainsMono);
    assert_eq!(state.numeric_font, NumericFont::MatchInterface);
    assert!(state.font_apply_all);
    assert_eq!(state.ui_scale, 150);
    assert_eq!(state.logo_provider, LogoProvider::TradingView);
    assert_eq!(
        state.watch_columns,
        WatchColumns {
            // Symbol is content-sized now; its legacy preference is not saved.
            symbol: 64,
            ..columns
        }
    );
    assert!(!state.watch_flash);
    assert!(!state.motion.watchlist_animations);
    assert!(!state.motion.scroll);
    assert!(state.motion.page_fade);
    assert!(state.recent_tab_switching);
    assert_eq!(state.watch_sort.field, WatchSortField::MarketCap);
    assert!(!state.watch_sort.descending);

    fs::write(
        dir.path().join("ui.toml"),
        "font = \"comic\"\nnumeric_font = \"nope\"\nlogo_provider = \"nope\"\nwatch_sort = \"unknown\"\nwatch_sort_descending = false\n[watch_columns]\nlast = 9999\nchg = 1\next = 50\n",
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.font, FontPreset::Inter);
    assert_eq!(state.numeric_font, NumericFont::JetBrainsMono);
    assert_eq!(state.logo_provider, LogoProvider::Elbstream);
    // Older ui.toml files have no symbol entry and no metric widths.
    assert_eq!(state.watch_columns.symbol, 64);
    assert_eq!(state.watch_columns.last, WatchColumns::MAX);
    assert_eq!(state.watch_columns.chg, WatchColumns::MIN);
    assert_eq!(state.watch_columns.ext, 50);
    assert_eq!(state.watch_columns.earn, 52);
    assert_eq!(state.watch_columns.volume, WatchColumns::default().volume);
    assert!(state.watch_flash);
    assert_eq!(state.watch_sort.field, WatchSortField::Manual);
    assert!(!state.watch_sort.descending);
}

#[test]
fn appearance_scale_defaults_and_rejects_unknown_values() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let state = load(&options);
    assert!(!state.font_apply_all);
    assert_eq!(state.ui_scale, 100);

    fs::write(
        dir.path().join("ui.toml"),
        "font_apply_all = true
ui_scale = 175
",
    )
    .unwrap();
    let state = load(&options);
    assert!(state.font_apply_all);
    assert_eq!(state.ui_scale, 175);

    fs::write(
        dir.path().join("ui.toml"),
        "ui_scale = 137
",
    )
    .unwrap();
    let state = load(&options);
    assert!(!state.font_apply_all);
    assert_eq!(state.ui_scale, 100);
}
