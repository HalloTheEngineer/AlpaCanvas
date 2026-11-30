//! Market-data websocket client with auth, resubscribe, and backoff.

use crate::{
    auth::Auth,
    error::{Error, Result},
    network::NetworkTap,
};
use alpa_domain::{Feed, Market};
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const MAX_RECONNECTS: u32 = 8;

#[derive(Debug, Clone, Default)]
pub struct MarketSubscriptions {
    pub trades: Vec<String>,
    pub bars: Vec<String>,
    pub quotes: Vec<String>,
}

impl MarketSubscriptions {
    pub fn is_empty(&self) -> bool {
        self.trades.is_empty() && self.bars.is_empty() && self.quotes.is_empty()
    }

    fn to_json(&self) -> Value {
        let mut body = json!({ "action": "subscribe" });
        if !self.trades.is_empty() {
            body["trades"] = json!(self.trades);
        }
        if !self.bars.is_empty() {
            body["bars"] = json!(self.bars);
        }
        if !self.quotes.is_empty() {
            body["quotes"] = json!(self.quotes);
        }
        body
    }
}

#[derive(Debug, Clone)]
pub struct StreamBar {
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: u64,
    pub time: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Connected,
    Authenticated,
    Subscription {
        trades: Vec<String>,
        quotes: Vec<String>,
        bars: Vec<String>,
    },
    Trade {
        symbol: String,
        price: Decimal,
        size: Decimal,
        time: Option<DateTime<Utc>>,
    },
    Quote {
        symbol: String,
        bid: Decimal,
        ask: Decimal,
        bid_size: u64,
        ask_size: u64,
        time: Option<DateTime<Utc>>,
    },
    Bar {
        symbol: String,
        bar: StreamBar,
    },
    Reconnecting {
        attempt: u32,
        delay_ms: u64,
    },
    Error(String),
    Other(Value),
}

impl StreamEvent {
    pub(crate) fn network_kind(&self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Authenticated => "authenticated",
            Self::Subscription { .. } => "subscription",
            Self::Trade { .. } => "trade",
            Self::Quote { .. } => "quote",
            Self::Bar { .. } => "bar",
            Self::Reconnecting { .. } => "reconnecting",
            Self::Error(_) => "error",
            Self::Other(_) => "other",
        }
    }

    pub(crate) fn network_symbol(&self) -> Option<&str> {
        match self {
            Self::Trade { symbol, .. } | Self::Quote { symbol, .. } | Self::Bar { symbol, .. } => {
                Some(symbol)
            }
            _ => None,
        }
    }

    /// True for frames that carry market data (and therefore count toward
    /// `alpa watch --count`).
    pub fn is_data(&self) -> bool {
        matches!(
            self,
            Self::Trade { .. } | Self::Quote { .. } | Self::Bar { .. }
        )
    }
}

pub struct MarketStream {
    auth: Auth,
    market: Market,
    feed: Feed,
    network: NetworkTap,
}

impl MarketStream {
    pub fn new(auth: Auth) -> Self {
        Self {
            auth,
            market: Market::Equity,
            feed: Feed::Iex,
            network: NetworkTap::default(),
        }
    }

    pub fn with_network(mut self, network: NetworkTap) -> Self {
        self.network = network;
        self
    }

    pub fn with_market(mut self, market: Market) -> Self {
        self.market = market;
        self
    }

    pub fn with_feed(mut self, feed: Feed) -> Self {
        self.feed = feed;
        self
    }

    /// Connect, authenticate, subscribe, and forward events until the receiver
    /// is dropped. Transient failures reconnect with exponential backoff.
    pub async fn run(
        self,
        subscriptions: MarketSubscriptions,
        tx: tokio::sync::mpsc::Sender<StreamEvent>,
    ) -> Result<()> {
        if subscriptions.is_empty() {
            return Err(Error::Config("no symbols subscribed".into()));
        }
        // Fail before opening a socket if the credential cannot stream, but tell
        // the UI why instead of leaving it stuck on "connecting".
        if let Err(error) = self.auth.market_auth_message() {
            self.network
                .ws_error(self.market.as_str(), &error.to_string());
            let _ = tx.send(StreamEvent::Error(error.to_string())).await;
            return Err(error);
        }

        let mut attempt = 0;
        loop {
            if tx.is_closed() {
                return Ok(());
            }
            match self.run_once(&subscriptions, &tx).await {
                Ok(()) => return Ok(()),
                Err(error) => {
                    self.network
                        .ws_error(self.market.as_str(), &error.to_string());
                    // Auth and permission failures are permanent; retrying just
                    // hides the real problem behind minutes of backoff.
                    if matches!(error, Error::OAuthStream)
                        || matches!(&error, Error::Ws(message) if is_fatal(message))
                    {
                        let _ = tx.send(StreamEvent::Error(error.to_string())).await;
                        return Err(error);
                    }
                    attempt += 1;
                    if attempt > MAX_RECONNECTS {
                        let _ = tx.send(StreamEvent::Error(error.to_string())).await;
                        return Err(error);
                    }
                    let delay_ms = 500u64.saturating_mul(1u64 << (attempt - 1).min(4));
                    let _ = tx
                        .send(StreamEvent::Reconnecting { attempt, delay_ms })
                        .await;
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                }
            }
        }
    }

