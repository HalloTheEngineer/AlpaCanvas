//! Source-aware market-data refresh helpers.
//!
//! Account, positions, orders, equity, and the Alpaca stream remain Alpaca
//! concerns. This module only switches chart bars and watchlist quotes.

use super::bars::{merge_rest_bars, refresh};
use super::quotes::{refresh_quotes as refresh_alpaca_quotes, send_symbol_not_found, QuoteCache};
use super::streams::StreamSet;
use super::tv::TvMarket;
use super::types::{CachedSeries, RefreshTarget, Step, Update};
use crate::gui::history::MAX_LOADED_BARS;
use crate::gui::state::MarketDataSource;
use alpa_client::{AlpacaClient, BarsCache};
use alpa_domain::{Feed, Timeframe};
use alpa_tradingview::TvError;
use async_channel::Sender;
use std::collections::HashMap;
use std::time::Instant;

pub(super) struct MarketRefresh<'a> {
    pub source: MarketDataSource,
    pub tv: &'a mut TvMarket,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh_bars(
    market: &mut MarketRefresh<'_>,
    client: &AlpacaClient,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    full: bool,
    disk_cache: &BarsCache,
    symbol_ok: &mut bool,
    invalid: &mut HashMap<String, Instant>,
) -> Step {
    refresh_bars_with(
        market,
        client,
        updates,
        target,
        cache,
        full,
        disk_cache,
        symbol_ok,
        invalid,
        &WEBULL_HISTORY,
        crate::research::webull_capability("history"),
    )
    .await
}

/// The refresh with its fallback source supplied, so a test can drive the
/// whole primary-to-fallback path without a network.
#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh_bars_with(
    market: &mut MarketRefresh<'_>,
    client: &AlpacaClient,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    full: bool,
    disk_cache: &BarsCache,
    symbol_ok: &mut bool,
    invalid: &mut HashMap<String, Instant>,
    history: &dyn FallbackHistory,
    fallback_enabled: bool,
) -> Step {
    if market.source == MarketDataSource::Alpaca {
        if target.symbol.contains(':') {
            *symbol_ok = false;
            let _ = updates
                .send(crate::gui::engine::Update::SymbolNotFound {
                    symbol: target.symbol.to_string(),
                    message: format!("{} needs the TradingView market-data source", target.symbol),
                })
                .await;
            return Step::Continue;
        }
        let step = refresh(
            client, updates, target, cache, full, disk_cache, symbol_ok, invalid,
        )
        .await;
        webull_fallback(updates, target, cache, fallback_enabled, history).await;
        return step;
    }
    let step = fetch_tv_bars(market.tv, updates, target, cache, symbol_ok, invalid).await;
    webull_fallback(updates, target, cache, fallback_enabled, history).await;
    step
}

/// History the chart may fall back to. The chart only calls it when the
/// primary provider returned no usable series, and the answer is a boxed
/// future so tests can supply a series without a network.
/// A fallback series together with the provider's observation time, so a
/// cached answer does not read as freshly fetched.
pub(super) type FallbackSeries = (Vec<alpa_domain::Bar>, chrono::DateTime<chrono::Utc>);

pub(super) type FallbackFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Option<FallbackSeries>> + Send + 'a>>;

pub(super) trait FallbackHistory {
    fn bars<'a>(
        &'a self,
        symbol: &'a str,
        interval: alpa_webull::HistoryInterval,
        selected: Option<alpa_webull::Instrument>,
    ) -> FallbackFuture<'a>;
}

struct WebullHistory;

impl FallbackHistory for WebullHistory {
    fn bars<'a>(
        &'a self,
        symbol: &'a str,
        interval: alpa_webull::HistoryInterval,
        selected: Option<alpa_webull::Instrument>,
    ) -> FallbackFuture<'a> {
        Box::pin(webull_history(symbol, interval, selected))
    }
}

static WEBULL_HISTORY: WebullHistory = WebullHistory;

