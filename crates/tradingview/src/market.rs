//! Guest market-data flows: symbol resolution, history, quotes, and search.

use crate::error::{Result, TvError};
use crate::transport::Transport;
use crate::types::{
    decimal_value, extended_quote_spec, normalize_resolution, Quote, SearchHit, SessionInfo,
    SymbolInfo,
};
use alpa_domain::Bar;
use chrono::DateTime;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;
use tokio::time::Instant;

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(15);
const HISTORY_TIMEOUT: Duration = Duration::from_secs(30);
const QUOTE_TIMEOUT: Duration = Duration::from_secs(10);
/// Public symbol-search endpoint used by the GUI and CLI.
pub const SEARCH_URL: &str = "https://symbol-search.tradingview.com/symbol_search/v3/";
const SEARCH_TIMEOUT: Duration = Duration::from_secs(12);
const PAGE_TIMEOUT: Duration = Duration::from_millis(2_500);

pub(crate) const QUOTE_FIELDS: &[&str] = &[
    "lp",
    "lp_time",
    "ch",
    "chp",
    "volume",
    "update_mode",
    "current_session",
    "rtc",
    "rtc_time",
    "regular_close",
    "regular_close_time",
    "prev_close_price",
    "extended_hours_loaded",
    "pro_name",
    "short_name",
    "description",
    "exchange",
    "currency_code",
];

pub struct TvClient {
    transport: Transport,
}

impl TvClient {
    pub async fn connect() -> Result<Self> {
        Self::connect_with(crate::auth::GUEST_TOKEN).await
    }

    /// Connect with an account quote token, or the guest token.
    pub async fn connect_with(token: &str) -> Result<Self> {
        Ok(Self {
            transport: Transport::connect_with(token).await?,
        })
    }

    pub fn session(&self) -> &SessionInfo {
        self.transport.session()
    }

    pub async fn resolve(&mut self, symbol: &str) -> Result<SymbolInfo> {
        let cs = self.transport.next_id("cs_");
        self.transport
            .send_method("chart_create_session", json!([cs, ""]))
            .await?;
        self.transport
            .send_method(
                "resolve_symbol",
                json!([cs, "sds_sym_1", symbol_spec(symbol, false)]),
            )
            .await?;
        let deadline = Instant::now() + RESOLVE_TIMEOUT;
        let result = loop {
            let value = self
                .transport
                .recv_json(remaining(deadline, "symbol resolve")?)
                .await?;
            match method(&value) {
                "symbol_resolved" => {
                    if !session_matches(&value, &cs) {
                        continue;
                    }
                    let metadata =
                        value
                            .get("p")
                            .and_then(|params| params.get(2))
                            .ok_or_else(|| {
                                TvError::Protocol("symbol_resolved has no metadata".to_string())
                            })?;
                    break Ok(SymbolInfo::from_value(symbol, metadata));
                }
                "symbol_error" if session_matches(&value, &cs) => {
                    break Err(TvError::Symbol(symbol.to_string()));
                }
                "critical_error" | "protocol_error" => {
                    break Err(protocol_error(&value));
                }
                _ => {}
            }
        };
        let _ = self
            .transport
            .send_method("chart_delete_session", json!([cs]))
            .await;
        result
    }

