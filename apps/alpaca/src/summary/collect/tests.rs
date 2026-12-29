//! The bar arithmetic and pivots behind the summary.

use super::bars::{last_completed_session, pivots, tech_from_bars, week_change, ytd_change};
use super::tradingview::{apply_targets, mentions};
use super::*;
use chrono::{NaiveDate, TimeZone};

fn decimal(value: f64) -> rust_decimal::Decimal {
    rust_decimal::Decimal::try_from(value).expect("decimal")
}

fn bar(year: i32, month: u32, day: u32, close: f64) -> Bar {
    Bar {
        time: Utc.with_ymd_and_hms(year, month, day, 14, 30, 0).unwrap(),
        open: decimal(close),
        high: decimal(close + 2.0),
        low: decimal(close - 2.0),
        close: decimal(close),
        volume: 1_000,
        trade_count: None,
        vwap: None,
    }
}

#[test]
fn a_week_is_five_sessions_back() {
    let bars = (1..=7)
        .map(|day| bar(2026, 12, day, 100.0 + f64::from(day)))
        .collect::<Vec<_>>();
    // Five sessions before the last close (107) is 102, so +4.90%.
    assert!((week_change(&bars).unwrap() - (107.0 / 102.0 - 1.0) * 100.0).abs() < 1e-9);
    assert!(
        week_change(&bars[..5]).is_none(),
        "a short series has no week"
    );
}

#[test]
fn a_year_to_date_needs_the_previous_year() {
    let now = Utc.with_ymd_and_hms(2026, 12, 20, 14, 0, 0).unwrap();
    let bars = vec![
        bar(2025, 12, 30, 80.0),
        bar(2026, 1, 2, 100.0),
        bar(2026, 12, 19, 120.0),
    ];
    // From the last close of 2025, not from the first bar of 2026.
    assert!((ytd_change(&bars, now).unwrap() - 50.0).abs() < 1e-9);
    let young = vec![bar(2026, 6, 1, 10.0), bar(2026, 12, 19, 12.0)];
    assert!(
        ytd_change(&young, now).is_none(),
        "no previous year to compare"
    );
}

#[test]
fn pivots_use_the_last_completed_session() {
    let now = Utc.with_ymd_and_hms(2026, 12, 20, 14, 0, 0).unwrap();
    let bars = vec![bar(2026, 12, 18, 100.0), bar(2026, 12, 19, 110.0)];
    let pivots = pivots(&bars, now).expect("a completed session");
    // H=112, L=108, C=110 -> P=110; S1=108, R1=112, S2=106, R2=114.
    assert!((pivots.s1 - 108.0).abs() < 1e-9);
    assert!((pivots.r1 - 112.0).abs() < 1e-9);
    assert!((pivots.s2 - 106.0).abs() < 1e-9);
    assert!((pivots.r2 - 114.0).abs() < 1e-9);
}

#[test]
fn a_session_that_never_closed_has_no_pivots() {
    let now = Utc.with_ymd_and_hms(2026, 12, 19, 14, 0, 0).unwrap();
    let bars = vec![bar(2026, 12, 19, 110.0)];
    assert!(pivots(&bars, now).is_none());
}

#[test]
fn a_slot_is_named_only_when_the_provider_names_one() {
    assert_eq!(slot_code("amc"), Some("amc"));
    assert_eq!(slot_code(" bmo "), Some("bmo"));
    assert_eq!(slot_code(""), None);
}

fn hit(symbol: &str, description: &str) -> alpa_tradingview::SearchHit {
    alpa_tradingview::SearchHit {
        symbol: symbol.to_string(),
        name: symbol.rsplit(':').next().unwrap_or(symbol).to_string(),
        description: description.to_string(),
        exchange: "NASDAQ".to_string(),
        kind: "stock".to_string(),
        provider: None,
    }
}

#[test]
fn a_news_item_must_name_the_company() {
    let applied = hit("NASDAQ:APLD", "Applied Digital Corp");
    assert!(mentions(
        "APLD",
        &applied,
        "Applied Digital stock dropped amid a broader risk-off tone."
    ));
    assert!(!mentions(
        "APLD",
        &applied,
        "South Korean investors' buying of crypto-linked US stocks slumped."
    ));
}