/// Show anonymous Webull daily or weekly history when the selected provider
/// produced no usable series. The update carries a fallback flag, so the chart
/// skips live merges, indicators, and watchlist price effects.
async fn webull_fallback(
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &HashMap<(String, Timeframe, Feed), CachedSeries>,
    capable: bool,
    history: &dyn FallbackHistory,
) {
    let key = (target.symbol.to_string(), target.timeframe, target.feed);
    let primary_has_bars = cache
        .get(&key)
        .is_some_and(|series| !series.bars.is_empty());
    let Some(interval) = fallback_interval(capable, target.timeframe, primary_has_bars) else {
        return;
    };
    let selected = crate::gui::search_webull::listing_for(target.symbol);
    if selected.as_ref().map(|instrument| instrument.ticker_id) != target.fallback.listing {
        return;
    }
    let mut changes = target.selection_changes.clone();
    let bars = tokio::select! {
        biased;
        // Stop waiting and leave the cache alone if the chart has moved on.
        _ = changes.wait_for(|generation| *generation != target.fallback.generation) => return,
        bars = history.bars(target.symbol, interval, selected) => bars,
    };
    let Some((bars, fetched_at)) = bars else {
        return;
    };
    let _ = updates
        .send(Update::Bars {
            symbol: target.symbol.to_string(),
            timeframe: target.timeframe,
            bars,
            // The provider's observation time, so a cached series does not read
            // as freshly updated.
            at: fetched_at,
            cached: false,
            fallback: Some(target.fallback),
        })
        .await;
}

/// The Webull interval a chart falls back to, or `None` when the fallback
/// must not run. Only daily and weekly guest history is validated enough to
/// display, and a provider that returned bars is never overridden.
pub(super) fn fallback_interval(
    capable: bool,
    timeframe: Timeframe,
    primary_has_bars: bool,
) -> Option<alpa_webull::HistoryInterval> {
    if !capable || primary_has_bars {
        return None;
    }
    match timeframe {
        Timeframe::Day1 => Some(alpa_webull::HistoryInterval::Daily),
        Timeframe::Week1 => Some(alpa_webull::HistoryInterval::Weekly),
        _ => None,
    }
}

const FALLBACK_BARS: usize = 260;

async fn webull_history(
    symbol: &str,
    interval: alpa_webull::HistoryInterval,
    selected: Option<alpa_webull::Instrument>,
) -> Option<(Vec<alpa_domain::Bar>, chrono::DateTime<chrono::Utc>)> {
    let client = alpa_webull::WebullClient::discover();
    let requested = selected.as_ref().map(|listing| listing.ticker_id);
    let instrument = match selected {
        Some(instrument) => instrument,
        None => client.resolution(symbol).await.ok()?.instrument?,
    };
    let batch = client.history(&instrument, interval).await.ok()?;
    let current = crate::gui::search_webull::listing_for(symbol).map(|listing| listing.ticker_id);
    fallback_bars(requested, current, batch.bars).map(|bars| (bars, batch.fetched_at))
}

/// The bars a fallback update may show. Choosing another venue while the
/// request ran makes the series stale, an empty answer is not a series, and a
/// long series is trimmed to its newest candles.
pub(super) fn fallback_bars(
    requested: Option<u64>,
    current: Option<u64>,
    bars: Vec<alpa_domain::Bar>,
) -> Option<Vec<alpa_domain::Bar>> {
    if current != requested {
        return None;
    }
    let bars = if bars.len() > FALLBACK_BARS {
        bars[bars.len() - FALLBACK_BARS..].to_vec()
    } else {
        bars
    };
    (!bars.is_empty()).then_some(bars)
}

