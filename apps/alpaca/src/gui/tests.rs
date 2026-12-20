use super::app::quote_phase;
use super::search::{completion_display, search_hits};
use super::theme::{scaled_theme, scaled_theme_with_ui};
use super::updates::{merge_live_tail, percent_markup};
use super::watchlist::watchlist_union;
use super::widgets::reorder_symbols;
use super::{QuotePhase, QuoteState};
use crate::gui::state::Watchlist as StateWatchlist;
use crate::gui::theme;
use alpa_domain::{Asset, Bar, Clock};
use chrono::{TimeZone, Utc};
use rust_decimal::Decimal;
use std::str::FromStr;

#[allow(dead_code)]
fn asset(symbol: &str, name: &str) -> Asset {
    Asset {
        symbol: symbol.to_string(),
        name: name.to_string(),
        asset_class: "us_equity".to_string(),
        exchange: "NASDAQ".to_string(),
        status: "active".to_string(),
        tradable: true,
        fractionable: true,
    }
}

#[allow(dead_code)]
fn crypto_asset(symbol: &str, name: &str) -> Asset {
    Asset {
        symbol: symbol.to_string(),
        name: name.to_string(),
        asset_class: "crypto".to_string(),
        exchange: "CRYPTO".to_string(),
        status: "active".to_string(),
        tradable: true,
        fractionable: true,
    }
}

#[allow(dead_code)]
fn watchlist(name: &str, symbols: &[&str]) -> StateWatchlist {
    StateWatchlist::new(
        0,
        name,
        symbols.iter().map(|symbol| symbol.to_string()).collect(),
    )
}

#[test]
fn rest_reconciliation_keeps_the_live_candle_extremes() {
    let time = Utc::now();
    let make = |high: i64, low: i64, close: i64, volume: u64| Bar {
        time,
        open: Decimal::from(100),
        high: Decimal::from(high),
        low: Decimal::from(low),
        close: Decimal::from(close),
        volume,
        trade_count: None,
        vwap: None,
    };
    let mut series = vec![make(110, 90, 100, 500)];
    merge_live_tail(&mut series, make(115, 85, 105, 0));
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].high, Decimal::from(115));
    assert_eq!(series[0].low, Decimal::from(85));
    assert_eq!(series[0].close, Decimal::from(105));
    assert_eq!(series[0].volume, 500);
}

fn quote_state(price: i64, last_close: Option<i64>, prior_close: Option<i64>) -> QuoteState {
    QuoteState {
        price: Decimal::from(price),
        extended: None,
        last_close: last_close.map(Decimal::from),
        prior_close: prior_close.map(Decimal::from),
        last_close_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
        direct_change: None,
    }
}

fn dec(value: &str) -> Decimal {
    Decimal::from_str(value).unwrap()
}

fn clock(is_open: bool, next_open: &str, next_close: &str) -> Clock {
    Clock {
        timestamp: Utc::now(),
        is_open,
        next_open: chrono::DateTime::parse_from_rfc3339(next_open)
            .unwrap()
            .with_timezone(&Utc),
        next_close: chrono::DateTime::parse_from_rfc3339(next_close)
            .unwrap()
            .with_timezone(&Utc),
    }
}

