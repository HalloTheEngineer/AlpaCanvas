//! Guest websocket transport for the TradingView chart data socket.

use crate::error::{Result, TvError};
use crate::frame;
use crate::types::SessionInfo;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{
        client::IntoClientRequest,
        http::{
            header::{ACCEPT_LANGUAGE, ORIGIN, USER_AGENT},
            HeaderValue,
        },
        Message,
    },
    MaybeTlsStream, WebSocketStream,
};

const URL: &str =
    "wss://data.tradingview.com/socket.io/websocket?from=chart%2F&date=&type=chart&auth=sessionid";
const USER_AGENT_VALUE: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36";
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(crate) struct Transport {
    socket: Ws,
    session: SessionInfo,
    pending: VecDeque<Value>,
    sequence: u64,
}

impl Transport {
    pub(crate) async fn connect_with(token: &str) -> Result<Self> {
        let mut request = URL
            .into_client_request()
            .map_err(|error| TvError::WebSocket(error.to_string()))?;
        let headers = request.headers_mut();
        headers.insert(
            ORIGIN,
            HeaderValue::from_static("https://www.tradingview.com"),
        );
        headers.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_VALUE));
        headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9"));

        let (socket, _) = tokio::time::timeout(CONNECT_TIMEOUT, connect_async(request))
            .await
            .map_err(|_| TvError::Timeout("TradingView websocket"))?
            .map_err(|error| TvError::WebSocket(error.to_string()))?;

        let mut transport = Self {
            socket,
            session: SessionInfo {
                session_id: String::new(),
                release: None,
                timestamp: None,
            },
            pending: VecDeque::new(),
            sequence: 0,
        };
        let info = transport.recv_json(CONNECT_TIMEOUT).await?;
        transport.session = SessionInfo::from_value(&info)?;
        transport
            .send_method("set_auth_token", json!([token]))
            .await?;
        transport
            .send_method("set_locale", json!(["en", "US"]))
            .await?;
        tracing::debug!(
            session = %transport.session.session_id,
            release = ?transport.session.release,
            "TradingView guest session connected"
        );
        Ok(transport)
    }

    pub(crate) fn session(&self) -> &SessionInfo {
        &self.session
    }

    pub(crate) fn next_id(&mut self, prefix: &str) -> String {
        self.sequence += 1;
        let millis = chrono::Utc::now().timestamp_millis().unsigned_abs() % 100_000;
        format!("{prefix}{}_{millis}", self.sequence)
    }

    pub(crate) async fn send_method(&mut self, method: &str, params: Value) -> Result<()> {
        let payload = json!({ "m": method, "p": params }).to_string();
        if method == "set_auth_token" {
            tracing::trace!(method, "TradingView send (auth redacted)");
        } else {
            tracing::trace!(%payload, "TradingView send");
        }
        self.socket
            .send(Message::Text(frame::encode(&payload).into()))
            .await
            .map_err(|error| TvError::WebSocket(error.to_string()))
    }

    pub(crate) async fn recv_json(&mut self, timeout: Duration) -> Result<Value> {
        if let Some(value) = self.pending.pop_front() {
            return Ok(value);
        }
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let message = tokio::time::timeout_at(deadline, self.socket.next())
                .await
                .map_err(|_| TvError::Timeout("websocket message"))?
                .ok_or_else(|| TvError::WebSocket("connection closed".to_string()))?
                .map_err(|error| TvError::WebSocket(error.to_string()))?;
            match message {
                Message::Text(text) => {
                    if let Some(value) = self.handle_text(text.as_str()).await? {
                        return Ok(value);
                    }
                }
                Message::Binary(bytes) => {
                    if let Ok(text) = std::str::from_utf8(&bytes) {
                        if let Some(value) = self.handle_text(text).await? {
                            return Ok(value);
                        }
                    }
                }
                Message::Ping(payload) => {
                    let _ = self.socket.send(Message::Pong(payload)).await;
                }
                Message::Pong(_) | Message::Frame(_) => {}
                Message::Close(frame) => {
                    return Err(TvError::WebSocket(format!(
                        "server closed the connection: {frame:?}"
                    )));
                }
            }
        }
    }

    async fn handle_text(&mut self, text: &str) -> Result<Option<Value>> {
        let frames = frame::decode(text)?;
        let mut first = None;
        for payload in frames {
            if payload.starts_with(frame::HEARTBEAT_PREFIX) {
                self.socket
                    .send(Message::Text(frame::encode(&payload).into()))
                    .await
                    .map_err(|error| TvError::WebSocket(error.to_string()))?;
                continue;
            }
            let payload = payload.strip_prefix(frame::JSON_PREFIX).unwrap_or(&payload);
            tracing::trace!(%payload, "TradingView receive");
            let value: Value = serde_json::from_str(payload)?;
            if first.is_none() {
                first = Some(value);
            } else {
                self.pending.push_back(value);
            }
        }
        Ok(first)
    }
}
