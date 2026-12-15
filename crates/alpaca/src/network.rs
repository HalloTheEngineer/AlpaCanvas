//! Bounded, redacted capture of HTTP and WebSocket traffic for the developer panel.

use chrono::{DateTime, Utc};
use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

pub const MAX_EVENTS: usize = 2_000;
pub const MAX_PREVIEW_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkSource {
    HttpTrading,
    HttpMarketData,
    TradingViewHttp,
    FinnhubHttp,
    FeedHttp,
    WebSocket,
    TradingViewSocket,
}

impl NetworkSource {
    pub const fn label(self) -> &'static str {
        match self {
            Self::HttpTrading => "HTTP trading",
            Self::HttpMarketData => "HTTP data",
            Self::TradingViewHttp => "TradingView HTTP",
            Self::FinnhubHttp => "Finnhub HTTP",
            Self::FeedHttp => "Feed HTTP",
            Self::WebSocket => "WebSocket",
            Self::TradingViewSocket => "TradingView WebSocket",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkDirection {
    Outgoing,
    Incoming,
    Internal,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkEvent {
    pub seq: u64,
    pub at: DateTime<Utc>,
    pub source: NetworkSource,
    pub direction: NetworkDirection,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub truncated: bool,
}

impl NetworkEvent {
    pub fn summary(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        let mut parts = Vec::new();
        if let Some(method) = &self.method {
            parts.push(method.clone());
        }
        if let Some(url) = &self.url {
            parts.push(compact_url(url));
        }
        if let Some(status) = self.status {
            parts.push(format!("{status}"));
        }
        if let Some(duration) = self.duration_ms {
            parts.push(format!("{duration} ms"));
        }
        if let Some(bytes) = self.bytes {
            parts.push(format!("{bytes} B"));
        }
        if parts.is_empty() {
            self.kind.clone()
        } else {
            parts.join(" · ")
        }
    }

    pub fn detail(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{}  {}\n",
            self.at.format("%H:%M:%S%.3f"),
            self.source.label()
        ));
        out.push_str(&format!(
            "kind: {} / {}",
            self.kind,
            direction_label(self.direction)
        ));
        if let Some(method) = &self.method {
            out.push_str(&format!("\nmethod: {method}"));
        }
        if let Some(url) = &self.url {
            out.push_str(&format!("\nurl: {url}"));
        }
        if let Some(status) = self.status {
            out.push_str(&format!("\nstatus: {status}"));
        }
        if let Some(duration) = self.duration_ms {
            out.push_str(&format!("\nduration: {duration} ms"));
        }
        if let Some(bytes) = self.bytes {
            out.push_str(&format!("\nbytes: {bytes}"));
        }
        if let Some(attempt) = self.attempt {
            out.push_str(&format!("\nattempt: {attempt}"));
        }
        if let Some(symbol) = &self.symbol {
            out.push_str(&format!("\nsymbol: {symbol}"));
        }
        if let Some(channel) = &self.channel {
            out.push_str(&format!("\nchannel: {channel}"));
        }
        if let Some(error) = &self.error {
            out.push_str(&format!("\nerror: {error}"));
        }
        if let Some(preview) = &self.preview {
            out.push_str("\n\n");
            out.push_str(&pretty_preview(preview));
            if self.truncated {
                out.push_str("\n\n[truncated]");
            }
        }
        out
    }
}

fn direction_label(direction: NetworkDirection) -> &'static str {
    match direction {
        NetworkDirection::Outgoing => "outgoing",
        NetworkDirection::Incoming => "incoming",
        NetworkDirection::Internal => "internal",
    }
}