#[test]
fn quote_phase_uses_the_exchange_clock() {
    let premarket_now = Utc
        .with_ymd_and_hms(2026, 12, 1, 12, 0, 0)
        .single()
        .unwrap();
    let premarket_clock = clock(false, "2026-12-01T14:30:00Z", "2026-12-01T21:00:00Z");
    assert_eq!(
        quote_phase(Some(premarket_clock), premarket_now, None),
        QuotePhase::PreMarket
    );

    let regular_now = Utc
        .with_ymd_and_hms(2026, 12, 1, 15, 0, 0)
        .single()
        .unwrap();
    assert_eq!(
        quote_phase(
            Some(clock(true, "2026-12-01T14:30:00Z", "2026-12-01T21:00:00Z")),
            regular_now,
            None
        ),
        QuotePhase::Regular
    );

    let after_hours_now = Utc
        .with_ymd_and_hms(2026, 12, 1, 22, 0, 0)
        .single()
        .unwrap();
    let next_session = clock(false, "2026-12-02T14:30:00Z", "2026-12-02T21:00:00Z");
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 1);
    assert_eq!(
        quote_phase(Some(next_session), after_hours_now, today),
        QuotePhase::AfterHours
    );

    // An early close, a holiday, and a weekend all keep the clock closed.
    let early_close = Utc
        .with_ymd_and_hms(2026, 12, 1, 19, 0, 0)
        .single()
        .unwrap();
    assert_eq!(
        quote_phase(Some(next_session), early_close, today),
        QuotePhase::AfterHours
    );
    // TradingView reports no close date. The session calendar still knows
    // the regular close happened, so after-hours is not mistaken for closed.
    assert_eq!(
        quote_phase(Some(next_session), after_hours_now, None),
        QuotePhase::AfterHours
    );

    // Outside the extended window the calendar agrees the day is over.
    let late = Utc
        .with_ymd_and_hms(2026, 12, 2, 1, 30, 0)
        .single()
        .unwrap();
    assert_eq!(
        quote_phase(Some(next_session), late, None),
        QuotePhase::Closed
    );

    // A holiday is closed even though the clock says the next open is past.
    let holiday = Utc
        .with_ymd_and_hms(2026, 12, 25, 22, 0, 0)
        .single()
        .unwrap();
    assert_eq!(
        quote_phase(Some(next_session), holiday, None),
        QuotePhase::Closed
    );
    let weekend = Utc
        .with_ymd_and_hms(2026, 12, 5, 18, 0, 0)
        .single()
        .unwrap();
    assert_eq!(
        quote_phase(Some(next_session), weekend, today),
        QuotePhase::Closed
    );
    assert_eq!(
        quote_phase(Some(next_session), weekend, None),
        QuotePhase::Closed
    );

    // Before the 04:00 pre-market window the market is still closed.
    let overnight = Utc.with_ymd_and_hms(2026, 12, 1, 7, 0, 0).single().unwrap();
    assert_eq!(
        quote_phase(Some(premarket_clock), overnight, None),
        QuotePhase::Closed
    );
}

#[test]
fn market_phase_labels_name_the_session() {
    assert_eq!(QuotePhase::Regular.label(), "Open");
    assert_eq!(QuotePhase::PreMarket.label(), "Pre-market");
    assert_eq!(QuotePhase::AfterHours.label(), "After hours");
    assert_eq!(QuotePhase::Closed.label(), "Closed");
}

#[test]
fn extended_price_drives_the_after_hours_row() {
    let quote = QuoteState {
        price: dec("123.62"),
        extended: Some(dec("124.10")),
        last_close: Some(dec("123.62")),
        prior_close: Some(dec("127.53")),
        last_close_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
        direct_change: Some(dec("-3.07")),
    };
    let now = Utc
        .with_ymd_and_hms(2026, 12, 1, 22, 0, 0)
        .single()
        .unwrap();
    assert_eq!(quote.display_price(QuotePhase::AfterHours), dec("124.10"));
    let (daily, extended, phase) = quote.percentages("AAPL", now, None);
    assert_eq!(phase, QuotePhase::AfterHours);
    assert_eq!(
        daily,
        Some((dec("123.62") - dec("127.53")) / dec("127.53") * Decimal::from(100))
    );
    assert_eq!(
        extended,
        Some((dec("124.10") - dec("123.62")) / dec("123.62") * Decimal::from(100))
    );
}

#[test]
fn extended_price_adds_the_pre_market_bracket() {
    let quote = QuoteState {
        price: dec("123.62"),
        extended: Some(dec("124.00")),
        last_close: Some(dec("123.62")),
        prior_close: Some(dec("127.53")),
        last_close_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
        direct_change: Some(dec("-3.07")),
    };
    // 07:00 ET on a trading day.
    let now = Utc
        .with_ymd_and_hms(2026, 12, 1, 12, 0, 0)
        .single()
        .unwrap();
    assert_eq!(quote.display_price(QuotePhase::PreMarket), dec("124.00"));
    let (daily, extended, phase) = quote.percentages("AAPL", now, None);
    assert_eq!(phase, QuotePhase::PreMarket);
    assert_eq!(
        daily,
        Some((dec("123.62") - dec("127.53")) / dec("127.53") * Decimal::from(100))
    );
    assert_eq!(
        extended,
        Some((dec("124.00") - dec("123.62")) / dec("123.62") * Decimal::from(100))
    );
}

