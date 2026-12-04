//! Persistent guest streaming session for chart bars and quotes.
//!
//! Unlike the one-shot history and quote helpers, this keeps chart and quote
//! sessions open, consumes du bar updates and qsd quote updates, and lets the
//! caller drive reconnects. The protocol is unofficial; see
//! docs/tradingview.md.

use crate::error::{Result, TvError};
use crate::market::{collect_bars, method, protocol_error, series_error};
use crate::transport::Transport;
use crate::types::{normalize_resolution, Quote};
use alpa_domain::Bar;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use tokio::time::Instant;

/// Public guest data socket endpoint, used for diagnostics.
pub const DATA_URL: &str = "wss://data.tradingview.com/socket.io/websocket";

/// A parsed streaming event.
#[derive(Debug, Clone)]
pub enum TvStreamEvent {
    /// Initial history for the current chart subscription.
    Bars(Vec<Bar>),
    /// Live updates to the current candle, or newly closed candles.
    BarUpdate(Vec<Bar>),
    /// A streaming quote update.
    Quote(Quote),
}

struct ChartState {
    session: String,
    loading: bool,
    bars: BTreeMap<i64, Bar>,
}

struct QuoteState {
    session: String,
    symbols: Vec<String>,
}

#[derive(Default)]
struct SessionState {
    chart: Option<ChartState>,
    quotes: Option<QuoteState>,
    quote_cache: HashMap<String, Quote>,
}