fn compact_url(url: &str) -> String {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    if without_scheme.len() <= 72 {
        without_scheme.to_string()
    } else {
        let mut end = 71;
        while !without_scheme.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &without_scheme[..end])
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn pretty_preview(preview: &str) -> String {
    serde_json::from_str::<serde_json::Value>(preview)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
        .unwrap_or_else(|| preview.to_string())
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct NetworkStats {
    pub http_requests: u64,
    pub http_errors: u64,
    pub http_retries: u64,
    pub ws_messages_in: u64,
    pub ws_messages_out: u64,
    pub ws_errors: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub dropped: u64,
    pub avg_latency_ms: f64,
    pub p95_latency_ms: f64,
}

#[derive(Debug, Clone)]
pub struct NetworkSnapshot {
    pub events: Vec<NetworkEvent>,
    pub stats: NetworkStats,
    pub recording: bool,
    pub max_events: usize,
}

#[derive(Default)]
struct Inner {
    next_seq: u64,
    events: VecDeque<NetworkEvent>,
    stats: NetworkStats,
    recording: bool,
}

pub struct NetworkMonitor {
    inner: Mutex<Inner>,
}

impl Default for NetworkMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkMonitor {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                next_seq: 1,
                events: VecDeque::with_capacity(MAX_EVENTS),
                stats: NetworkStats::default(),
                recording: true,
            }),
        }
    }

    pub fn tap(self: &Arc<Self>) -> NetworkTap {
        NetworkTap {
            monitor: Some(self.clone()),
        }
    }

    pub fn set_recording(&self, recording: bool) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.recording = recording;
        }
    }

    pub fn recording(&self) -> bool {
        self.inner
            .lock()
            .map(|inner| inner.recording)
            .unwrap_or(false)
    }

    pub fn clear(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.events.clear();
            inner.stats = NetworkStats::default();
        }
    }

    pub fn snapshot(&self) -> NetworkSnapshot {
        let Ok(inner) = self.inner.lock() else {
            return NetworkSnapshot {
                events: Vec::new(),
                stats: NetworkStats::default(),
                recording: false,
                max_events: MAX_EVENTS,
            };
        };
        let events = inner.events.iter().cloned().collect::<Vec<_>>();
        let mut stats = inner.stats.clone();
        let mut latencies = events
            .iter()
            .filter_map(|event| event.duration_ms)
            .collect::<Vec<_>>();
        if !latencies.is_empty() {
            latencies.sort_unstable();
            stats.avg_latency_ms = latencies.iter().sum::<u64>() as f64 / latencies.len() as f64;
            let index = ((latencies.len() as f64 * 0.95).ceil() as usize)
                .saturating_sub(1)
                .min(latencies.len() - 1);
            stats.p95_latency_ms = latencies[index] as f64;
        }
        NetworkSnapshot {
            events,
            stats,
            recording: inner.recording,
            max_events: MAX_EVENTS,
        }
    }

    pub fn export_jsonl(&self, path: &std::path::Path) -> std::io::Result<usize> {
        let snapshot = self.snapshot();
        let mut body = String::new();
        for event in &snapshot.events {
            if let Ok(line) = serde_json::to_string(event) {
                body.push_str(&line);
                body.push('\n');
            }
        }
        std::fs::write(path, body)?;
        Ok(snapshot.events.len())
    }

    fn record(&self, mut event: NetworkEvent) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        if !inner.recording {
            return;
        }
        event.seq = inner.next_seq;
        inner.next_seq = inner.next_seq.saturating_add(1);
        if inner.events.len() == MAX_EVENTS {
            inner.events.pop_front();
            inner.stats.dropped = inner.stats.dropped.saturating_add(1);
        }
        match (event.source, event.direction, event.kind.as_str()) {
            (
                NetworkSource::HttpTrading
                | NetworkSource::HttpMarketData
                | NetworkSource::TradingViewHttp
                | NetworkSource::FinnhubHttp
                | NetworkSource::FeedHttp,
                _,
                "request",
            ) => {
                inner.stats.http_requests = inner.stats.http_requests.saturating_add(1);
            }
            (
                NetworkSource::HttpTrading
                | NetworkSource::HttpMarketData
                | NetworkSource::TradingViewHttp
                | NetworkSource::FinnhubHttp
                | NetworkSource::FeedHttp,
                _,
                "retry",
            ) => {
                inner.stats.http_retries = inner.stats.http_retries.saturating_add(1);
            }
            (
                NetworkSource::HttpTrading
                | NetworkSource::HttpMarketData
                | NetworkSource::TradingViewHttp
                | NetworkSource::FinnhubHttp
                | NetworkSource::FeedHttp,
                _,
                "response",
            ) => {
                inner.stats.http_errors = inner
                    .stats
                    .http_errors
                    .saturating_add(u64::from(event.status.unwrap_or(0) >= 400));
            }
            (
                NetworkSource::WebSocket | NetworkSource::TradingViewSocket,
                NetworkDirection::Incoming,
                "frame",
            ) => {
                inner.stats.ws_messages_in = inner.stats.ws_messages_in.saturating_add(1);
            }
            (
                NetworkSource::WebSocket | NetworkSource::TradingViewSocket,
                NetworkDirection::Outgoing,
                "frame",
            ) => {
                inner.stats.ws_messages_out = inner.stats.ws_messages_out.saturating_add(1);
            }
            (NetworkSource::WebSocket | NetworkSource::TradingViewSocket, _, "error") => {
                inner.stats.ws_errors = inner.stats.ws_errors.saturating_add(1);
            }
            _ => {}
        }
        if let Some(bytes) = event.bytes {
            match event.direction {
                NetworkDirection::Incoming => {
                    inner.stats.bytes_in = inner.stats.bytes_in.saturating_add(bytes as u64);
                }
                NetworkDirection::Outgoing => {
                    inner.stats.bytes_out = inner.stats.bytes_out.saturating_add(bytes as u64);
                }
                NetworkDirection::Internal => {}
            }
        }
        inner.events.push_back(event);
    }
}