#[test]
fn extended_price_survives_the_closed_phase() {
    let quote = QuoteState {
        price: dec("123.62"),
        extended: Some(dec("124.10")),
        last_close: Some(dec("123.62")),
        prior_close: Some(dec("127.53")),
        last_close_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
        direct_change: Some(dec("-3.07")),
    };
    // 20:30 ET: the extended window has ended but its last price still shows.
    let now = Utc
        .with_ymd_and_hms(2026, 12, 2, 1, 30, 0)
        .single()
        .unwrap();
    assert_eq!(quote.display_price(QuotePhase::Closed), dec("124.10"));
    let (daily, extended, phase) = quote.percentages("AAPL", now, None);
    assert_eq!(phase, QuotePhase::Closed);
    assert_eq!(
        daily,
        Some((dec("123.62") - dec("127.53")) / dec("127.53") * Decimal::from(100))
    );
    assert_eq!(extended, None);
}

#[test]
fn regular_session_keeps_the_provider_change() {
    let quote = QuoteState {
        price: dec("123.62"),
        extended: Some(dec("124.10")),
        last_close: Some(dec("123.62")),
        prior_close: Some(dec("127.53")),
        last_close_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
        direct_change: Some(dec("-3.07")),
    };
    // 10:00 ET.
    let now = Utc
        .with_ymd_and_hms(2026, 12, 1, 15, 0, 0)
        .single()
        .unwrap();
    assert_eq!(quote.display_price(QuotePhase::Regular), dec("123.62"));
    let (daily, extended, phase) = quote.percentages("AAPL", now, None);
    assert_eq!(phase, QuotePhase::Regular);
    assert_eq!(daily, Some(dec("-3.07")));
    assert_eq!(extended, None);
}

#[test]
fn watch_quote_percentages_separate_regular_and_extended_moves() {
    let premarket = Utc
        .with_ymd_and_hms(2026, 12, 1, 12, 0, 0)
        .single()
        .unwrap();
    let quote = quote_state(99, Some(100), Some(80));
    let (daily, extended, phase) = quote.percentages("AAPL", premarket, None);
    assert_eq!(daily, Some(Decimal::from(25)));
    assert_eq!(extended, Some(Decimal::from(-1)));
    assert_eq!(phase, QuotePhase::PreMarket);

    let regular = Utc
        .with_ymd_and_hms(2026, 12, 1, 15, 0, 0)
        .single()
        .unwrap();
    let quote = quote_state(105, Some(100), Some(90));
    let (daily, extended, phase) = quote.percentages("AAPL", regular, None);
    assert_eq!(daily, Some(Decimal::from(5)));
    assert_eq!(extended, None);
    assert_eq!(phase, QuotePhase::Regular);

    let after_hours = Utc
        .with_ymd_and_hms(2026, 12, 1, 22, 0, 0)
        .single()
        .unwrap();
    let quote = quote_state(98, Some(100), Some(80));
    let (daily, extended, phase) = quote.percentages("AAPL", after_hours, None);
    assert_eq!(daily, Some(Decimal::from(25)));
    assert_eq!(extended, Some(Decimal::from(-2)));
    assert_eq!(phase, QuotePhase::AfterHours);

    // Once the extended window ends both columns stop moving: Chg% keeps the
    // regular-session move and Ext is blank.
    let stale_close = QuoteState {
        last_close_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
        ..quote
    };
    let (daily, extended, phase) = stale_close.percentages(
        "AAPL",
        after_hours,
        Some(clock(false, "2026-12-02T14:30:00Z", "2026-12-02T21:00:00Z")),
    );
    assert_eq!(daily, Some(Decimal::from(25)));
    assert_eq!(extended, None);
    assert_eq!(phase, QuotePhase::Closed);
}