#[test]
fn a_company_name_beyond_the_ticker_still_counts() {
    let nebius = hit("NASDAQ:NBIS", "Nebius Group NV");
    assert!(mentions(
        "NBIS",
        &nebius,
        "Cantor Fitzgerald downgraded Nebius Group to Neutral from Overweight."
    ));
    let dell = hit("NYSE:DELL", "Dell Technologies Inc");
    assert!(mentions("DELL", &dell, "Dell's outlook is up."));
    assert!(!mentions(
        "DELL",
        &dell,
        "Four tech stocks more than doubled in 2026."
    ));
}

#[test]
fn a_ticker_matches_only_as_a_whole_word() {
    let iren = hit("NASDAQ:IREN", "IREN Ltd");
    assert!(mentions(
        "IREN",
        &iren,
        "IREN builds on managed AI services."
    ));
    assert!(!mentions("IREN", &iren, "The fireman siren sounded."));
}

#[test]
fn a_pre_market_trade_moves_only_the_extended_column() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let bars = vec![bar(2026, 12, 24, 100.0), bar(2026, 12, 25, 105.0)];
    let (price, day, extended) =
        session_quote(Session::PreMarket, &bars, today, Some(106.0), Some(105.0));
    assert_eq!(price, Some(105.0));
    assert!((day.unwrap() - 5.0).abs() < 1e-9);
    assert!((extended.unwrap() - (106.0 / 105.0 - 1.0) * 100.0).abs() < 1e-9);
}

#[test]
fn an_after_hours_print_does_not_pose_as_the_close() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let bars = vec![bar(2026, 12, 25, 100.0), bar(2026, 12, 28, 105.0)];
    let (price, day, extended) =
        session_quote(Session::AfterHours, &bars, today, Some(107.0), Some(100.0));
    assert_eq!(price, Some(105.0));
    assert!((day.unwrap() - 5.0).abs() < 1e-9);
    assert!((extended.unwrap() - (107.0 / 105.0 - 1.0) * 100.0).abs() < 1e-9);
}

#[test]
fn a_closed_market_states_the_last_close() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let bars = vec![bar(2026, 12, 24, 99.0), bar(2026, 12, 26, 100.0)];
    let (price, day, extended) =
        session_quote(Session::Closed, &bars, today, Some(120.0), Some(100.0));
    assert_eq!(price, Some(100.0));
    assert!((day.unwrap() - (100.0 / 99.0 - 1.0) * 100.0).abs() < 1e-9);
    assert_eq!(extended, None, "no session is open to extend");
}

#[test]
fn the_watchlist_quote_wins_over_the_snapshot() {
    let mut row = SymbolSummary::default();
    let quote = QuoteInput {
        price: Some(42.0),
        daily: Some(1.5),
        extended: Some(0.2),
    };
    assert!(apply_watch_quote(&mut row, Some(&quote)));
    assert_eq!(row.price, Some(42.0));
    assert_eq!(row.perf_1d, Some(1.5));
    assert_eq!(row.extended, Some(0.2));

    // A row with no price cannot stand in for the snapshot.
    let empty = QuoteInput::default();
    assert!(!apply_watch_quote(&mut row, Some(&empty)));
    assert_eq!(row.price, Some(42.0));
}

fn target(date: Option<NaiveDate>) -> alpa_tradingview::Targets {
    alpa_tradingview::Targets {
        average: Some(101.0),
        median: Some(100.0),
        buy: Some(7),
        hold: Some(2),
        sell: Some(1),
        analysts: Some(10),
        next_earnings: date,
    }
}

#[test]
fn a_close_scanner_date_corrects_the_calendar() {
    let mut row = SymbolSummary {
        next_earnings: Some(NextEarnings {
            date: NaiveDate::from_ymd_opt(2027, 1, 5).unwrap(),
            estimate_revenue: Some(1.0),
            estimate_eps: Some(-0.34),
            slot: Some("amc"),
        }),
        ..SymbolSummary::default()
    };
    let filled = apply_targets(
        &mut row,
        &target(Some(NaiveDate::from_ymd_opt(2027, 1, 7).unwrap())),
    );
    assert!(filled, "the empty consensus fields were filled");
    assert_eq!(
        row.next_earnings.unwrap().date,
        NaiveDate::from_ymd_opt(2027, 1, 7).unwrap()
    );
    // The estimates and the slot stay the provider's.
    assert_eq!(row.next_earnings.unwrap().estimate_eps, Some(-0.34));
    assert_eq!(row.next_earnings.unwrap().slot, Some("amc"));
}

