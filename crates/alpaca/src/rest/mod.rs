//! Typed REST client for the Alpaca trading and market-data APIs.

mod market_data;
mod portfolio;
mod trading;

#[cfg(test)]
mod tests;

pub use market_data::{BarsQuery, QuoteSnapshot};

use crate::{
    auth::Auth,
    error::{api_error, Error, Result},
};
use reqwest::{
    header::{HeaderMap, RETRY_AFTER},
    Client, StatusCode, Url,
};
use serde::de::DeserializeOwned;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ATTEMPTS: u32 = 3;

pub struct AlpacaClient {
    http: Client,
    auth: Auth,
}

impl AlpacaClient {
    pub fn new(auth: Auth) -> Result<Self> {
        let user_agent = format!("alpa/{}", env!("CARGO_PKG_VERSION"));
        let http = Client::builder()
            .timeout(TIMEOUT)
            .user_agent(user_agent)
            .build()?;
        Ok(Self { http, auth })
    }

    pub fn auth(&self) -> &Auth {
        &self.auth
    }

    async fn get<T>(&self, base: &Url, path: &str, query: &[(&str, String)]) -> Result<T>
    where
        T: DeserializeOwned,
    {
        let url = Url::parse(&format!("{}{}", base.as_str().trim_end_matches('/'), path))
            .map_err(|e| Error::Config(format!("invalid request URL: {e}")))?;

        let mut attempt = 0;
        loop {
            let request = self.auth.apply(self.http.get(url.clone()).query(query));

            match request.send().await {
                Ok(response) => {
                    let status = response.status();
                    let retry_after = retry_after(response.headers());
                    let body = response.bytes().await.map_err(Error::Network)?;

                    if status.is_success() {
                        if body.is_empty() {
                            return serde_json::from_str("null").map_err(Error::Decode);
                        }
                        return serde_json::from_slice(&body).map_err(Error::Decode);
                    }

                    let error = api_error(status.as_u16(), &body, retry_after);
                    if is_transient(status) && attempt + 1 < MAX_ATTEMPTS {
                        let delay = backoff(attempt, retry_after);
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
                    tracing::warn!(
                        path,
                        retry_in_ms = delay.as_millis() as u64,
                        error = %source,
                        "retrying request"
                    );
                    tokio::time::sleep(delay).await;
                    attempt += 1;
                }
                Err(source) => return Err(Error::Network(source)),
            }
        }
    }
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
        return delay;
    }
    let base_ms = 500u64.saturating_mul(1u64 << attempt.min(4));
    let jitter = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::from(d.subsec_nanos()) % 250)
        .unwrap_or(0);
    Duration::from_millis(base_ms + jitter)
}