#[test]
fn provider_supplied_change_percentages_skip_session_closes() {
    let quote = QuoteState {
        direct_change: Some(Decimal::from_str("1.25").unwrap()),
        ..quote_state(105, Some(100), Some(90))
    };
    let now = Utc
        .with_ymd_and_hms(2026, 12, 1, 15, 0, 0)
        .single()
        .unwrap();
    let (daily, extended, phase) = quote.percentages("AAPL", now, None);
    assert_eq!(daily, Some(Decimal::from_str("1.25").unwrap()));
    assert_eq!(extended, None);
    assert_eq!(phase, QuotePhase::Regular);
}

#[test]
fn crypto_quote_percentages_use_the_daily_close_without_a_bracket() {
    let quote = quote_state(105, Some(100), None);
    let (daily, extended, phase) = quote.percentages(
        "BTC/USD",
        Utc.with_ymd_and_hms(2026, 12, 1, 15, 0, 0)
            .single()
            .unwrap(),
        None,
    );
    assert_eq!(daily, Some(Decimal::from(5)));
    assert_eq!(extended, None);
    assert_eq!(phase, QuotePhase::Regular);
}

#[test]
fn watch_percent_markup_signs_and_colors_the_move() {
    assert_eq!(
        percent_markup(Decimal::from_str("4.45").unwrap()),
        format!("<span foreground=\"{}\">+4.45%</span>", theme::up_hex())
    );
    assert_eq!(
        percent_markup(Decimal::from_str("-2.11").unwrap()),
        format!("<span foreground=\"{}\">-2.11%</span>", theme::down_hex())
    );
    assert_eq!(
        percent_markup(Decimal::ZERO),
        format!("<span foreground=\"{}\">0.00%</span>", theme::muted_hex())
    );
}

#[test]
fn watchlist_union_deduplicates_in_order() {
    let lists = vec![
        watchlist("Main", &["SPY", "QQQ"]),
        watchlist("Growth", &["QQQ", "NVDA"]),
    ];
    assert_eq!(watchlist_union(&lists), vec!["SPY", "QQQ", "NVDA"]);
}

#[test]
fn search_puts_watchlist_matches_first() {
    let assets = vec![
        asset("AAPL", "Apple Inc."),
        asset("AMD", "Advanced Micro Devices"),
        asset("MSFT", "Microsoft Corporation"),
    ];
    let lists = vec![watchlist("Main", &["MSFT"])];
    let hits = search_hits("a", &assets, &lists);
    assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("MSFT"));
    assert!(hits.iter().any(|hit| hit.symbol == "AAPL"));

    let hits = search_hits("app", &assets, &lists);
    assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("AAPL"));

    let hits = search_hits("micro", &assets, &lists);
    assert_eq!(
        hits.iter()
            .map(|hit| hit.symbol.as_str())
            .collect::<Vec<_>>(),
        vec!["MSFT", "AMD"]
    );

    let hits = search_hits("devices", &assets, &lists);
    assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("AMD"));

    assert!(search_hits("zzzz", &assets, &lists).is_empty());
}

#[test]
fn search_includes_crypto_pairs_and_company_names() {
    let assets = vec![
        asset("AAPL", "Apple Inc."),
        crypto_asset("BTC/USD", "Bitcoin / US Dollar"),
        crypto_asset("ETH/USD", "Ethereum / US Dollar"),
    ];
    let lists = vec![watchlist("Main", &["AAPL"])];

    let hits = search_hits("btc", &assets, &lists);
    assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("BTC/USD"));

    let hits = search_hits("ethereum", &assets, &lists);
    assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("ETH/USD"));
}

#[test]
fn reorder_moves_symbol_before_target() {
    let mut order = vec!["SPY".to_string(), "QQQ".to_string(), "AAPL".to_string()];
    assert!(reorder_symbols(&mut order, "SPY", "AAPL"));
    assert_eq!(order, vec!["QQQ", "SPY", "AAPL"]);

    let mut order = vec!["SPY".to_string(), "QQQ".to_string(), "AAPL".to_string()];
    assert!(reorder_symbols(&mut order, "AAPL", "SPY"));
    assert_eq!(order, vec!["AAPL", "SPY", "QQQ"]);
}