#[test]
fn a_two_week_gap_is_a_different_event() {
    let mut row = SymbolSummary {
        next_earnings: Some(NextEarnings {
            date: NaiveDate::from_ymd_opt(2027, 2, 3).unwrap(),
            estimate_revenue: None,
            estimate_eps: None,
            slot: None,
        }),
        ..SymbolSummary::default()
    };
    apply_targets(
        &mut row,
        &target(Some(NaiveDate::from_ymd_opt(2027, 2, 17).unwrap())),
    );
    assert_eq!(
        row.next_earnings.unwrap().date,
        NaiveDate::from_ymd_opt(2027, 2, 3).unwrap()
    );
}

#[test]
fn a_far_scanner_date_is_a_different_event() {
    let mut row = SymbolSummary {
        next_earnings: Some(NextEarnings {
            date: NaiveDate::from_ymd_opt(2027, 1, 3).unwrap(),
            estimate_revenue: None,
            estimate_eps: Some(1.45),
            slot: Some("amc"),
        }),
        ..SymbolSummary::default()
    };
    apply_targets(
        &mut row,
        &target(Some(NaiveDate::from_ymd_opt(2027, 2, 24).unwrap())),
    );
    assert_eq!(
        row.next_earnings.unwrap().date,
        NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()
    );
}

#[test]
fn a_scanner_date_fills_a_missing_calendar_entry() {
    let mut row = SymbolSummary::default();
    apply_targets(
        &mut row,
        &target(Some(NaiveDate::from_ymd_opt(2027, 1, 7).unwrap())),
    );
    let next = row.next_earnings.expect("a date");
    assert_eq!(next.date, NaiveDate::from_ymd_opt(2027, 1, 7).unwrap());
    assert_eq!(next.estimate_eps, None);
}

#[test]
fn technicals_come_from_the_series_in_hand() {
    let bars = (1..=60)
        .map(|day| bar(2026, 10, 1 + day % 28, 100.0 + f64::from(day)))
        .collect::<Vec<_>>();
    let tech = tech_from_bars("AAPL", &bars).expect("enough bars");
    assert!(tech.rsi.is_some());
    assert!(tech.vs_sma50.unwrap() > 0.0);
    assert!(tech.high_52w.unwrap() > tech.low_52w.unwrap());
    assert!(tech_from_bars("AAPL", &bars[..1]).is_none());
}

#[test]
fn a_fresh_series_must_reach_the_last_completed_session() {
    let monday = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    // Before Monday's close the newest bar should be Friday's.
    let friday = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    assert_eq!(last_completed_session(monday, Session::Regular), friday);
    assert_eq!(last_completed_session(monday, Session::PreMarket), friday);
    // Nothing trades on the weekend, so Friday is the session to reach.
    let saturday = NaiveDate::from_ymd_opt(2026, 1, 3).unwrap();
    assert_eq!(last_completed_session(saturday, Session::Closed), friday);
}

#[test]
fn the_saved_provider_selects_the_bars() {
    assert_eq!(
        BarsSource::from_config("tradingview"),
        BarsSource::TradingView
    );
    assert_eq!(
        BarsSource::from_config(" TradingView "),
        BarsSource::TradingView
    );
    assert_eq!(BarsSource::from_config("alpaca"), BarsSource::Alpaca);
    assert_eq!(BarsSource::from_config(""), BarsSource::Alpaca);
}

fn article(headline: &str, summary: &str, symbols: &[&str], at: &str) -> alpa_domain::NewsArticle {
    alpa_domain::NewsArticle {
        id: headline.to_string(),
        source: alpa_domain::NewsSource::Alpaca,
        publisher: String::new(),
        headline: headline.to_string(),
        summary: summary.to_string(),
        url: None,
        reader_url: None,
        symbols: symbols.iter().map(|symbol| symbol.to_string()).collect(),
        published_at: at.parse().unwrap(),
        image_url: None,
        urgent: false,
        premium: false,
    }
}