    async fn run_once(
        &self,
        subscriptions: &MarketSubscriptions,
        tx: &tokio::sync::mpsc::Sender<StreamEvent>,
    ) -> Result<()> {
        let url = self.auth.market_data_ws_url_for(self.market, self.feed);
        self.network
            .ws_connect(self.market.as_str(), self.feed.as_api(), &url);
        let (mut socket, _) = match connect_async(&url).await {
            Ok(socket) => socket,
            Err(error) => {
                let message = format!("connecting to {url}: {error}");
                self.network.ws_error(self.market.as_str(), &message);
                return Err(Error::Ws(message));
            }
        };

        let auth_message = self.auth.market_auth_message()?;
        self.network
            .ws_send("auth", None, "{\"action\":\"auth\",\"redacted\":true}");
        send_json(&mut socket, &auth_message).await?;

        let mut subscribed = false;
        loop {
            let Some(frame) = socket.next().await else {
                return Err(Error::Ws("stream closed unexpectedly".into()));
            };
            let frame = frame.map_err(|e| Error::Ws(e.to_string()))?;

            match frame {
                Message::Text(text) => {
                    let parsed = parse_frames(text.as_str());
                    if let Some(first) = parsed.first() {
                        self.network.ws_receive(
                            first.network_kind(),
                            first.network_symbol(),
                            text.as_str(),
                        );
                    }
                    for event in parsed {
                        if matches!(&event, StreamEvent::Authenticated) && !subscribed {
                            let subscribe = subscriptions.to_json();
                            self.network
                                .ws_send("subscribe", None, &subscribe.to_string());
                            send_json(&mut socket, &subscribe).await?;
                            subscribed = true;
                        }
                        if let StreamEvent::Error(message) = &event {
                            if is_fatal(message) {
                                return Err(Error::Ws(message.clone()));
                            }
                        }
                        if tx.send(event).await.is_err() {
                            let _ = socket.close(None).await;
                            return Ok(());
                        }
                    }
                }
                Message::Ping(payload) => {
                    self.network.ws_send("pong", None, "");
                    socket
                        .send(Message::Pong(payload))
                        .await
                        .map_err(|e| Error::Ws(e.to_string()))?;
                }
                Message::Close(frame) => {
                    let message = frame
                        .as_ref()
                        .map(|frame| frame.reason.to_string())
                        .filter(|reason| !reason.is_empty())
                        .unwrap_or_else(|| "server closed the connection".to_string());
                    self.network.ws_error(self.market.as_str(), &message);
                    return Err(Error::Ws(message));
                }
                _ => {}
            }
        }
    }
}

async fn send_json(socket: &mut Ws, value: &Value) -> Result<()> {
    let text = serde_json::to_string(value).map_err(Error::Decode)?;
    socket
        .send(Message::Text(text.into()))
        .await
        .map_err(|e| Error::Ws(e.to_string()))
}

fn is_fatal(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("auth")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
        || lower.contains("not permitted")
}

/// Parse one websocket text frame (which is usually a JSON array).
pub fn parse_frames(text: &str) -> Vec<StreamEvent> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(items)) => items.into_iter().map(parse_one).collect(),
        Ok(other) => vec![parse_one(other)],
        Err(_) => vec![StreamEvent::Other(Value::String(text.to_string()))],
    }
}