#[test]
fn reorder_ignores_unknown_or_same_symbols() {
    let mut order = vec!["SPY".to_string(), "QQQ".to_string()];
    assert!(!reorder_symbols(&mut order, "SPY", "SPY"));
    assert!(!reorder_symbols(&mut order, "AMD", "SPY"));
    assert_eq!(order, vec!["SPY", "QQQ"]);
}

#[test]
fn css_scales_font_sizes_and_inherited_text() {
    let css = scaled_theme("a { font-size: 10px; color: red; }", 125);
    assert!(css.contains("font-size: 125%"));
    assert!(css.contains("font-size: 12.50px"));
    assert!(css.contains("color: red"));
}

#[test]
fn css_scales_dimensions_and_text_independently() {
    let css = scaled_theme_with_ui(
        "a { font-size: 10px; padding: 4px 8px; border: 1px solid red; opacity: 0.5; }",
        125,
        150,
    );
    assert!(css.contains("font-size: 187.50%"));
    assert!(css.contains("font-size: 18.75px"));
    assert!(css.contains("padding: 6.00px 12.00px"));
    assert!(css.contains("border: 1.50px solid red"));
    assert!(css.contains("opacity: 0.5"));
}

#[test]
fn global_font_css_preserves_numeric_precedence() {
    let css = crate::gui::fonts::css(
        crate::gui::ui_state::FontPreset::GeistSans,
        crate::gui::ui_state::NumericFont::FiraCode,
        true,
    );
    let broad = css.find("window, window *").unwrap();
    let numeric = css.rfind(".monospace").unwrap();
    assert!(numeric > broad);
    assert!(css.contains(r#"font-family: "Geist""#));
    assert!(css.contains(r#""Fira Code""#));

    let css = crate::gui::fonts::css(
        crate::gui::ui_state::FontPreset::GeistSans,
        crate::gui::ui_state::NumericFont::FiraCode,
        false,
    );
    assert!(!css.contains("window, window *"));
}

#[test]
fn completion_rows_include_company_names() {
    assert_eq!(
        completion_display("AAPL", "Apple Inc."),
        "AAPL  ·  Apple Inc."
    );
    assert_eq!(completion_display("SPY", ""), "SPY");
}

#[test]
fn clean_symbol_accepts_exchange_qualified_listings() {
    use super::search_tv::chart_symbol;
    use super::state::clean_symbol;

    assert_eq!(clean_symbol("aapl").as_deref(), Some("AAPL"));
    assert_eq!(clean_symbol("xetr:sap").as_deref(), Some("XETR:SAP"));
    assert_eq!(clean_symbol("NYSE:BRK.B").as_deref(), Some("NYSE:BRK.B"));
    assert_eq!(clean_symbol("TSE:7203").as_deref(), Some("TSE:7203"));
    assert_eq!(clean_symbol("BTC/USD").as_deref(), Some("BTC/USD"));
    assert_eq!(clean_symbol("BTC-USD").as_deref(), Some("BTC/USD"));
    assert!(clean_symbol("A:B:C").is_none());
    assert!(clean_symbol(":AAPL").is_none());
    assert!(clean_symbol("NASDAQ:").is_none());
    assert!(clean_symbol("TOOLONGEXCHANGE:AAPL").is_none());
    assert!(clean_symbol("NASDAQ:AAPL!").is_none());

    assert_eq!(chart_symbol("NASDAQ", "AAPL", "NASDAQ:AAPL"), "AAPL");
    assert_eq!(chart_symbol("NYSE", "BRK.B", "NYSE:BRK.B"), "BRK.B");
    assert_eq!(chart_symbol("XETR", "SAP", "XETR:SAP"), "XETR:SAP");
    assert_eq!(chart_symbol("TSE", "7203", "TSE:7203"), "TSE:7203");
    assert_eq!(
        chart_symbol("CRYPTO", "BTCUSD", "CRYPTO:BTCUSD"),
        "CRYPTO:BTCUSD"
    );
}