    /// Fetch history, optionally paging backwards until `total` bars exist.
    pub async fn history(
        &mut self,
        symbol: &str,
        resolution: &str,
        count: usize,
        total: Option<usize>,
        extended: bool,
    ) -> Result<Vec<Bar>> {
        let resolution = normalize_resolution(resolution)?;
        let count = count.clamp(1, 5_000);
        let cs = self.transport.next_id("cs_");
        self.transport
            .send_method("chart_create_session", json!([cs, ""]))
            .await?;
        self.transport
            .send_method(
                "resolve_symbol",
                json!([cs, "sds_sym_1", symbol_spec(symbol, extended)]),
            )
            .await?;
        self.transport
            .send_method(
                "create_series",
                json!([cs, "sds_1", "s1", "sds_sym_1", resolution, count, ""]),
            )
            .await?;

        let deadline = Instant::now() + HISTORY_TIMEOUT;
        let mut frames = HistoryFrames::new(&cs);
        while !frames.completed {
            let value = self
                .transport
                .recv_json(remaining(deadline, "series history")?)
                .await?;
            frames.push(&value, symbol);
        }

        if frames.error.is_none() {
            if let Some(total) = total.filter(|total| *total > frames.bars.len()) {
                self.page_history(cs.clone(), &mut frames.bars, total).await;
            }
        }
        let _ = self
            .transport
            .send_method("chart_delete_session", json!([cs]))
            .await;
        if let Some(error) = frames.error {
            return Err(error);
        }
        let mut bars = frames.bars.into_values().collect::<Vec<_>>();
        bars.sort_by_key(|bar| bar.time);
        Ok(bars)
    }

    async fn page_history(&mut self, cs: String, bars: &mut BTreeMap<i64, Bar>, total: usize) {
        let mut idle = 0;
        let mut pages = 0;
        while bars.len() < total && idle < 3 && pages < 20 {
            let before = bars.len();
            let chunk = (total - bars.len()).clamp(1, 500);
            if self
                .transport
                .send_method("request_more_data", json!([cs, "sds_1", chunk]))
                .await
                .is_err()
            {
                return;
            }
            let deadline = Instant::now() + PAGE_TIMEOUT;
            while Instant::now() < deadline {
                let Ok(remaining) = remaining(deadline, "history page") else {
                    break;
                };
                let Ok(value) = self.transport.recv_json(remaining).await else {
                    break;
                };
                match method(&value) {
                    "timescale_update" | "du" | "data_update" | "tickmark_update"
                        if session_matches(&value, &cs) =>
                    {
                        collect_bars(&value, bars);
                    }
                    "series_error" if session_matches(&value, &cs) => return,
                    "critical_error" | "protocol_error" => return,
                    _ => {}
                }
            }
            idle = if bars.len() > before { 0 } else { idle + 1 };
            pages += 1;
        }
    }

    pub async fn quotes(&mut self, symbols: &[String]) -> Result<Vec<Quote>> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        let qs = self.transport.next_id("qs_");
        self.transport
            .send_method("quote_create_session", json!([qs]))
            .await?;
        let mut fields = vec![json!(qs)];
        fields.extend(QUOTE_FIELDS.iter().map(|field| json!(field)));
        self.transport
            .send_method("quote_set_fields", json!(fields))
            .await?;
        let subscriptions = symbols
            .iter()
            .map(|symbol| extended_quote_spec(symbol))
            .collect::<Vec<_>>();
        let mut add = vec![json!(qs)];
        add.extend(subscriptions.iter().map(|spec| json!(spec)));
        self.transport
            .send_method("quote_add_symbols", json!(add.clone()))
            .await?;
        self.transport
            .send_method("quote_fast_symbols", json!(add))
            .await?;

