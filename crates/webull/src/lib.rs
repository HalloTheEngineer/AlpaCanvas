//! Anonymous Webull guest data for earnings evidence.
//!
//! The client reads the public endpoints used by Webull's website. It never
//! authenticates and never reads WebullDesktop's local state.

mod actions;
mod cache;
mod calendar;
mod client;
mod dividends;
mod earnings;
mod error;
mod history;
mod movers;
mod screener;
mod splits;
mod types;

pub use calendar::{CalendarEvent, CalendarStop, CalendarWindow, CALENDAR_MAX_PAGES};
pub use client::{shared, Resolution, WebullClient};
pub use dividends::{DividendEvent, DividendWindow, DIVIDEND_MAX_PAGES};
pub use error::{Error, Result};
pub use movers::{MoverRow, MoversPage, MoversSide, MAX_MOVERS_ROWS, RANK_TYPE};
pub use screener::{
    ScreenerBucket, ScreenerFilter, ScreenerPage, ScreenerRange, ScreenerRow, MAX_SCREEN_ROWS,
};
pub use splits::{SplitEvent, SplitWindow};
pub use types::{
    ActionKind, CorporateAction, EarningsEvent, HistoryBatch, HistoryInterval, Instrument, Quote,
    QuoteBatch,
};

/// The runtime guest reads run on.
///
/// Each caller used to build its own thread and runtime for a single request.
/// One multi-threaded runtime serves them all, so a read costs a task instead
/// of a thread pool, and the shared client's request spacing is not disturbed by
/// runtime startup.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("alpa-webull")
            .build()
            .expect("build the Webull runtime")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use rust_decimal::Decimal;
    use serde_json::json;

    fn search_fixture() -> Vec<u8> {
        json!({
            "data": [
                {"tickerId": 913255767, "symbol": "AAOI", "name": "Applied Optoelec", "disExchangeCode": "NASDAQ", "regionCode": "US", "currencyCode": "USD", "template": "stock"},
                {"tickerId": 925304537, "symbol": "STLRF", "name": "Stllr Gold", "disExchangeCode": "OTCQX", "regionCode": "US", "currencyCode": "USD", "template": "stock"}
            ],
            "hasMore": false
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn earnings_keep_only_the_requested_listing() {
        // Two venues can share a symbol. The guest route answers for both when
        // asked, and only the requested listing's row describes this series.
        let body = json!([
            {
                "ticker": {"tickerId": 913_500_001, "symbol": "DUAL"},
                "year": 2027, "quarter": 1, "startDate": "2027-01-04",
                "eps": "1.10", "epsEstimate": "1.00"
            },
            {
                "ticker": {"tickerId": 913_500_002, "symbol": "DUAL"},
                "year": 2027, "quarter": 1, "startDate": "2027-02-04",
                "eps": "9.90", "epsEstimate": "9.00"
            }
        ])
        .to_string()
        .into_bytes();
        let events = earnings::parse_earnings(&body, "DUAL", 913_500_001).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].release_date,
            NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()
        );
        assert_eq!(events[0].actual_eps, Some("1.10".parse().unwrap()));
        // The other venue's row is not attributed to this one.
        assert!(earnings::parse_earnings(&body, "DUAL", 913_500_002)
            .unwrap()
            .iter()
            .all(|event| event.release_date == NaiveDate::from_ymd_opt(2027, 2, 4).unwrap()));
    }

    #[test]
    fn a_page_reports_rows_it_could_not_read() {
        let body = json!([
            {
                "ticker": {"tickerId": 913_255_767, "symbol": "AAOI"},
                "year": 2026, "quarter": 3, "startDate": "2026-11-05", "eps": "0.07"
            },
            // No fiscal year or quarter, so the row cannot be placed at all.
            {
                "ticker": {"tickerId": 913_255_767, "symbol": "AAOI"},
                "startDate": "2026-12-01", "eps": "0.10"
            }
        ])
        .to_string()
        .into_bytes();
        let (entries, raw) = earnings::parse_page(&body).unwrap();
        assert_eq!(raw, 2, "the provider returned two rows");
        assert_eq!(entries.len(), 1, "only one row could be read");
    }

    #[test]
    fn a_cached_body_that_no_longer_parses_is_dropped() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("entry.json");
        cache::save(directory.path(), "entry.json", b"not json").expect("write");
        assert!(client::fresh_parsed(
            &path,
            std::time::Duration::from_secs(60),
            client::parse_search
        )
        .is_none());
        assert!(!path.exists(), "an unusable entry must not be served again");
    }

    #[test]
    fn an_unknown_keyword_is_an_empty_result_not_an_error() {
        let rows = client::parse_search(br#"{"hasMore":false}"#).unwrap();
        assert!(rows.is_empty());
        assert!(client::parse_search(br#"{"code":1,"msg":"denied"}"#).is_err());
    }

    #[test]
    fn parses_dividend_and_split_rows_with_their_identity() {
        let dividends = json!([
            {
                "dividendId": "42153566",
                "exDate": "2026-11-12",
                "payDate": "2026-11-16",
                "dividendAmount": "0.27",
                "planDesc": "Dividend USD 0.27",
                "status": 1,
                "quoteId": 913_256_135,
                "ticker": {"tickerId": 913_256_135, "symbol": "AAPL", "currencyCode": "USD"}
            }
        ])
        .to_string()
        .into_bytes();
        let aapl = Instrument {
            symbol: "AAPL".to_string(),
            ..instrument(913_256_135, "NASDAQ", "US")
        };
        let rows = actions::parse_actions(&dividends, ActionKind::Dividend, &aapl).unwrap();
        assert_eq!(rows.len(), 1);
        let dividend = &rows[0];
        assert_eq!(dividend.id, "42153566");
        assert_eq!(dividend.ex_date.to_string(), "2026-11-12");
        assert_eq!(dividend.pay_date.unwrap().to_string(), "2026-11-16");
        assert_eq!(dividend.amount, Some(0.27));
        assert_eq!(dividend.currency.as_deref(), Some("USD"));
        assert!(dividend.ratio_label().is_none());

        let splits = json!([
            {
                "exDate": "2024-06-10",
                "ratioNew": "10",
                "ratioOld": "1",
                "planDesc": "10 for 1",
                "publishDate": "2024-05-23",
                "status": 1,
                "quoteId": 913_257_561,
                "ticker": {"tickerId": 913_257_561, "symbol": "NVDA"}
            }
        ])
        .to_string()
        .into_bytes();
        let nvda = Instrument {
            symbol: "NVDA".to_string(),
            ..instrument(913_257_561, "NASDAQ", "US")
        };
        let rows = actions::parse_actions(&splits, ActionKind::Split, &nvda).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].ratio_label().as_deref(), Some("10:1"));
        assert_eq!(rows[0].publish_date.unwrap().to_string(), "2024-05-23");
        assert_eq!(rows[0].id, "split-2024-06-10-10-1");
    }

    #[test]
    fn rows_without_an_ex_date_are_skipped_and_errors_are_reported() {
        let aapl = Instrument {
            symbol: "AAPL".to_string(),
            ..instrument(913_256_135, "NASDAQ", "US")
        };
        let rows = actions::parse_actions(
            br#"[{"dividendAmount": "0.27", "ticker": {"symbol": "AAPL"}}]"#,
            ActionKind::Dividend,
            &aapl,
        )
        .unwrap();
        assert!(rows.is_empty());
        assert!(actions::parse_actions(br#"{"code":417}"#, ActionKind::Split, &aapl).is_err());
    }

    #[test]
    fn a_batched_response_keeps_each_row_with_its_listing() {
        let body = json!([
            {"quoteId": 913_256_135, "dividendId": "1", "exDate": "2026-11-12", "dividendAmount": "0.27", "ticker": {"tickerId": 913_256_135, "symbol": "AAPL", "currencyCode": "USD"}},
            {"quoteId": 913_257_561, "dividendId": "2", "exDate": "2026-12-04", "dividendAmount": "0.01", "ticker": {"tickerId": 913_257_561, "symbol": "NVDA", "currencyCode": "USD"}},
            {"quoteId": 1, "dividendId": "3", "exDate": "2026-12-04", "ticker": {"tickerId": 1, "symbol": "OTHER"}}
        ])
        .to_string()
        .into_bytes();
        let rows = actions::parse_action_rows(&body, ActionKind::Dividend).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].ticker_id, 913_256_135);
        assert_eq!(rows[1].ticker_id, 913_257_561);
        assert_eq!(rows[1].symbol, "NVDA");
        // The batch parser keeps every row; the caller filters by requested ids.
        assert_eq!(rows[2].ticker_id, 1);
    }

    #[test]
    fn actions_for_another_listing_are_dropped() {
        let body = json!([
            {
                "quoteId": 913_257_561,
                "exDate": "2024-06-10",
                "ratioNew": "10",
                "ratioOld": "1",
                "ticker": {"tickerId": 913_257_561, "symbol": "NVDA"}
            }
        ])
        .to_string()
        .into_bytes();
        let nvda = Instrument {
            symbol: "NVDA".to_string(),
            ..instrument(913_257_561, "NASDAQ", "US")
        };
        assert_eq!(
            actions::parse_actions(&body, ActionKind::Split, &nvda)
                .unwrap()
                .len(),
            1
        );
        // A response about another ticker never decorates this listing.
        let msft = Instrument {
            symbol: "MSFT".to_string(),
            ..instrument(951_003_401, "NASDAQ", "US")
        };
        assert!(actions::parse_actions(&body, ActionKind::Split, &msft)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn parses_search_rows_and_prefers_exact_us_listings() {
        let body = search_fixture();
        let rows = client::parse_search(&body).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].ticker_id, 913_255_767);
        assert_eq!(rows[0].exchange, "NASDAQ");
        assert_eq!(rows[0].security_type.as_deref(), Some("stock"));
    }

    #[test]
    fn parses_field_values_as_strings_and_flags_upcoming_events() {
        let body = json!([
            {
                "ticker": {"symbol": "AAOI"},
                "year": 2026, "quarter": 3,
                "startDate": "2026-11-05",
                "startDateTime": "2026-11-05T21:10:00.000+0000",
                "eps": "0.07", "epsEstimate": "0.01", "epsEstimateDate": "2026-11-05",
                "revenue": "269875000", "revenueEstimate": "266461750",
                "isActual": 1, "isUpcoming": 0, "timePeriod": 1
            },
            {
                "ticker": {"symbol": "AAOI"},
                "year": 2026, "quarter": 4,
                "startDate": "2027-02-24",
                "startDateTime": "2027-02-24T21:00:00.000+0000",
                "epsEstimate": "0.39", "epsEstimateDate": "2026-12-11",
                "revenueEstimate": "399880670",
                "isActual": 0, "isUpcoming": 1, "timePeriod": 1
            }
        ])
        .to_string()
        .into_bytes();
        let events = earnings::parse_earnings(&body, "AAOI", 913_255_767).unwrap();
        assert_eq!(events.len(), 2);
        let reported = &events[0];
        assert_eq!(reported.period_label(), "FY2026 Q3");
        assert_eq!(reported.actual_eps, Some(0.07));
        assert_eq!(reported.actual_revenue, Some(269_875_000.0));
        assert!((reported.surprise_eps().unwrap() - 6.0).abs() < 1e-9);
        assert!((reported.surprise_revenue().unwrap() - 0.0128).abs() < 1e-3);
        let next = &events[1];
        assert!(next.upcoming);
        assert_eq!(next.actual_eps, None);
        assert_eq!(next.estimated_eps, Some(0.39));
        assert_eq!(
            next.release_date,
            NaiveDate::from_ymd_opt(2027, 2, 24).unwrap()
        );
        assert_eq!(
            next.estimate_date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 11).unwrap())
        );
    }

    #[test]
    fn calendar_rows_carry_their_ticker_id() {
        let body = json!([
            {
                "ticker": {"tickerId": 913255767, "symbol": "AAOI"},
                "year": 2026, "quarter": 3, "startDate": "2026-11-05",
                "eps": "0.07", "isUpcoming": 0
            },
            {
                "ticker": {"tickerId": 913256135, "symbol": "AAPL"},
                "year": 2026, "quarter": 4, "startDate": "2027-01-27",
                "epsEstimate": "2.10", "isUpcoming": 1
            },
            {
                "ticker": {"symbol": "NOID"},
                "year": 2026, "quarter": 1, "startDate": "2026-05-07",
                "eps": "1.00", "isUpcoming": 0
            }
        ])
        .to_string()
        .into_bytes();
        let entries = earnings::parse_page(&body)
            .map(|(entries, _)| entries)
            .unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].0, Some(913_255_767));
        assert_eq!(entries[0].1.symbol, "AAOI");
        assert_eq!(entries[1].0, Some(913_256_135));
        assert!(entries[1].1.upcoming);
        assert_eq!(entries[2].0, None);
    }

    #[test]
    fn duplicate_quarters_keep_one_event() {
        let row = json!({
            "ticker": {"symbol": "AAOI"}, "year": 2026, "quarter": 3,
            "startDate": "2026-11-05", "eps": "0.07", "isUpcoming": 0
        });
        let body = json!([row, row]).to_string().into_bytes();
        let events = earnings::parse_earnings(&body, "AAOI", 913_255_767).unwrap();
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn zero_estimates_do_not_divide_by_zero() {
        let event = EarningsEvent {
            symbol: "AAOI".to_string(),
            fiscal_year: 2026,
            fiscal_quarter: 4,
            release_date: NaiveDate::from_ymd_opt(2027, 2, 24).unwrap(),
            release_at: None,
            actual_eps: Some(0.39),
            estimated_eps: Some(0.0),
            actual_revenue: None,
            estimated_revenue: None,
            estimate_date: None,
            upcoming: false,
            time_period: None,
        };
        assert_eq!(event.surprise_eps(), None);
    }

    fn instrument(ticker_id: u64, exchange: &str, region: &str) -> Instrument {
        Instrument {
            ticker_id,
            symbol: "ABCD".to_string(),
            name: "Example".to_string(),
            exchange: exchange.to_string(),
            region: region.to_string(),
            currency: "USD".to_string(),
            security_type: Some("stock".to_string()),
        }
    }

    #[test]
    fn a_preferred_venue_resolves_over_an_otc_row() {
        let resolution = client::resolve_rows(
            "ABCD".to_string(),
            vec![instrument(2, "OTCQX", "US"), instrument(1, "NASDAQ", "US")],
        );
        assert!(!resolution.is_ambiguous());
        assert_eq!(resolution.instrument.unwrap().ticker_id, 1);
        // Both listings stay listed so a picker can show what was rejected.
        assert_eq!(resolution.candidates.len(), 2);
    }

    #[test]
    fn two_equally_preferred_listings_are_ambiguous() {
        let resolution = client::resolve_rows(
            "ABCD".to_string(),
            vec![instrument(1, "NASDAQ", "US"), instrument(2, "NYSE", "US")],
        );
        assert!(resolution.is_ambiguous());
        assert!(resolution.instrument.is_none());
        assert_eq!(resolution.candidates.len(), 2);
    }

    #[test]
    fn two_us_venues_stay_ambiguous_even_with_a_foreign_row() {
        let resolution = client::resolve_rows(
            "ABCD".to_string(),
            vec![
                instrument(1, "NASDAQ", "US"),
                instrument(2, "NYSE", "US"),
                instrument(3, "HKEX", "HK"),
            ],
        );
        assert!(resolution.is_ambiguous());
        assert_eq!(resolution.candidates.len(), 3);
    }

    #[test]
    fn share_class_separators_match_webulls_spacing() {
        let mut spaced = instrument(1, "NYSE", "US");
        spaced.symbol = "BRK B".to_string();
        let resolution = client::resolve_rows("brk.b".to_string(), vec![spaced]);
        assert_eq!(resolution.instrument.unwrap().symbol, "BRK B");
        assert_eq!(resolution.symbol, "BRK.B");
    }

    #[test]
    fn an_unknown_symbol_is_missing_not_ambiguous() {
        let resolution = client::resolve_rows("ABCD".to_string(), Vec::new());
        assert!(resolution.is_missing());
        assert!(!resolution.is_ambiguous());
        assert!(resolution.instrument.is_none());
    }

    fn history_fixture() -> Vec<u8> {
        json!([{
            "tickerId": 913256135,
            "timeZone": "America/New_York",
            "hasMore": 1,
            "data": [
                "1798088400,343.58,345.67,345.83,342.60,342.43,12929927,344.87",
                "1798002000,342.47,342.43,343.11,340.38,341.54,24437843,342.21",
                "not-a-row"
            ]
        }])
        .to_string()
        .into_bytes()
    }

    #[test]
    fn history_rows_are_parsed_ascending_with_ohlc_and_volume() {
        let (bars, timezone, has_more) =
            history::parse_history(&history_fixture(), 913_256_135).unwrap();
        assert_eq!(timezone, "America/New_York");
        assert!(has_more);
        assert_eq!(bars.len(), 2);
        assert!(bars[0].time < bars[1].time);
        let last = &bars[1];
        assert_eq!(last.close.to_string(), "345.67");
        assert_eq!(last.open.to_string(), "343.58");
        assert_eq!(last.high.to_string(), "345.83");
        assert_eq!(last.low.to_string(), "342.60");
        assert_eq!(last.volume, 12_929_927);
        assert_eq!(
            last.vwap.map(|value| value.to_string()),
            Some("344.87".into())
        );
    }

    #[test]
    fn a_history_row_for_another_ticker_is_refused() {
        assert!(history::parse_history(&history_fixture(), 7).is_err());
    }

    fn quote_fixture() -> Vec<u8> {
        json!([
            {
                "tickerId": 913256135, "symbol": "AAPL", "name": "Apple Inc",
                "disExchangeCode": "NASDAQ", "currencyCode": "USD", "template": "stock",
                "close": "345.67", "preClose": "342.43", "change": "3.24",
                "changeRatio": "0.0095", "pPrice": "345.53", "pChRatio": "-0.0004",
                "volume": "12929927", "marketValue": "5023339351940.00",
                "tradeTime": "2026-12-24T21:59:51.976+0000", "tradeStatus": "D"
            },
            {
                "tickerId": 999, "symbol": "OTHER", "name": "Other",
                "disExchangeCode": "NYSE", "currencyCode": "USD", "template": "stock",
                "close": "1.00"
            }
        ])
        .to_string()
        .into_bytes()
    }

    #[test]
    fn parses_quote_rows_and_keeps_only_requested_tickers() {
        let quotes = client::parse_quotes(&quote_fixture(), &[913_256_135]).unwrap();
        assert_eq!(quotes.len(), 1);
        let quote = &quotes[0];
        assert_eq!(quote.symbol, "AAPL");
        assert_eq!(quote.exchange, "NASDAQ");
        assert_eq!(quote.price, Some(345.67));
        assert_eq!(quote.previous_close, Some(342.43));
        assert_eq!(quote.change_ratio, Some(0.0095));
        assert_eq!(quote.extended_price, Some(345.53));
        assert_eq!(quote.volume, Some(12_929_927));
        assert_eq!(
            quote.quote_at.map(|at| at.to_string()),
            Some("2026-12-24 21:59:51.976 UTC".to_string())
        );
        assert_eq!(quote.trade_status.as_deref(), Some("D"));
    }

    #[test]
    fn a_quote_row_without_numbers_stays_empty() {
        let body = json!([{ "tickerId": 7, "symbol": "X", "name": "X" }])
            .to_string()
            .into_bytes();
        let quotes = client::parse_quotes(&body, &[7]).unwrap();
        assert_eq!(quotes.len(), 1);
        assert_eq!(quotes[0].price, None);
        assert_eq!(quotes[0].quote_at, None);
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn live_corporate_actions_match_known_splits_and_dividends() {
        let client = WebullClient::discover();
        let nvda = client.lookup("NVDA").await.unwrap().expect("NVDA");
        let (splits, _) = client
            .corporate_actions_with_fetch(
                &nvda,
                "2024-01-01".parse().unwrap(),
                "2024-12-31".parse().unwrap(),
            )
            .await
            .unwrap();
        let split = splits
            .iter()
            .find(|action| action.ex_date.to_string() == "2024-06-10")
            .expect("NVDA 10-for-1 split");
        assert_eq!(split.ratio_label().as_deref(), Some("10:1"));

        let aapl = client.lookup("AAPL").await.unwrap().expect("AAPL");
        let (actions, _) = client
            .corporate_actions_with_fetch(
                &aapl,
                "2026-01-01".parse().unwrap(),
                "2026-12-31".parse().unwrap(),
            )
            .await
            .unwrap();
        let dividend = actions
            .iter()
            .find(|action| action.kind == ActionKind::Dividend)
            .expect("AAPL dividend");
        assert!(dividend.amount.is_some_and(|amount| amount > 0.0));
        assert!(dividend.ex_date <= dividend.pay_date.unwrap_or(dividend.ex_date));
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn live_batch_actions_stay_grouped_by_listing() {
        let client = WebullClient::discover();
        let aapl = client.lookup("AAPL").await.unwrap().expect("AAPL");
        let nvda = client.lookup("NVDA").await.unwrap().expect("NVDA");
        let (grouped, _) = client
            .corporate_actions_many(
                &[aapl.clone(), nvda.clone()],
                "2026-01-01".parse().unwrap(),
                "2026-12-31".parse().unwrap(),
                &[ActionKind::Dividend, ActionKind::Split],
            )
            .await
            .unwrap();
        let aapl_rows = grouped.get(&aapl.ticker_id).expect("AAPL dividends");
        assert!(aapl_rows.iter().all(|row| row.ticker_id == aapl.ticker_id));
        assert!(aapl_rows
            .iter()
            .any(|row| row.kind == ActionKind::Dividend && row.amount.is_some()));
        let nvda_rows = grouped.get(&nvda.ticker_id).expect("NVDA dividends");
        assert!(nvda_rows.iter().all(|row| row.ticker_id == nvda.ticker_id));
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn weekly_history_is_split_adjusted_across_known_splits() {
        // NVDA split 10:1 on 2024-06-10 and TSLA 3:1 on 2022-08-25. Unadjusted
        // bars would make the week before the split about 10x or 3x the week
        // after; adjusted bars keep the ratio near one.
        let client = WebullClient::discover();
        for (symbol, before_date, after_date) in [
            ("NVDA", "2024-06-07", "2024-06-14"),
            ("TSLA", "2022-08-19", "2022-08-26"),
        ] {
            let instrument = client.lookup(symbol).await.unwrap().expect(symbol);
            let batch = client
                .history(&instrument, HistoryInterval::Weekly)
                .await
                .unwrap();
            let close_on = |date: &str| {
                batch
                    .bars
                    .iter()
                    .find(|bar| bar.time.date_naive().to_string() == date)
                    .map(|bar| bar.close)
            };
            let before = close_on(before_date).unwrap_or_else(|| panic!("{symbol} {before_date}"));
            let after = close_on(after_date).unwrap_or_else(|| panic!("{symbol} {after_date}"));
            let ratio = before / after;
            assert!(
                (ratio - Decimal::ONE).abs() < Decimal::new(15, 2),
                "{symbol} weekly close ratio {ratio} suggests unadjusted bars"
            );
        }
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn live_daily_and_weekly_history_are_populated() {
        let client = WebullClient::discover();
        let instrument = client.lookup("AAPL").await.unwrap().expect("AAPL");
        let daily = client
            .history(&instrument, HistoryInterval::Daily)
            .await
            .unwrap();
        assert!(daily.bars.len() > 200, "{}", daily.bars.len());
        assert_eq!(daily.timezone, "America/New_York");
        assert!(daily.bars.last().unwrap().close > rust_decimal::Decimal::ZERO);
        let weekly = client
            .history(&instrument, HistoryInterval::Weekly)
            .await
            .unwrap();
        assert!(weekly.bars.len() > 200, "{}", weekly.bars.len());
        assert!(weekly.bars[0].time < weekly.bars.last().unwrap().time);
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn live_quote_batch_reports_missing_tickers() {
        let client = WebullClient::discover();
        let mut instruments = Vec::new();
        for symbol in ["AAPL", "AAOI"] {
            instruments.push(client.lookup(symbol).await.unwrap().expect(symbol));
        }
        let batch = client.quotes(&instruments).await.unwrap();
        assert_eq!(batch.quotes.len(), 2, "{:?}", batch.missing);
        for quote in &batch.quotes {
            assert!(quote.price.is_some(), "{}", quote.symbol);
            if let Some(at) = quote.quote_at {
                assert!(at <= batch.fetched_at);
            }
        }
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn live_batched_earnings_group_by_ticker() {
        let client = WebullClient::discover();
        let mut instruments = Vec::new();
        for symbol in ["AAOI", "AAPL", "MSFT"] {
            instruments.push(client.lookup(symbol).await.unwrap().expect(symbol));
        }
        let start = NaiveDate::from_ymd_opt(2025, 6, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2027, 12, 31).unwrap();
        let (grouped, fetched_at) = client
            .earnings_many(&instruments, start, end)
            .await
            .unwrap();
        assert!(fetched_at <= chrono::Utc::now());
        for instrument in &instruments {
            let events = grouped
                .get(&instrument.ticker_id)
                .unwrap_or_else(|| panic!("{} missing from batch", instrument.symbol));
            assert!(!events.is_empty());
            assert!(events.iter().all(|event| event.symbol == instrument.symbol));
        }
    }

    #[tokio::test]
    #[ignore = "live Webull guest endpoint"]
    async fn live_lookup_and_earnings_round_trip() {
        let client = WebullClient::discover();
        let instrument = client.lookup("AAOI").await.unwrap().expect("AAOI");
        assert_eq!(instrument.symbol, "AAOI");
        let start = NaiveDate::from_ymd_opt(2025, 6, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2027, 12, 31).unwrap();
        let events = client.earnings(&instrument, start, end).await.unwrap();
        assert!(events.iter().any(|event| event.upcoming));
    }
}