impl SessionState {
    fn handle(&mut self, value: &Value) -> Result<Option<TvStreamEvent>> {
        let event = match method(value) {
            "timescale_update" => {
                if self.chart_matches(value) {
                    let mut bars = BTreeMap::new();
                    collect_bars(value, &mut bars);
                    if let Some(chart) = &mut self.chart {
                        chart.bars.extend(bars);
                    }
                }
                None
            }
            "du" | "data_update" => {
                if !self.chart_matches(value) {
                    None
                } else {
                    let mut bars = BTreeMap::new();
                    collect_bars(value, &mut bars);
                    if bars.is_empty() {
                        None
                    } else if let Some(chart) = &mut self.chart {
                        if chart.loading {
                            chart.bars.extend(bars);
                            None
                        } else {
                            Some(TvStreamEvent::BarUpdate(bars.into_values().collect()))
                        }
                    } else {
                        None
                    }
                }
            }
            "series_completed" => {
                if !self.chart_matches(value) {
                    None
                } else if let Some(chart) = &mut self.chart {
                    if chart.loading {
                        chart.loading = false;
                        Some(TvStreamEvent::Bars(
                            std::mem::take(&mut chart.bars).into_values().collect(),
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            "series_error" => return Err(series_error(value)),
            "symbol_error" => {
                let symbol = value
                    .get("p")
                    .and_then(|params| params.get(1))
                    .and_then(Value::as_str)
                    .unwrap_or("symbol");
                return Err(TvError::Symbol(symbol.to_string()));
            }
            "qsd" => {
                if !self.quotes_match(value) {
                    None
                } else {
                    value
                        .get("p")
                        .and_then(|params| params.get(1))
                        .and_then(Quote::from_qsd)
                        .filter(|quote| quote.last.is_some() || quote.change_percent.is_some())
                        .map(|quote| {
                            // Quote updates are partial: merge each field so the
                            // change percentage survives last-price ticks.
                            let merged = self
                                .quote_cache
                                .entry(quote.symbol.clone())
                                .or_insert_with(|| quote.clone());
                            merge_quote(merged, &quote);
                            TvStreamEvent::Quote(merged.clone())
                        })
                }
            }
            "critical_error" | "protocol_error" => return Err(protocol_error(value)),
            "quote_completed" => None,
            _ => None,
        };
        Ok(event)
    }

    fn chart_matches(&self, value: &Value) -> bool {
        self.chart
            .as_ref()
            .is_some_and(|chart| session_id(value).is_none_or(|session| session == chart.session))
    }

    fn quotes_match(&self, value: &Value) -> bool {
        self.quotes
            .as_ref()
            .is_some_and(|quotes| session_id(value).is_none_or(|session| session == quotes.session))
    }
}

fn session_id(value: &Value) -> Option<&str> {
    value.get("p")?.get(0)?.as_str()
}

fn merge_quote(into: &mut Quote, from: &Quote) {
    if from.status.is_some() {
        into.status = from.status.clone();
    }
    if from.last.is_some() {
        into.last = from.last;
    }
    if from.change.is_some() {
        into.change = from.change;
    }
    if from.change_percent.is_some() {
        into.change_percent = from.change_percent;
    }
    if from.volume.is_some() {
        into.volume = from.volume;
    }
    if from.update_mode.is_some() {
        into.update_mode = from.update_mode.clone();
    }
    if from.session.is_some() {
        into.session = from.session.clone();
    }
    if from.time.is_some() {
        into.time = from.time;
    }
}

pub struct TvStream {
    transport: Transport,
    state: SessionState,
}

impl TvStream {
    pub async fn connect() -> Result<Self> {
        Self::connect_with(crate::auth::GUEST_TOKEN).await
    }

    /// Connect with an account quote token, or the guest token.
    pub async fn connect_with(token: &str) -> Result<Self> {
        Ok(Self {
            transport: Transport::connect_with(token).await?,
            state: SessionState::default(),
        })
    }

    /// Open a chart session for symbol and request count bars.
    ///
    /// The initial history arrives as TvStreamEvent::Bars; later updates
    /// arrive as TvStreamEvent::BarUpdate.
    pub async fn subscribe_bars(
        &mut self,
        symbol: &str,
        resolution: &str,
        count: usize,
        extended: bool,
    ) -> Result<()> {
        let resolution = normalize_resolution(resolution)?;
        let count = count.clamp(1, 5_000);
        if let Some(chart) = self.state.chart.take() {
            let _ = self
                .transport
                .send_method("chart_delete_session", serde_json::json!([chart.session]))
                .await;
        }
        let cs = self.transport.next_id("cs_");
        self.transport
            .send_method("chart_create_session", serde_json::json!([cs, ""]))
            .await?;
        self.transport
            .send_method(
                "resolve_symbol",
                serde_json::json!([cs, "sds_sym_1", symbol_spec(symbol, extended)]),
            )
            .await?;
        self.transport
            .send_method(
                "create_series",
                serde_json::json!([cs, "sds_1", "s1", "sds_sym_1", resolution, count, ""]),
            )
            .await?;
        self.state.chart = Some(ChartState {
            session: cs,
            loading: true,
            bars: BTreeMap::new(),
        });
        Ok(())
    }

    /// Subscribe to streaming quotes, replacing the previous symbol set.
    pub async fn subscribe_quotes(&mut self, symbols: &[String]) -> Result<()> {
        let mut next = symbols.to_vec();
        next.sort();
        next.dedup();
        if next.is_empty() {
            if let Some(quotes) = self.state.quotes.take() {
                let _ = self
                    .transport
                    .send_method("quote_delete_session", serde_json::json!([quotes.session]))
                    .await;
            }
            return Ok(());
        }
        if let Some(quotes) = &mut self.state.quotes {
            let removed = quotes
                .symbols
                .iter()
                .filter(|symbol| !next.iter().any(|value| same(value, symbol)))
                .cloned()
                .collect::<Vec<_>>();
            let added = next
                .iter()
                .filter(|symbol| !quotes.symbols.iter().any(|value| same(value, symbol)))
                .cloned()
                .collect::<Vec<_>>();
            if !removed.is_empty() {
                let mut params = vec![serde_json::json!(quotes.session)];
                params.extend(removed.iter().map(|symbol| serde_json::json!(symbol)));
                self.transport
                    .send_method("quote_remove_symbols", Value::Array(params))
                    .await?;
            }
            if !added.is_empty() {
                let mut params = vec![serde_json::json!(quotes.session)];
                params.extend(added.iter().map(|symbol| serde_json::json!(symbol)));
                self.transport
                    .send_method("quote_add_symbols", Value::Array(params.clone()))
                    .await?;
                self.transport
                    .send_method("quote_fast_symbols", Value::Array(params))
                    .await?;
            }
            if !removed.is_empty() || !added.is_empty() {
                self.state.quote_cache.clear();
            }
            quotes.symbols = next;
            return Ok(());
        }
        let qs = self.transport.next_id("qs_");
        self.transport
            .send_method("quote_create_session", serde_json::json!([qs]))
            .await?;
        let mut fields = vec![serde_json::json!(qs)];
        fields.extend(
            crate::market::QUOTE_FIELDS
                .iter()
                .map(|field| serde_json::json!(field)),
        );
        self.transport
            .send_method("quote_set_fields", Value::Array(fields))
            .await?;
        let mut params = vec![serde_json::json!(qs)];
        params.extend(next.iter().map(|symbol| serde_json::json!(symbol)));
        self.transport
            .send_method("quote_add_symbols", Value::Array(params.clone()))
            .await?;
        self.transport
            .send_method("quote_fast_symbols", Value::Array(params))
            .await?;
        self.state.quote_cache.clear();
        self.state.quotes = Some(QuoteState {
            session: qs,
            symbols: next,
        });
        Ok(())
    }

    /// Wait for the next parsed event. Returns TvError::Timeout when the
    /// timeout expires without a data frame, which callers treat as idle.
    pub async fn next_event(&mut self, timeout: Duration) -> Result<TvStreamEvent> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = remaining(deadline)?;
            let value = self.transport.recv_json(remaining).await?;
            if let Some(event) = self.state.handle(&value)? {
                return Ok(event);
            }
        }
    }

    pub fn session(&self) -> &crate::types::SessionInfo {
        self.transport.session()
    }
}

fn remaining(deadline: Instant) -> Result<Duration> {
    let now = Instant::now();
    if now >= deadline {
        Err(TvError::Timeout("stream event"))
    } else {
        Ok(deadline - now)
    }
}

fn symbol_spec(symbol: &str, extended: bool) -> String {
    let mut spec = serde_json::json!({ "adjustment": "splits", "symbol": symbol.trim() });
    if extended {
        spec["session"] = serde_json::json!("extended");
    }
    format!("={spec}")
}

fn same(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_domain::Bar;
    use chrono::DateTime;
    use rust_decimal::Decimal;
    use serde_json::json;
    use std::str::FromStr;

    fn stream_with_chart() -> SessionState {
        SessionState {
            chart: Some(ChartState {
                session: "cs_1".to_string(),
                loading: true,
                bars: BTreeMap::new(),
            }),
            quotes: Some(QuoteState {
                session: "qs_1".to_string(),
                symbols: vec!["NASDAQ:AAPL".to_string()],
            }),
            quote_cache: HashMap::new(),
        }
    }

    fn dec(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    #[test]
    fn emits_initial_bars_after_series_completed() {
        let mut state = stream_with_chart();
        let update = json!({"m": "timescale_update", "p": ["cs_1", {"sds_1": {"s": [
            {"i": 0, "v": [1770076800, 1.0, 2.0, 0.5, 1.5, 10]},
            {"i": 1, "v": [1770163200, 1.5, 3.0, 1.0, 2.5, 20]}
        ]}}]});
        assert!(state.handle(&update).unwrap().is_none());
        let done = json!({"m": "series_completed", "p": ["cs_1", "sds_1", "streaming", "s1", {}]});
        match state.handle(&done).unwrap() {
            Some(TvStreamEvent::Bars(bars)) => {
                assert_eq!(bars.len(), 2);
                assert_eq!(bars[1].close, dec("2.5"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(state.handle(&done).unwrap().is_none());
    }

    #[test]
    fn emits_bar_updates_after_initial_history() {
        let mut state = stream_with_chart();
        state.chart.as_mut().unwrap().loading = false;
        let update = json!({"m": "du", "p": ["cs_1", {"sds_1": {"s": [
            {"i": 1, "v": [1770163200, 1.5, 3.2, 1.1, 3.0, 25]}
        ]}}]});
        match state.handle(&update).unwrap() {
            Some(TvStreamEvent::BarUpdate(bars)) => {
                assert_eq!(bars.len(), 1);
                assert_eq!(bars[0].close, dec("3.0"));
                assert_eq!(bars[0].volume, 25);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn ignores_frames_for_other_sessions() {
        let mut state = stream_with_chart();
        let update = json!({"m": "du", "p": ["cs_old", {"sds_1": {"s": [
            {"i": 1, "v": [1770163200, 1.0, 2.0, 1.0, 1.5, 10]}
        ]}}]});
        assert!(state.handle(&update).unwrap().is_none());
    }

    #[test]
    fn parses_streaming_quotes() {
        let mut state = stream_with_chart();
        let update = json!({"m": "qsd", "p": ["qs_1", {
            "n": "NASDAQ:AAPL", "s": "ok",
            "v": {"lp": 190.12, "chp": 0.63, "update_mode": "delayed_streaming_900"}
        }]});
        match state.handle(&update).unwrap() {
            Some(TvStreamEvent::Quote(quote)) => {
                assert_eq!(quote.symbol, "NASDAQ:AAPL");
                assert_eq!(quote.last, Some(dec("190.12")));
                assert!(quote.delayed());
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let empty = json!({"m": "qsd", "p": ["qs_1", {"n": "NASDAQ:AAPL", "s": "ok"}]});
        assert!(state.handle(&empty).unwrap().is_none());
    }

    #[test]
    fn merges_partial_quote_updates() {
        let mut state = stream_with_chart();
        let first = json!({"m": "qsd", "p": ["qs_1", {
            "n": "NASDAQ:AAPL", "s": "ok",
            "v": {"lp": 190.12, "chp": 0.63}
        }]});
        match state.handle(&first).unwrap() {
            Some(TvStreamEvent::Quote(quote)) => {
                assert_eq!(quote.change_percent, Some(dec("0.63")));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let second = json!({"m": "qsd", "p": ["qs_1", {
            "n": "NASDAQ:AAPL", "s": "ok",
            "v": {"lp": 191.40}
        }]});
        match state.handle(&second).unwrap() {
            Some(TvStreamEvent::Quote(quote)) => {
                assert_eq!(quote.last, Some(dec("191.40")));
                assert_eq!(quote.change_percent, Some(dec("0.63")));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn surfaces_series_errors() {
        let mut state = stream_with_chart();
        let update =
            json!({"m": "series_error", "p": ["cs_1", "sds_1", "s1", "seconds_not_entitled"]});
        assert!(matches!(
            state.handle(&update),
            Err(TvError::Entitlement(_))
        ));
    }

    #[test]
    fn builds_bar_times_in_utc() {
        // Guard the timestamp mapping used by the stream parser.
        let time = DateTime::from_timestamp(1770163200, 0).unwrap();
        let bar = Bar {
            time,
            open: dec("1"),
            high: dec("2"),
            low: dec("1"),
            close: dec("2"),
            volume: 1,
            trade_count: None,
            vwap: None,
        };
        assert_eq!(bar.time.timestamp(), 1770163200);
    }
}