fn parse_one(value: Value) -> StreamEvent {
    let kind = value
        .get("T")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    match kind.as_str() {
        "success" => {
            let message = value
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            match message.as_str() {
                "connected" => StreamEvent::Connected,
                "authenticated" => StreamEvent::Authenticated,
                _ => StreamEvent::Other(value),
            }
        }
        "subscription" => StreamEvent::Subscription {
            trades: strings(&value, "trades"),
            quotes: strings(&value, "quotes"),
            bars: strings(&value, "bars"),
        },
        "t" => StreamEvent::Trade {
            symbol: symbol(&value),
            price: decimal(&value, "p"),
            size: decimal(&value, "s"),
            time: timestamp(&value, "t"),
        },
        "q" => StreamEvent::Quote {
            symbol: symbol(&value),
            bid: decimal(&value, "bp"),
            ask: decimal(&value, "ap"),
            bid_size: unsigned(&value, "bs"),
            ask_size: unsigned(&value, "as"),
            time: timestamp(&value, "t"),
        },
        "b" => StreamEvent::Bar {
            symbol: symbol(&value),
            bar: StreamBar {
                open: decimal(&value, "o"),
                high: decimal(&value, "h"),
                low: decimal(&value, "l"),
                close: decimal(&value, "c"),
                volume: unsigned(&value, "v"),
                time: timestamp(&value, "t"),
            },
        },
        "error" => StreamEvent::Error(
            value
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or("stream error")
                .to_string(),
        ),
        _ => StreamEvent::Other(value),
    }
}

fn symbol(value: &Value) -> String {
    value
        .get("S")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_uppercase()
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn decimal(value: &Value, key: &str) -> Decimal {
    match value.get(key) {
        Some(Value::Number(n)) => n.to_string().parse().unwrap_or(Decimal::ZERO),
        Some(Value::String(s)) => s.parse().unwrap_or(Decimal::ZERO),
        _ => Decimal::ZERO,
    }
}

fn unsigned(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_f64().map(|value| value.max(0.0).trunc() as u64))
            .unwrap_or(0),
        Some(Value::String(raw)) => raw
            .trim()
            .parse::<u64>()
            .ok()
            .or_else(|| {
                raw.trim()
                    .parse::<f64>()
                    .ok()
                    .map(|value| value.max(0.0).trunc() as u64)
            })
            .unwrap_or(0),
        _ => 0,
    }
}

fn timestamp(value: &Value, key: &str) -> Option<DateTime<Utc>> {
    value
        .get(key)
        .and_then(Value::as_str)
        .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_handshake_frames() {
        let events = parse_frames(
            r#"[{"T":"success","msg":"connected"},{"T":"success","msg":"authenticated"}]"#,
        );
        assert!(matches!(events[0], StreamEvent::Connected));
        assert!(matches!(events[1], StreamEvent::Authenticated));
    }

    #[test]
    fn parses_trade_and_bar_frames() {
        let events = parse_frames(
            r#"[{"T":"t","S":"AAPL","p":191.25,"s":10,"t":"2025-05-01T13:31:02.123456Z"},
                {"T":"b","S":"MSFT","o":410.1,"h":411.0,"l":409.5,"c":410.8,"v":1200,"t":"2025-05-01T13:31:00Z"}]"#,
        );
        match &events[0] {
            StreamEvent::Trade { symbol, price, .. } => {
                assert_eq!(symbol, "AAPL");
                assert_eq!(price.to_string(), "191.25");
            }
            other => panic!("unexpected {other:?}"),
        }
        match &events[1] {
            StreamEvent::Bar { symbol, bar } => {
                assert_eq!(symbol, "MSFT");
                assert_eq!(bar.volume, 1200);
                assert!(bar.time.is_some());
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_fractional_crypto_bar_volume() {
        let events = parse_frames(
            r#"[{"T":"b","S":"BTC/USD","o":64000.1,"h":64100.2,"l":63900.3,"c":64050.4,"v":6.891,"t":"2026-11-29T12:00:00Z"}]"#,
        );
        match &events[0] {
            StreamEvent::Bar { symbol, bar } => {
                assert_eq!(symbol, "BTC/USD");
                assert_eq!(bar.volume, 6);
                assert_eq!(bar.close.to_string(), "64050.4");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn subscription_json_skips_empty_channels() {
        let subs = MarketSubscriptions {
            trades: vec!["AAPL".into()],
            bars: vec![],
            quotes: vec!["MSFT".into()],
        };
        let value = subs.to_json();
        assert_eq!(value["action"], "subscribe");
        assert!(value.get("bars").is_none());
        assert_eq!(value["trades"][0], "AAPL");
    }
}