#[derive(Clone, Default)]
pub struct NetworkTap {
    monitor: Option<Arc<NetworkMonitor>>,
}

impl NetworkTap {
    pub fn new(monitor: &Arc<NetworkMonitor>) -> Self {
        Self {
            monitor: Some(monitor.clone()),
        }
    }

    pub fn http_request(&self, source: NetworkSource, method: &str, url: &str, attempt: u32) {
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Outgoing,
            kind: "request".to_string(),
            method: Some(method.to_string()),
            url: Some(sanitize_url(url)),
            status: None,
            duration_ms: None,
            bytes: None,
            attempt: Some(attempt),
            symbol: None,
            channel: None,
            error: None,
            preview: None,
            truncated: false,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn http_response(
        &self,
        source: NetworkSource,
        method: &str,
        url: &str,
        status: u16,
        duration_ms: u64,
        body: &[u8],
        attempt: u32,
    ) {
        let (preview, truncated) = preview_bytes(body);
        self.http_response_meta(
            source,
            method,
            url,
            status,
            duration_ms,
            body.len(),
            attempt,
            preview,
            truncated,
        );
    }

    /// Record a response when only a summary of the body is available.
    #[allow(clippy::too_many_arguments)]
    pub fn http_response_meta(
        &self,
        source: NetworkSource,
        method: &str,
        url: &str,
        status: u16,
        duration_ms: u64,
        bytes: usize,
        attempt: u32,
        preview: Option<String>,
        truncated: bool,
    ) {
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Incoming,
            kind: "response".to_string(),
            method: Some(method.to_string()),
            url: Some(sanitize_url(url)),
            status: Some(status),
            duration_ms: Some(duration_ms),
            bytes: Some(bytes),
            attempt: Some(attempt),
            symbol: None,
            channel: None,
            error: None,
            preview,
            truncated,
        });
    }

    pub fn http_retry(
        &self,
        source: NetworkSource,
        method: &str,
        url: &str,
        attempt: u32,
        reason: &str,
    ) {
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Internal,
            kind: "retry".to_string(),
            method: Some(method.to_string()),
            url: Some(sanitize_url(url)),
            status: None,
            duration_ms: None,
            bytes: None,
            attempt: Some(attempt),
            symbol: None,
            channel: None,
            error: Some(reason.to_string()),
            preview: None,
            truncated: false,
        });
    }

    pub fn http_error(
        &self,
        source: NetworkSource,
        method: &str,
        url: &str,
        attempt: u32,
        duration_ms: u64,
        error: &str,
    ) {
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Internal,
            kind: "error".to_string(),
            method: Some(method.to_string()),
            url: Some(sanitize_url(url)),
            status: None,
            duration_ms: Some(duration_ms),
            bytes: None,
            attempt: Some(attempt),
            symbol: None,
            channel: None,
            error: Some(error.to_string()),
            preview: None,
            truncated: false,
        });
    }

    pub fn ws_connect(&self, market: &str, feed: &str, url: &str) {
        self.ws_connect_for(NetworkSource::WebSocket, market, feed, url);
    }

    pub fn ws_connect_for(&self, source: NetworkSource, market: &str, feed: &str, url: &str) {
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Internal,
            kind: "connect".to_string(),
            method: None,
            url: Some(url.to_string()),
            status: None,
            duration_ms: None,
            bytes: None,
            attempt: None,
            symbol: None,
            channel: Some(format!("{market}/{feed}")),
            error: None,
            preview: None,
            truncated: false,
        });
    }

    pub fn ws_send(&self, kind: &str, channel: Option<&str>, payload: &str) {
        self.ws_send_for(NetworkSource::WebSocket, kind, channel, payload);
    }

    pub fn ws_send_for(
        &self,
        source: NetworkSource,
        kind: &str,
        channel: Option<&str>,
        payload: &str,
    ) {
        let (preview, truncated) = preview_text(payload);
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Outgoing,
            kind: "frame".to_string(),
            method: None,
            url: None,
            status: None,
            duration_ms: None,
            bytes: Some(payload.len()),
            attempt: None,
            symbol: channel.map(str::to_string),
            channel: Some(kind.to_string()),
            error: None,
            preview,
            truncated,
        });
    }

    pub fn ws_receive(&self, kind: &str, symbol: Option<&str>, payload: &str) {
        self.ws_receive_for(NetworkSource::WebSocket, kind, symbol, payload);
    }

    pub fn ws_receive_for(
        &self,
        source: NetworkSource,
        kind: &str,
        symbol: Option<&str>,
        payload: &str,
    ) {
        let (preview, truncated) = preview_text(payload);
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Incoming,
            kind: "frame".to_string(),
            method: None,
            url: None,
            status: None,
            duration_ms: None,
            bytes: Some(payload.len()),
            attempt: None,
            symbol: symbol.map(str::to_string),
            channel: Some(kind.to_string()),
            error: None,
            preview,
            truncated,
        });
    }

    pub fn ws_error(&self, market: &str, error: &str) {
        self.ws_error_for(NetworkSource::WebSocket, market, error);
    }

    pub fn ws_error_for(&self, source: NetworkSource, market: &str, error: &str) {
        self.record(NetworkEvent {
            seq: 0,
            at: Utc::now(),
            source,
            direction: NetworkDirection::Internal,
            kind: "error".to_string(),
            method: None,
            url: None,
            status: None,
            duration_ms: None,
            bytes: None,
            attempt: None,
            symbol: None,
            channel: Some(market.to_string()),
            error: Some(error.to_string()),
            preview: None,
            truncated: false,
        });
    }

    fn record(&self, event: NetworkEvent) {
        if let Some(monitor) = &self.monitor {
            monitor.record(event);
        }
    }
}