async fn fetch_tv_bars(
    tv: &mut TvMarket,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    symbol_ok: &mut bool,
    invalid: &mut HashMap<String, Instant>,
) -> Step {
    let symbol = target.symbol;
    let timeframe = target.timeframe;
    let key = (symbol.to_string(), timeframe, target.feed);
    let limit = match timeframe {
        Timeframe::Day1 | Timeframe::Week1 | Timeframe::Month1 => 260,
        _ => 300,
    };
    match tv.bars(symbol, timeframe, limit).await {
        Ok(bars) => {
            *symbol_ok = true;
            invalid.remove(symbol);
            // Keep bars added by a viewport backfill; the periodic fetch only
            // refreshes the newest window.
            let mut merged = cache
                .get(&key)
                .map(|series| series.bars.clone())
                .unwrap_or_default();
            merge_rest_bars(&mut merged, bars, MAX_LOADED_BARS);
            cache.insert(
                key,
                CachedSeries {
                    bars: merged.clone(),
                    updated_at: Instant::now(),
                    full_at: Instant::now(),
                    disk_saved_at: Instant::now(),
                },
            );
            let _ = updates
                .send(Update::Bars {
                    symbol: symbol.to_string(),
                    timeframe,
                    bars: merged,
                    at: chrono::Utc::now(),
                    cached: false,
                    fallback: None,
                })
                .await;
        }
        Err(TvError::Symbol(_)) => {
            *symbol_ok = false;
            invalid.insert(symbol.to_string(), Instant::now());
            send_symbol_not_found(updates, symbol).await;
        }
        Err(error) => {
            let _ = updates
                .send(Update::Error(format!("{symbol} bars: {error}")))
                .await;
        }
    }
    Step::Continue
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh_quotes(
    market: &mut MarketRefresh<'_>,
    client: &AlpacaClient,
    updates: &Sender<Update>,
    quotes: &mut QuoteCache,
    symbols: &[String],
    feed: Feed,
    market_open: bool,
    invalid: &HashMap<String, Instant>,
) {
    if market.source == MarketDataSource::Alpaca {
        refresh_alpaca_quotes(client, updates, quotes, symbols, feed, market_open, invalid).await;
        return;
    }
    match market.tv.quotes(symbols).await {
        Ok(quotes) => {
            for quote in quotes {
                tracing::debug!(
                    symbol = %quote.requested,
                    mode = ?quote.update_mode,
                    "TradingView quote"
                );
                let _ = updates
                    .send(Update::WatchQuote {
                        source: crate::gui::state::MarketDataSource::TradingView,
                        symbol: quote.requested,
                        price: Some(quote.last),
                        extended: quote.extended,
                        trade_at: quote.trade_at,
                        extended_trade_at: quote.extended_trade_at,
                        last_close: quote.regular_close,
                        prior_close: quote.previous_close,
                        last_close_date: None,
                        direct_change: quote.change_percent,
                    })
                    .await;
            }
        }
        Err(error) => {
            tracing::debug!(%error, "TradingView quote refresh failed");
        }
    }
}

/// The Alpaca stream still provides positions, but never selected/watchlist
/// market data while TradingView is the chart source.
#[allow(clippy::too_many_arguments)]
pub(super) fn restart_streams(
    streams: &mut StreamSet,
    client: &AlpacaClient,
    source: MarketDataSource,
    symbol: &str,
    symbol_ok: bool,
    watchlist: &[String],
    positions: &[String],
    feed: Feed,
    updates: &Sender<Update>,
) {
    if !client.auth().can_stream() {
        return;
    }
    if source == MarketDataSource::TradingView {
        streams.restart(client.auth(), "", false, &[], positions, feed, updates);
    } else {
        streams.restart(
            client.auth(),
            symbol,
            symbol_ok,
            watchlist,
            positions,
            feed,
            updates,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_runs_only_for_daily_and_weekly_when_the_primary_is_empty() {
        assert_eq!(
            fallback_interval(true, Timeframe::Day1, false),
            Some(alpa_webull::HistoryInterval::Daily)
        );
        assert_eq!(
            fallback_interval(true, Timeframe::Week1, false),
            Some(alpa_webull::HistoryInterval::Weekly)
        );
        // Intraday guest bars are not validated, so they never fall back.
        assert!(fallback_interval(true, Timeframe::Min5, false).is_none());
        assert!(fallback_interval(true, Timeframe::Hour1, false).is_none());
        assert!(fallback_interval(true, Timeframe::Month1, false).is_none());
    }

    #[test]
    fn fallback_never_overrides_a_provider_that_returned_bars() {
        assert!(fallback_interval(true, Timeframe::Day1, true).is_none());
        assert!(fallback_interval(false, Timeframe::Day1, false).is_none());
        assert!(fallback_interval(false, Timeframe::Week1, false).is_none());
    }

    fn bar(close: i64) -> alpa_domain::Bar {
        let value = rust_decimal::Decimal::from(close);
        alpa_domain::Bar {
            time: chrono::DateTime::from_timestamp(1_763_000_000 + close, 0).unwrap(),
            open: value,
            high: value,
            low: value,
            close: value,
            volume: 1,
            trade_count: None,
            vwap: None,
        }
    }

    #[test]
    fn fallback_bars_are_dropped_when_the_listing_changes() {
        let bars = vec![bar(1), bar(2)];
        // The session moved from AAOI to another venue mid-request.
        assert!(fallback_bars(Some(913_255_767), Some(916_040_668), bars.clone()).is_none());
        // A symbol that resolved a new listing during the request is stale too.
        assert!(fallback_bars(None, Some(913_255_767), bars.clone()).is_none());
        assert!(fallback_bars(Some(913_255_767), Some(913_255_767), bars).is_some());
    }

    #[test]
    fn fallback_bars_keep_the_newest_window_and_never_an_empty_series() {
        assert!(fallback_bars(Some(1), Some(1), Vec::new()).is_none());
        let bars = (0..FALLBACK_BARS + 5)
            .map(|index| bar(index as i64))
            .collect();
        let kept = fallback_bars(Some(1), Some(1), bars).expect("trimmed series");
        assert_eq!(kept.len(), FALLBACK_BARS);
        // The oldest candles are dropped, so the series still ends on the
        // latest close.
        assert_eq!(
            kept.first().map(|bar| bar.close),
            Some(rust_decimal::Decimal::from(5))
        );
        assert_eq!(
            kept.last().map(|bar| bar.close),
            Some(rust_decimal::Decimal::from((FALLBACK_BARS + 4) as i64))
        );
    }

    struct FakeHistory(Option<Vec<alpa_domain::Bar>>);

    /// The observation time a fallback series carries. A fixed past instant
    /// makes a status line that says "now" visible in a test.
    fn observed_at() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::from_timestamp(1_792_000_000, 0).expect("timestamp")
    }

    impl FallbackHistory for FakeHistory {
        fn bars<'a>(
            &'a self,
            _symbol: &'a str,
            _interval: alpa_webull::HistoryInterval,
            _selected: Option<alpa_webull::Instrument>,
        ) -> FallbackFuture<'a> {
            let bars = self.0.clone();
            Box::pin(async move { bars.map(|bars| (bars, observed_at())) })
        }
    }

    fn target<'a>(
        symbol: &'a str,
        selection_changes: &'a tokio::sync::watch::Receiver<u64>,
    ) -> RefreshTarget<'a> {
        RefreshTarget {
            symbol,
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            fallback: Default::default(),
            selection_changes,
        }
    }

    fn cached(bars: Vec<alpa_domain::Bar>) -> CachedSeries {
        CachedSeries {
            bars,
            updated_at: Instant::now(),
            full_at: Instant::now(),
            disk_saved_at: Instant::now(),
        }
    }

    #[tokio::test]
    async fn a_fallback_update_carries_the_series_and_the_display_only_flag() {
        let (updates, receiver) = async_channel::bounded(4);
        let cache = HashMap::new();
        let history = FakeHistory(Some(vec![bar(1), bar(2)]));
        let (_selection, changes) = tokio::sync::watch::channel(0);
        webull_fallback(&updates, target("AAOI", &changes), &cache, true, &history).await;
        match receiver.try_recv().expect("fallback update") {
            Update::Bars {
                symbol,
                timeframe,
                bars,
                cached,
                fallback,
                at,
            } => {
                assert_eq!(symbol, "AAOI");
                assert_eq!(timeframe, Timeframe::Day1);
                assert_eq!(bars.len(), 2);
                assert!(!cached);
                assert_eq!(fallback, Some(Default::default()));
                // The provider's observation time, not the dispatch time.
                assert_eq!(at, observed_at());
            }
            _ => panic!("expected a bars update"),
        }
        assert!(receiver.try_recv().is_err(), "exactly one update");
    }

    #[tokio::test]
    async fn no_fallback_update_without_a_reason_to_show_one() {
        let history = FakeHistory(Some(vec![bar(1)]));
        // The primary provider already has bars for this key.
        let mut cache = HashMap::new();
        cache.insert(
            ("AAOI".to_string(), Timeframe::Day1, Feed::Iex),
            cached(vec![bar(1)]),
        );
        let (updates, receiver) = async_channel::bounded(4);
        let (_selection, changes) = tokio::sync::watch::channel(0);
        webull_fallback(&updates, target("AAOI", &changes), &cache, true, &history).await;
        assert!(receiver.try_recv().is_err());

        // The capability is off.
        let (updates, receiver) = async_channel::bounded(4);
        let (_selection, changes) = tokio::sync::watch::channel(0);
        webull_fallback(
            &updates,
            target("AAOI", &changes),
            &HashMap::new(),
            false,
            &history,
        )
        .await;
        assert!(receiver.try_recv().is_err());

        // The provider had nothing usable.
        let empty = FakeHistory(None);
        let (updates, receiver) = async_channel::bounded(4);
        let (_selection, changes) = tokio::sync::watch::channel(0);
        webull_fallback(
            &updates,
            target("AAOI", &changes),
            &HashMap::new(),
            true,
            &empty,
        )
        .await;
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn the_fallback_is_planned_from_the_primary_outcome() {
        // A primary that returned bars owns the chart; an empty answer does not.
        assert!(fallback_interval(true, Timeframe::Day1, true).is_none());
        assert_eq!(
            fallback_interval(true, Timeframe::Day1, false),
            Some(alpa_webull::HistoryInterval::Daily)
        );
        // A failed refresh leaves the cached primary series in place, so the
        // chart keeps its provider instead of switching mid-session.
        assert!(fallback_interval(true, Timeframe::Day1, true).is_none());
        // With no cached series at all the chart would otherwise be blank.
        assert_eq!(
            fallback_interval(true, Timeframe::Week1, false),
            Some(alpa_webull::HistoryInterval::Weekly)
        );
        // The Webull capability still gates everything.
        assert!(fallback_interval(false, Timeframe::Day1, false).is_none());
    }

    const PRIMARY_BARS: &str = r#"{"bars":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":10}],"symbol":"AAOI","next_page_token":null}"#;
    const NO_BARS: &str = r#"{"bars":[],"symbol":"AAOI","next_page_token":null}"#;

    /// A local HTTP server that answers every request with one fixed body, so
    /// `refresh_bars` can be driven without a network or credentials.
    fn mock_server(status: &'static str, body: &'static str) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        format!("http://{address}")
    }

    fn test_client(base: &str) -> AlpacaClient {
        AlpacaClient::with_network(
            alpa_client::Auth {
                credentials: alpa_client::Credentials::ApiKey {
                    key: alpa_client::SecretString::new("PKTEST"),
                    secret: alpa_client::SecretString::new("SKTEST"),
                },
                source: alpa_client::AuthSource::EnvApiKey,
                profile: "test".to_string(),
                base_url: base.parse().expect("base url"),
                data_url: base.parse().expect("data url"),
                live: false,
                secret_backend: "file",
                warnings: Vec::new(),
                ws_url_override: None,
            },
            alpa_client::NetworkTap::new(&std::sync::Arc::new(alpa_client::NetworkMonitor::new())),
        )
        .expect("client")
    }

    /// A fallback source that counts how often the chart asked for a series.
    struct RecordingHistory {
        bars: Option<Vec<alpa_domain::Bar>>,
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl FallbackHistory for RecordingHistory {
        fn bars<'a>(
            &'a self,
            _symbol: &'a str,
            _interval: alpa_webull::HistoryInterval,
            _selected: Option<alpa_webull::Instrument>,
        ) -> FallbackFuture<'a> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let bars = self.bars.clone();
            Box::pin(async move { bars.map(|bars| (bars, observed_at())) })
        }
    }

    async fn refresh_once(
        base: &str,
        timeframe: Timeframe,
        cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
        history: &dyn FallbackHistory,
    ) -> Vec<Update> {
        let client = test_client(base);
        let (updates, receiver) = async_channel::bounded(8);
        let disk = BarsCache::new_at(std::env::temp_dir().join("alpa-market-tests"));
        let mut tv = TvMarket::new(None, false);
        let mut market = MarketRefresh {
            source: MarketDataSource::Alpaca,
            tv: &mut tv,
        };
        let mut symbol_ok = false;
        let mut invalid = HashMap::new();
        let (_selection, changes) = tokio::sync::watch::channel(0);
        refresh_bars_with(
            &mut market,
            &client,
            &updates,
            RefreshTarget {
                symbol: "AAOI",
                timeframe,
                feed: Feed::Iex,
                fallback: Default::default(),
                selection_changes: &changes,
            },
            cache,
            true,
            &disk,
            &mut symbol_ok,
            &mut invalid,
            history,
            true,
        )
        .await;
        let mut seen = Vec::new();
        while let Ok(update) = receiver.try_recv() {
            seen.push(update);
        }
        seen
    }

    /// The bars updates in order, as `(display_only, series length)`.
    fn bar_updates(updates: &[Update]) -> Vec<(bool, usize)> {
        updates
            .iter()
            .filter_map(|update| match update {
                Update::Bars { bars, fallback, .. } => Some((fallback.is_some(), bars.len())),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn a_primary_series_is_shown_and_the_fallback_is_never_asked() {
        let base = mock_server("200 OK", PRIMARY_BARS);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let history = RecordingHistory {
            bars: Some(vec![bar(1), bar(2)]),
            calls: calls.clone(),
        };
        let mut cache = HashMap::new();
        let updates = refresh_once(&base, Timeframe::Day1, &mut cache, &history).await;

        assert_eq!(bar_updates(&updates), vec![(false, 1)]);
        assert!(cache.contains_key(&("AAOI".to_string(), Timeframe::Day1, Feed::Iex)));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn an_empty_primary_series_still_falls_back() {
        let base = mock_server("200 OK", NO_BARS);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let history = RecordingHistory {
            bars: Some(vec![bar(1), bar(2)]),
            calls: calls.clone(),
        };
        let mut cache = HashMap::new();
        let updates = refresh_once(&base, Timeframe::Day1, &mut cache, &history).await;

        // The primary reports an empty window first; the fallback then owns the
        // chart, and the cached primary series stays empty so a later refresh
        // keeps asking the provider instead of treating it as covered.
        assert_eq!(bar_updates(&updates), vec![(false, 0), (true, 2)]);
        assert!(cache
            .get(&("AAOI".to_string(), Timeframe::Day1, Feed::Iex))
            .is_none_or(|series| series.bars.is_empty()));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn intraday_timeframes_never_fall_back() {
        let base = mock_server("200 OK", NO_BARS);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let history = RecordingHistory {
            bars: Some(vec![bar(1)]),
            calls: calls.clone(),
        };
        let mut cache = HashMap::new();
        let updates = refresh_once(&base, Timeframe::Min5, &mut cache, &history).await;

        // The primary may report an empty window, but no display-only series is
        // ever attached to an intraday timeframe.
        assert!(bar_updates(&updates).iter().all(|(fallback, _)| !fallback));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_failed_primary_falls_back_and_a_later_success_replaces_it() {
        let failing = mock_server("500 Internal Server Error", r#"{"message":"boom"}"#);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let history = RecordingHistory {
            bars: Some(vec![bar(1), bar(2)]),
            calls: calls.clone(),
        };
        let mut cache = HashMap::new();
        let updates = refresh_once(&failing, Timeframe::Day1, &mut cache, &history).await;
        assert_eq!(bar_updates(&updates), vec![(true, 2)]);

        // Recovery: the provider answers again, and its whole series replaces
        // the display-only one instead of merging with it.
        let working = mock_server("200 OK", PRIMARY_BARS);
        let updates = refresh_once(&working, Timeframe::Day1, &mut cache, &history).await;
        assert_eq!(bar_updates(&updates), vec![(false, 1)]);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