        let deadline = Instant::now() + QUOTE_TIMEOUT;
        let mut quotes: HashMap<String, Quote> = HashMap::new();
        let mut completed: HashSet<String> = HashSet::new();
        while Instant::now() < deadline {
            let Ok(remaining) = remaining(deadline, "quote snapshot") else {
                break;
            };
            let Ok(value) = self.transport.recv_json(remaining).await else {
                break;
            };
            match method(&value) {
                "qsd" => {
                    let Some(payload) = value.get("p").and_then(|params| params.get(1)) else {
                        continue;
                    };
                    if let Some(quote) = Quote::from_qsd(payload) {
                        let matched = symbols
                            .iter()
                            .find(|requested| same_symbol(requested, &quote.symbol))
                            .cloned()
                            .unwrap_or_else(|| quote.symbol.clone());
                        // Quotes arrive in several partial frames; merge them
                        // so the last frame cannot drop the price.
                        quotes
                            .entry(matched)
                            .and_modify(|existing| existing.merge(&quote))
                            .or_insert(quote);
                    }
                }
                "quote_completed" => {
                    if let Some(symbol) = value
                        .get("p")
                        .and_then(|params| params.get(1))
                        .and_then(Value::as_str)
                    {
                        completed.insert(symbol.to_string());
                    }
                    if completed.len() >= subscriptions.len() {
                        break;
                    }
                }
                "critical_error" | "protocol_error" => {
                    let error = protocol_error(&value);
                    let _ = self
                        .transport
                        .send_method("quote_delete_session", json!([qs]))
                        .await;
                    return Err(error);
                }
                _ => {}
            }
        }
        let _ = self
            .transport
            .send_method("quote_delete_session", json!([qs]))
            .await;
        let mut result = Vec::new();
        for requested in symbols {
            if let Some(quote) = quotes
                .iter()
                .find(|(key, quote)| *key == requested || same_symbol(requested, &quote.symbol))
                .map(|(_, quote)| quote.clone())
            {
                result.push(quote);
            }
        }
        Ok(result)
    }
}