fn sanitize_url(url: &str) -> String {
    let mut sanitized = url.to_string();
    for key in ["secret", "token", "key", "password"] {
        sanitized = redact_query_value(&sanitized, key);
    }
    sanitized
}

fn redact_query_value(url: &str, key: &str) -> String {
    let Some(query_start) = url.find('?') else {
        return url.to_string();
    };
    let (base, query) = url.split_at(query_start + 1);
    let mut pairs = Vec::new();
    for pair in query.split('&') {
        if let Some((name, _)) = pair.split_once('=') {
            if name.eq_ignore_ascii_case(key) {
                pairs.push(format!("{name}=[redacted]"));
                continue;
            }
        }
        pairs.push(pair.to_string());
    }
    format!("{base}{}", pairs.join("&"))
}

pub fn preview_bytes(bytes: &[u8]) -> (Option<String>, bool) {
    if bytes.is_empty() {
        return (None, false);
    }
    let truncated = bytes.len() > MAX_PREVIEW_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_PREVIEW_BYTES)];
    (Some(String::from_utf8_lossy(slice).to_string()), truncated)
}

pub fn preview_text(text: &str) -> (Option<String>, bool) {
    if text.trim().is_empty() {
        return (None, false);
    }
    let redacted = text.contains("\"action\":\"auth\"") || text.contains("\"action\": \"auth\"");
    if redacted {
        return (
            Some("{\"action\":\"auth\",\"redacted\":true}".to_string()),
            false,
        );
    }
    let truncated = text.len() > MAX_PREVIEW_BYTES;
    let mut end = text.len().min(MAX_PREVIEW_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (Some(text[..end].to_string()), truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_are_truncated_and_redacted() {
        let (preview, truncated) = preview_text(&"x".repeat(MAX_PREVIEW_BYTES + 1));
        assert!(truncated);
        assert_eq!(preview.unwrap().len(), MAX_PREVIEW_BYTES);

        let (preview, truncated) = preview_text("{\"action\":\"auth\",\"key\":\"secret\"}");
        assert!(!truncated);
        assert!(preview.unwrap().contains("redacted"));
    }

    #[test]
    fn ring_buffer_is_bounded_and_tracks_stats() {
        let monitor = Arc::new(NetworkMonitor::new());
        let tap = monitor.tap();
        for index in 0..(MAX_EVENTS + 5) {
            tap.http_request(
                NetworkSource::HttpTrading,
                "GET",
                "https://example.test/x",
                index as u32,
            );
        }
        let snapshot = monitor.snapshot();
        assert_eq!(snapshot.events.len(), MAX_EVENTS);
        assert_eq!(snapshot.stats.http_requests, (MAX_EVENTS + 5) as u64);
        assert_eq!(snapshot.stats.dropped, 5);
    }

    #[test]
    fn urls_redact_sensitive_query_values() {
        let url = sanitize_url("https://example.test/x?symbol=AAPL&secret=abc");
        assert!(url.contains("secret=[redacted]"));
        assert!(url.contains("symbol=AAPL"));
    }
}
