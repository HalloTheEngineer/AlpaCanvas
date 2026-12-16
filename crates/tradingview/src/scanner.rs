//! Shared JSON POST transport for TradingView's public scanner.
//!
//! The scanner is unofficial. This module keeps the headers, timeout, size
//! guard, and error text consistent between the screener and the heatmap.

use crate::error::{Result, TvError};
use serde_json::Value;
use std::time::{Duration, Instant};

pub(crate) const SCAN_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) struct ScanPost {
    pub value: Value,
    pub status: u16,
    pub bytes: usize,
    pub elapsed_ms: u64,
}

pub(crate) fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(crate::auth::USER_AGENT)
        .timeout(SCAN_TIMEOUT)
        .build()?)
}

pub(crate) async fn post(url: &str, body: &Value, max_bytes: usize) -> Result<ScanPost> {
    let client = client()?;
    post_with(&client, url, body, max_bytes).await
}

pub(crate) async fn post_with(
    client: &reqwest::Client,
    url: &str,
    body: &Value,
    max_bytes: usize,
) -> Result<ScanPost> {
    let started = Instant::now();
    let request = client
        .post(url)
        .header(reqwest::header::ORIGIN, "https://www.tradingview.com")
        .header(
            reqwest::header::REFERER,
            "https://www.tradingview.com/screener/",
        )
        .header(reqwest::header::ACCEPT, "application/json")
        .json(body)
        .build()?;
    let response = client.execute(request).await?;
    let status = response.status();
    let declared = response.content_length().unwrap_or(0) as usize;
    if declared > max_bytes {
        return Err(TvError::Protocol(
            "scanner response is too large".to_string(),
        ));
    }
    let bytes = response.bytes().await?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if bytes.len() > max_bytes {
        return Err(TvError::Protocol(
            "scanner response is too large".to_string(),
        ));
    }
    if !status.is_success() {
        return Err(TvError::Protocol(format!(
            "scanner HTTP {}: {}",
            status.as_u16(),
            String::from_utf8_lossy(&bytes)
                .chars()
                .take(160)
                .collect::<String>()
        )));
    }
    let value: Value = serde_json::from_slice(&bytes)?;
    Ok(ScanPost {
        value,
        status: status.as_u16(),
        bytes: bytes.len(),
        elapsed_ms,
    })
}