pub async fn search(text: &str, limit: usize) -> Result<Vec<SearchHit>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .user_agent(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36              (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36",
        )
        .timeout(SEARCH_TIMEOUT)
        .build()?;
    let response = client
        .get(SEARCH_URL)
        .header(reqwest::header::ORIGIN, "https://www.tradingview.com")
        .header(
            reqwest::header::REFERER,
            "https://www.tradingview.com/chart/",
        )
        .header(reqwest::header::ACCEPT, "application/json")
        .query(&[
            ("text", text),
            ("hl", "1"),
            ("exchange", ""),
            ("lang", "en"),
            ("search_type", "undefined"),
            ("domain", "production"),
            ("enable_grouping", "true"),
            ("sort_by_country", "US"),
            ("promo", "true"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    let mut hits = response
        .get("symbols")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(SearchHit::from_value)
        .take(limit.clamp(1, 50))
        .collect::<Vec<_>>();
    hits.dedup_by(|left, right| left.symbol == right.symbol);
    Ok(hits)
}

/// Frames collected while waiting for one chart session's history.
///
/// The transport is shared by every history request. A session that was just
/// deleted can still have frames in flight, so anything that does not name the
/// session we are waiting for must be ignored. Otherwise the previous symbol's
/// latest bar can be folded into the next symbol's history.
struct HistoryFrames {
    session: String,
    bars: BTreeMap<i64, Bar>,
    completed: bool,
    error: Option<TvError>,
}

impl HistoryFrames {
    fn new(session: &str) -> Self {
        Self {
            session: session.to_string(),
            bars: BTreeMap::new(),
            completed: false,
            error: None,
        }
    }

    fn push(&mut self, value: &Value, symbol: &str) {
        match method(value) {
            "timescale_update" | "du" | "data_update" | "tickmark_update"
                if session_matches(value, &self.session) =>
            {
                collect_bars(value, &mut self.bars);
            }
            "series_completed" if session_matches(value, &self.session) => {
                self.completed = true;
            }
            "series_error" if session_matches(value, &self.session) => {
                self.error = Some(series_error(value));
                self.completed = true;
            }
            "symbol_error" if session_matches(value, &self.session) => {
                self.error = Some(TvError::Symbol(symbol.to_string()));
                self.completed = true;
            }
            "critical_error" | "protocol_error" => {
                self.error = Some(protocol_error(value));
                self.completed = true;
            }
            _ => {}
        }
    }
}

/// Whether a chart frame belongs to the given TradingView chart session.
///
/// Frames that omit the session id are left to the caller. Frames that name a
/// different session are stale and must be ignored.
pub(crate) fn session_matches(value: &Value, session: &str) -> bool {
    value
        .get("p")
        .and_then(|params| params.get(0))
        .and_then(Value::as_str)
        .is_none_or(|value| value == session)
}

pub(crate) fn method(value: &Value) -> &str {
    value.get("m").and_then(Value::as_str).unwrap_or("")
}

fn symbol_spec(symbol: &str, extended: bool) -> String {
    let mut spec = json!({ "adjustment": "splits", "symbol": symbol.trim() });
    if extended {
        spec["session"] = json!("extended");
    }
    format!("={spec}")
}

pub(crate) fn protocol_error(value: &Value) -> TvError {
    let detail = value.get("p").cloned().unwrap_or(Value::Null).to_string();
    if detail.to_ascii_lowercase().contains("bad auth token") {
        TvError::Auth(detail)
    } else {
        TvError::Protocol(format!("{} {detail}", method(value)))
    }
}

pub(crate) fn series_error(value: &Value) -> TvError {
    let detail = value.get("p").cloned().unwrap_or(Value::Null).to_string();
    let lower = detail.to_ascii_lowercase();
    if lower.contains("seconds_not_entitled") {
        TvError::Entitlement("second resolutions are not entitled on this plan".to_string())
    } else if lower.contains("ticks_not_entitled") {
        TvError::Entitlement("tick resolutions are not entitled on this plan".to_string())
    } else if lower.contains("not_entitled") {
        TvError::Entitlement(detail)
    } else {
        TvError::Protocol(format!("series_error {detail}"))
    }
}

pub(crate) fn collect_bars(value: &Value, bars: &mut BTreeMap<i64, Bar>) {
    let Some(payload) = value.get("p").and_then(|params| params.get(1)) else {
        return;
    };
    let Some(object) = payload.as_object() else {
        return;
    };
    for node in object.values() {
        let Some(series) = node.get("s").and_then(Value::as_array) else {
            continue;
        };
        for entry in series {
            if let Some((index, bar)) = parse_bar(entry) {
                bars.insert(index, bar);
            }
        }
    }
}

fn parse_bar(value: &Value) -> Option<(i64, Bar)> {
    let index = integer(value.get("i")?)?;
    let values = value.get("v")?.as_array()?;
    if values.len() < 6 {
        return None;
    }
    let decimal = |value: &Value| decimal_value(value).unwrap_or(Decimal::ZERO);
    let time = integer(&values[0])?;
    Some((
        index,
        Bar {
            time: DateTime::from_timestamp(time, 0)?,
            open: decimal(&values[1]),
            high: decimal(&values[2]),
            low: decimal(&values[3]),
            close: decimal(&values[4]),
            volume: decimal(&values[5]).to_u64().unwrap_or(0),
            trade_count: None,
            vwap: None,
        },
    ))
}

fn integer(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        value
            .as_f64()
            .filter(|value| value.is_finite())
            .map(|value| value as i64)
    })
}

fn same_symbol(left: &str, right: &str) -> bool {
    if left.eq_ignore_ascii_case(right) {
        return true;
    }
    let tail = |value: &str| value.rsplit(':').next().unwrap_or(value).to_string();
    tail(left).eq_ignore_ascii_case(&tail(right))
}

fn remaining(deadline: Instant, what: &'static str) -> Result<Duration> {
    let now = Instant::now();
    if now >= deadline {
        Err(TvError::Timeout(what))
    } else {
        Ok(deadline - now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::str::FromStr;

    #[test]
    fn parses_timescale_bars_and_updates() {
        let mut bars = BTreeMap::new();
        let update = json!({
            "m": "timescale_update",
            "p": ["cs_1", {"sds_1": {"node": "n", "s": [
                {"i": 1, "v": [1770163200, 1.0, 2.0, 0.5, 1.5, 10]},
                {"i": 0, "v": [1770076800, 2.0, 3.0, 1.0, 2.5, 20]}
            ]}}]
        });
        collect_bars(&update, &mut bars);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[&0].close, Decimal::from_str("2.5").unwrap());
        assert_eq!(bars[&1].volume, 10);

        let duplicate = json!({
            "m": "du",
            "p": ["cs_1", {"sds_1": {"s": [{"i": 1, "v": [1770163200, 1.0, 2.0, 0.5, 1.75, 11]}]}}]
        });
        collect_bars(&duplicate, &mut bars);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[&1].close, Decimal::from_str("1.75").unwrap());
    }

    #[test]
    fn symbol_matching_tolerates_canonical_exchange_names() {
        assert!(same_symbol("NASDAQ:AAPL", "BATS:AAPL"));
        assert!(same_symbol("AAPL", "NASDAQ:AAPL"));
        assert!(!same_symbol("AAPL", "MSFT"));
    }

    #[test]
    fn entitlement_errors_are_distinct() {
        let value = json!({"m": "series_error", "p": ["cs", "sds", "s1", "seconds_not_entitled"]});
        assert!(matches!(series_error(&value), TvError::Entitlement(_)));
        let value = json!({"m": "series_error", "p": ["cs", "bad"]});
        assert!(matches!(series_error(&value), TvError::Protocol(_)));
    }

    #[test]
    fn session_matching_rejects_only_other_sessions() {
        assert!(session_matches(&json!({"p": ["cs_1", {}]}), "cs_1"));
        assert!(!session_matches(&json!({"p": ["cs_2", {}]}), "cs_1"));
        // Frames without a session id keep their previous behaviour.
        assert!(session_matches(&json!({"p": [{}]}), "cs_1"));
        assert!(session_matches(&json!({}), "cs_1"));
    }

    #[test]
    fn history_ignores_frames_from_a_previous_session() {
        let mut frames = HistoryFrames::new("cs_new");
        // The previous symbol's forming bar is still in flight when the next
        // history request starts. Its high index would otherwise become the
        // new symbol's latest candle.
        frames.push(
            &json!({"m": "du", "p": ["cs_old", {"sds_1": {"s": [
                {"i": 299, "v": [1770163200, 500.0, 501.0, 499.0, 500.5, 10]}
            ]}}]}),
            "AAPL",
        );
        assert!(!frames.completed);
        assert!(frames.bars.is_empty());

        // An old session finishing must not complete the new request.
        frames.push(
            &json!({"m": "series_completed", "p": ["cs_old", "sds_1", "streaming", "s1", {}]}),
            "AAPL",
        );
        assert!(!frames.completed);

        frames.push(
            &json!({"m": "timescale_update", "p": ["cs_new", {"sds_1": {"s": [
                {"i": 0, "v": [1770163200, 100.0, 101.0, 99.0, 100.5, 20]},
                {"i": 1, "v": [1770163500, 100.5, 102.0, 100.0, 101.5, 30]}
            ]}}]}),
            "MSFT",
        );
        frames.push(
            &json!({"m": "series_completed", "p": ["cs_new", "sds_1", "streaming", "s1", {}]}),
            "MSFT",
        );
        assert!(frames.completed);
        assert!(frames.error.is_none());
        assert_eq!(frames.bars.len(), 2);
        assert_eq!(frames.bars[&1].close, Decimal::from_str("101.5").unwrap());
    }

    #[test]
    fn history_ignores_errors_from_a_previous_session() {
        let mut frames = HistoryFrames::new("cs_new");
        frames.push(
            &json!({"m": "symbol_error", "p": ["cs_old", "AAPL"]}),
            "MSFT",
        );
        assert!(!frames.completed);
        assert!(frames.error.is_none());

        frames.push(
            &json!({"m": "series_error", "p": ["cs_old", "sds_1", "s1", "unknown"]}),
            "MSFT",
        );
        assert!(!frames.completed);
        assert!(frames.error.is_none());

        frames.push(
            &json!({"m": "series_completed", "p": ["cs_new", "sds_1", "streaming", "s1", {}]}),
            "MSFT",
        );
        assert!(frames.completed);
        assert!(frames.error.is_none());
    }
}
