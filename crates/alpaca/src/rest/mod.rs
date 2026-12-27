//! Typed REST client for the Alpaca trading and market-data APIs.

mod corporate;
mod market_data;
mod news;
mod portfolio;
mod screener;
mod trading;

#[cfg(test)]
mod news_tests;
#[cfg(test)]
mod screener_tests;
#[cfg(test)]
mod tests;

pub use corporate::{ActionKind, CorporateAction, CorporateActionsPage};
pub use market_data::{BarsQuery, QuoteSnapshot};
pub use screener::{MostActive, MostActiveBy, Mover, Movers};

use crate::{
    auth::Auth,
    error::{api_error, Error, Result},
    network::{NetworkSource, NetworkTap},
};
use reqwest::{
    header::{HeaderMap, RETRY_AFTER},
    Client, StatusCode, Url,
};
use serde::de::DeserializeOwned;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TIMEOUT: Duration = Duration::from_secs(30);
/// Attempts per request, including the first. Alpaca rate-limits to roughly
/// 200 requests a minute, and a batched screen can fan out to dozens of
/// paginated requests, so a 429 is retried longer than a pure transient error.
const MAX_ATTEMPTS: u32 = 6;

pub struct AlpacaClient {
    http: Client,
    auth: Auth,
    network: NetworkTap,
}

impl AlpacaClient {
    pub fn new(auth: Auth) -> Result<Self> {
        Self::with_network(auth, NetworkTap::default())
    }

    pub fn with_network(auth: Auth, network: NetworkTap) -> Result<Self> {
        let user_agent = format!("alpa/{}", env!("CARGO_PKG_VERSION"));
        let http = Client::builder()
            .timeout(TIMEOUT)
            .user_agent(user_agent)
            .build()?;
        Ok(Self {
            http,
            auth,
            network,
        })
    }

    pub fn auth(&self) -> &Auth {
        &self.auth
    }

    pub fn network(&self) -> &NetworkTap {
        &self.network
    }

    async fn get<T>(&self, base: &Url, path: &str, query: &[(&str, String)]) -> Result<T>
    where
        T: DeserializeOwned,
    {
        let url = Url::parse(&format!("{}{}", base.as_str().trim_end_matches('/'), path))
            .map_err(|e| Error::Config(format!("invalid request URL: {e}")))?;
        let display_url = display_url(&url, query);
        let network_source = if base.as_str().trim_end_matches('/')
            == self.auth.data_url.as_str().trim_end_matches('/')
        {
            NetworkSource::HttpMarketData
        } else {
            NetworkSource::HttpTrading
        };

        let mut attempt = 0;
        loop {
            self.network
                .http_request(network_source, "GET", &display_url, attempt);
            let started = Instant::now();
            let request = self.auth.apply(self.http.get(url.clone()).query(query));

            match request.send().await {
                Ok(response) => {
                    let status = response.status();
                    let retry_after = retry_after(response.headers());
                    let body = response.bytes().await.map_err(Error::Network)?;
                    self.network.http_response(
                        network_source,
                        "GET",
                        &display_url,
                        status.as_u16(),
                        started.elapsed().as_millis() as u64,
                        &body,
                        attempt,
                    );

                    if status.is_success() {
                        if body.is_empty() {
                            return serde_json::from_str("null").map_err(Error::Decode);
                        }
                        return serde_json::from_slice(&body).map_err(Error::Decode);
                    }

                    let error = api_error(status.as_u16(), &body, retry_after);
                    if is_transient(status) && attempt + 1 < MAX_ATTEMPTS {
                        let delay = backoff(attempt, retry_after);
                        self.network.http_retry(
                            network_source,
                            "GET",
                            &display_url,
                            attempt,
                            &format!("HTTP {}", status.as_u16()),
                        );
                        tracing::warn!(
                            path,
                            status = status.as_u16(),
                            retry_in_ms = delay.as_millis() as u64,
                            "retrying request"
                        );
                        tokio::time::sleep(delay).await;
                        attempt += 1;
                        continue;
                    }
                    return Err(error);
                }
                Err(source)
                    if (source.is_timeout() || source.is_connect())
                        && attempt + 1 < MAX_ATTEMPTS =>
                {
                    let delay = backoff(attempt, None);
                    self.network.http_error(
                        network_source,
                        "GET",
                        &display_url,
                        attempt,
                        started.elapsed().as_millis() as u64,
                        &source.to_string(),
                    );
                    tracing::warn!(
                        path,
                        retry_in_ms = delay.as_millis() as u64,
                        error = %source,
                        "retrying request"
                    );
                    tokio::time::sleep(delay).await;
                    attempt += 1;
                }
                Err(source) => {
                    self.network.http_error(
                        network_source,
                        "GET",
                        &display_url,
                        attempt,
                        started.elapsed().as_millis() as u64,
                        &source.to_string(),
                    );
                    return Err(Error::Network(source));
                }
            }
        }
    }
}

fn display_url(url: &Url, query: &[(&str, String)]) -> String {
    if query.is_empty() {
        return url.to_string();
    }
    let mut shown = url.clone();
    {
        let mut pairs = shown.query_pairs_mut();
        for (key, value) in query {
            pairs.append_pair(key, value);
        }
    }
    shown.to_string()
}

fn is_transient(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?;
    raw.parse::<u64>()
        .ok()
        .map(|secs| Duration::from_secs(secs.min(30)))
}

fn backoff(attempt: u32, retry_after: Option<Duration>) -> Duration {
    if let Some(delay) = retry_after {
        // Honor Retry-After, but never hammer for less than a beat or wait
        // longer than ten seconds per attempt.
        return delay.clamp(Duration::from_millis(500), Duration::from_secs(10));
    }
    let base_ms = 500u64.saturating_mul(1u64 << attempt.min(5));
    let jitter = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::from(d.subsec_nanos()) % 250)
        .unwrap_or(0);
    Duration::from_millis(base_ms + jitter)
}