#[test]
fn a_template_headline_is_dropped_before_the_model() {
    let now = Utc.with_ymd_and_hms(2026, 12, 29, 15, 0, 0).unwrap();
    let articles = vec![
        article(
            "Applied Digital stock was the subject of a Thursday report",
            "",
            &["APLD"],
            "2026-12-24T15:00:00Z",
        ),
        article(
            "Applied Digital signs a 200 MW lease with a hyperscaler",
            "",
            &["APLD"],
            "2026-12-23T15:00:00Z",
        ),
    ];
    let grouped = group_news(&articles, &["APLD".to_string()], now);
    let items = grouped.get("APLD").expect("one symbol");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(
        items[0].date,
        NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()
    );
}

struct EmptyFilings;

#[async_trait::async_trait]
impl super::filings::FilingsSource for EmptyFilings {
    async fn annual(
        &self,
        _symbol: &str,
        _as_of: chrono::DateTime<Utc>,
    ) -> Option<alpa_sec::AnnualFundamentals> {
        None
    }
}

#[tokio::test]
async fn a_silent_filings_source_reads_nothing() {
    let files = read_filings(&EmptyFilings, "AAPL", Utc::now()).await;
    assert!(files.is_none());
}

struct NoFundamentals;

#[async_trait::async_trait]
impl super::FundamentalsSource for NoFundamentals {
    async fn snapshot(&self, _symbol: &str) -> Option<alpa_finnhub::Snapshot> {
        None
    }

    async fn earnings(
        &self,
        _symbol: &str,
        _from: &str,
        _to: &str,
    ) -> Vec<alpa_finnhub::EarningsCalendar> {
        Vec::new()
    }

    async fn price_targets(
        &self,
        _symbol: &str,
    ) -> alpa_finnhub::Result<alpa_finnhub::PriceTargetConsensus> {
        Err(alpa_finnhub::Error::Http("no targets".into()))
    }

    async fn recommendation(
        &self,
        _symbol: &str,
    ) -> alpa_finnhub::Result<Vec<alpa_finnhub::Recommendation>> {
        Ok(Vec::new())
    }

    async fn upgrades(&self, _symbol: &str) -> alpa_finnhub::Result<Vec<alpa_finnhub::Upgrade>> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn a_silent_fundamentals_source_fills_nothing() {
    let mut row = SymbolSummary::default();
    let mut coverage = Coverage::default();
    fill_fundamentals(&mut row, &NoFundamentals, "AAPL", &mut coverage).await;
    assert!(row.market_cap.is_none());
    let now = Utc.with_ymd_and_hms(2026, 12, 29, 15, 0, 0).unwrap();
    assert!(next_earnings(&NoFundamentals, "AAPL", now).await.is_none());
}

struct SilentMarket;

#[async_trait::async_trait]
impl alpa_client::MarketData for SilentMarket {
    async fn snapshots(
        &self,
        _symbols: &[alpa_domain::Symbol],
        _feed: alpa_domain::Feed,
    ) -> alpa_client::Result<std::collections::HashMap<String, alpa_client::QuoteSnapshot>> {
        Ok(std::collections::HashMap::new())
    }

    async fn bars(
        &self,
        _symbol: &alpa_domain::Symbol,
        _query: &alpa_client::BarsQuery,
    ) -> alpa_client::Result<Vec<alpa_domain::Bar>> {
        Err(alpa_client::Error::Config("no market".into()))
    }

    async fn bars_multi(
        &self,
        _symbols: &[alpa_domain::Symbol],
        _query: &alpa_client::BarsQuery,
    ) -> alpa_client::Result<std::collections::HashMap<String, Vec<alpa_domain::Bar>>> {
        Ok(std::collections::HashMap::new())
    }

    async fn news(
        &self,
        _symbols: &[alpa_domain::Symbol],
        _limit: u32,
    ) -> alpa_client::Result<Vec<alpa_domain::NewsArticle>> {
        Err(alpa_client::Error::Config("no news".into()))
    }

    async fn corporate_actions_window(
        &self,
        _symbols: Option<&[String]>,
        _kind: alpa_client::ActionKind,
        _start: chrono::NaiveDate,
        _end: chrono::NaiveDate,
    ) -> alpa_client::Result<alpa_client::CorporateActionsPage> {
        Err(alpa_client::Error::Config("no actions".into()))
    }
}

#[tokio::test]
async fn a_silent_market_reports_why_the_news_is_empty() {
    let (articles, error) = fetch_news(&SilentMarket, &["AAPL".to_string()]).await;
    assert!(articles.is_empty());
    assert_eq!(error.as_deref(), Some("no news"));
}
