//! Minimal Finnhub REST client with header auth and a request limiter.

use crate::{
    error::{Error, Result},
    market::{
        self, EarningsCalendar, EarningsSurprise, InsiderTransaction, NewsItem,
        PriceTargetConsensus, Recommendation, Upgrade,
    },
    snapshot::Profile,
};
use chrono::{TimeZone, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use tokio::{
    sync::Mutex,
    time::{sleep, Instant},
};

pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(1000);
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_BYTES: usize = 2 * 1024 * 1024;
const RETRIES: usize = 1;
const BODY_PREVIEW: usize = 200;

/// Latest quote and the provider timestamp when one is supplied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quote {
    pub price: f64,
    pub at: Option<chrono::DateTime<Utc>>,
}

/// A Finnhub client. The key travels in the `X-Finnhub-Token` header and
/// never appears in a URL, an error, or a log line.
pub struct Client {
    http: reqwest::Client,
    key: String,
    base: String,
    interval: Duration,
    retry_delay: Duration,
    next: Mutex<Instant>,
}

impl Client {
    pub fn new(key: impl Into<String>) -> Result<Self> {
        Self::with_base(key, "https://finnhub.io/api/v1")
    }

    pub fn with_base(key: impl Into<String>, base: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("AlpaCanvas/", env!("CARGO_PKG_VERSION")))
            .timeout(TIMEOUT)
            .build()
            .map_err(|error| Error::Http(error.to_string()))?;
        Ok(Self {
            http,
            key: key.into(),
            base: base.trim_end_matches('/').to_string(),
            interval: DEFAULT_INTERVAL,
            retry_delay: Duration::from_secs(2),
            next: Mutex::new(Instant::now()),
        })
    }

    /// Spacing between requests. Tests set this to zero.
    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// Delay before retrying a 429 or 5xx response.
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    pub async fn profile(&self, symbol: &str) -> Result<Profile> {
        let value = self
            .get_json("stock/profile2", &[("symbol", symbol)])
            .await?;
        Ok(Profile::from_value(&value))
    }

    /// Latest quote. Finnhub returns zero for fields it cannot fill.
    pub async fn quote(&self, symbol: &str) -> Result<Quote> {
        let value = self.get_json("quote", &[("symbol", symbol)]).await?;
        parse_quote(&value, symbol)
    }

    pub async fn metrics(&self, symbol: &str) -> Result<BTreeMap<String, Value>> {
        let value = self
            .get_json("stock/metric", &[("symbol", symbol), ("metric", "all")])
            .await?;
        Ok(value
            .get("metric")
            .and_then(Value::as_object)
            .map(|object| {
                object
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn price_target(&self, symbol: &str) -> Result<PriceTargetConsensus> {
        let value = self
            .get_json("stock/price-target", &[("symbol", symbol)])
            .await?;
        Ok(PriceTargetConsensus::from_value(&value))
    }

    pub async fn recommendation(&self, symbol: &str) -> Result<Vec<Recommendation>> {
        let value = self
            .get_json("stock/recommendation", &[("symbol", symbol)])
            .await?;
        Ok(market::parse_recommendations(&value))
    }

    pub async fn earnings(&self, symbol: &str) -> Result<Vec<EarningsSurprise>> {
        let value = self
            .get_json("stock/earnings", &[("symbol", symbol)])
            .await?;
        Ok(market::parse_earnings(&value))
    }

    pub async fn earnings_calendar(
        &self,
        symbol: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<EarningsCalendar>> {
        let value = self
            .get_json(
                "calendar/earnings",
                &[("symbol", symbol), ("from", from), ("to", to)],
            )
            .await?;
        Ok(market::parse_calendar(&value))
    }

    /// Every symbol's scheduled and reported earnings in a date window.
    ///
    /// The calendar endpoint leaves `symbol` optional; omitting it is what makes
    /// a market-wide window possible.
    pub async fn earnings_calendar_range(
        &self,
        from: &str,
        to: &str,
    ) -> Result<Vec<EarningsCalendar>> {
        let value = self
            .get_json("calendar/earnings", &[("from", from), ("to", to)])
            .await?;
        Ok(market::parse_calendar(&value))
    }

    pub async fn company_news(&self, symbol: &str, from: &str, to: &str) -> Result<Vec<NewsItem>> {
        let value = self
            .get_json(
                "company-news",
                &[("symbol", symbol), ("from", from), ("to", to)],
            )
            .await?;
        Ok(market::parse_news(&value))
    }

    pub async fn insiders(&self, symbol: &str) -> Result<Vec<InsiderTransaction>> {
        let value = self
            .get_json("stock/insider-transactions", &[("symbol", symbol)])
            .await?;
        Ok(market::parse_insiders(&value))
    }

    /// Analyst rating actions. The endpoint is plan-gated on some keys; a
    /// failure is reported so the caller can say the field is unavailable.
    pub async fn upgrades(&self, symbol: &str) -> Result<Vec<Upgrade>> {
        let value = self
            .get_json("stock/upgrade-downgrade", &[("symbol", symbol)])
            .await?;
        Ok(market::parse_upgrades(&value))
    }

    pub async fn peers(&self, symbol: &str) -> Result<Vec<String>> {
        let value = self.get_json("stock/peers", &[("symbol", symbol)]).await?;
        Ok(market::parse_peers(&value))
    }

    async fn get_json(&self, path: &str, params: &[(&str, &str)]) -> Result<Value> {
        let mut url = reqwest::Url::parse(&format!("{}/{}", self.base, path))
            .map_err(|error| Error::Protocol(error.to_string()))?;
        url.query_pairs_mut().extend_pairs(params);

        let mut last_status = 0;
        for attempt in 0..=RETRIES {
            self.wait().await;
            let response = self
                .http
                .get(url.clone())
                .header("X-Finnhub-Token", &self.key)
                .send()
                .await
                .map_err(|error| Error::Http(self.scrub(&error.to_string())))?;
            let status = response.status();
            last_status = status.as_u16();
            if status.is_success() {
                if response.content_length().unwrap_or(0) as usize > MAX_BYTES {
                    return Err(Error::Protocol("response is too large".to_string()));
                }
                let bytes = response
                    .bytes()
                    .await
                    .map_err(|error| Error::Http(self.scrub(&error.to_string())))?;
                if bytes.len() > MAX_BYTES {
                    return Err(Error::Protocol("response is too large".to_string()));
                }
                return serde_json::from_slice(&bytes).map_err(Error::from);
            }

            let body = response.text().await.unwrap_or_default();
            let preview = self.scrub(&truncate(&body));
            if matches!(status.as_u16(), 401 | 403) {
                return Err(Error::Auth);
            }
            if status.as_u16() == 429 {
                if attempt < RETRIES {
                    sleep(self.retry_delay).await;
                    continue;
                }
                return Err(Error::RateLimit);
            }
            if status.is_server_error() && attempt < RETRIES {
                sleep(self.retry_delay).await;
                continue;
            }
            return Err(Error::Http(format!("HTTP {last_status}: {preview}")));
        }
        Err(Error::Http(format!("HTTP {last_status}")))
    }

    async fn wait(&self) {
        if self.interval.is_zero() {
            return;
        }
        let mut next = self.next.lock().await;
        let now = Instant::now();
        if *next > now {
            sleep(*next - now).await;
        }
        *next = Instant::now() + self.interval;
    }

    fn scrub(&self, text: &str) -> String {
        if self.key.is_empty() {
            return text.to_string();
        }
        text.replace(&self.key, "[redacted]")
    }
}

fn truncate(body: &str) -> String {
    body.chars().take(BODY_PREVIEW).collect()
}

fn parse_quote(value: &Value, symbol: &str) -> Result<Quote> {
    let price = value
        .get("c")
        .and_then(Value::as_f64)
        .filter(|price| price.is_finite() && *price > 0.0)
        .ok_or_else(|| Error::Protocol(format!("no current price for {symbol}")))?;
    let at = value
        .get("t")
        .and_then(Value::as_i64)
        .filter(|seconds| *seconds > 0)
        .and_then(|seconds| Utc.timestamp_opt(seconds, 0).single());
    Ok(Quote { price, at })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex as StdMutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn serve(responses: Vec<(u16, &'static str)>) -> (String, Arc<StdMutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        let seen = requests.clone();
        tokio::spawn(async move {
            for (status, body) in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = vec![0u8; 16_384];
                let read = socket.read(&mut buffer).await.unwrap();
                seen.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buffer[..read]).to_string());
                let reason = match status {
                    200 => "OK",
                    401 => "Unauthorized",
                    429 => "Too Many Requests",
                    500 => "Internal Server Error",
                    _ => "Error",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                socket.flush().await.ok();
            }
        });
        (format!("http://{address}/api/v1"), requests)
    }

    fn client(base: &str) -> Client {
        Client::with_base("test-key", base)
            .unwrap()
            .with_interval(Duration::ZERO)
            .with_retry_delay(Duration::ZERO)
    }

    #[tokio::test]
    async fn profile_uses_header_auth_and_parses_millions() {
        let body = r#"{"name":"Apple Inc.","ticker":"AAPL","finnhubIndustry":"Technology","marketCapitalization":4834420.76,"shareOutstanding":14594.18,"floatingShare":14352.36,"exchange":"NASDAQ"}"#;
        let (base, requests) = serve(vec![(200, body)]).await;
        let profile = client(&base).profile("AAPL").await.unwrap();
        assert_eq!(profile.name.as_deref(), Some("Apple Inc."));
        assert_eq!(profile.market_cap, Some(4_834_420.76e6));
        assert_eq!(profile.shares_outstanding, Some(14_594.18e6));
        let request = requests.lock().unwrap()[0].to_ascii_lowercase();
        assert!(
            request.contains("get /api/v1/stock/profile2?symbol=aapl"),
            "{request}"
        );
        assert!(request.contains("x-finnhub-token: test-key"), "{request}");
        assert!(!request.contains("token=test-key"), "{request}");
    }

    #[tokio::test]
    async fn metrics_returns_the_metric_map() {
        let body =
            r#"{"metric":{"peTTM":36.6,"dividendYieldIndicatedAnnual":0.5,"peTTM_null":null}}"#;
        let (base, _) = serve(vec![(200, body)]).await;
        let metrics = client(&base).metrics("AAPL").await.unwrap();
        assert_eq!(metrics.get("peTTM").and_then(Value::as_f64), Some(36.6));
        assert_eq!(metrics.len(), 3);
    }

    #[tokio::test]
    async fn auth_errors_are_typed() {
        let (base, _) = serve(vec![(401, r#"{"error":"invalid token"}"#)]).await;
        let error = client(&base).profile("AAPL").await.unwrap_err();
        assert!(matches!(error, Error::Auth));
    }

    #[tokio::test]
    async fn rate_limits_retry_then_fail() {
        let (base, requests) =
            serve(vec![(429, "slow down"), (200, r#"{"name":"Apple Inc."}"#)]).await;
        let profile = client(&base).profile("AAPL").await.unwrap();
        assert_eq!(profile.name.as_deref(), Some("Apple Inc."));
        assert_eq!(requests.lock().unwrap().len(), 2);

        let (base, requests) = serve(vec![(429, "slow down"), (429, "slow down")]).await;
        let error = client(&base).profile("AAPL").await.unwrap_err();
        assert!(matches!(error, Error::RateLimit));
        assert_eq!(requests.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_market_wide_calendar_omits_the_symbol() {
        let calendar = r#"{"earningsCalendar":[
            {"symbol":"AAPL","date":"2027-01-27","hour":"amc","quarter":1,"year":2027},
            {"symbol":"MSFT","date":"2027-01-28","hour":"bmo","quarter":2,"year":2027}
        ]}"#;
        let (base, requests) = serve(vec![(200, calendar)]).await;
        let rows = client(&base)
            .earnings_calendar_range("2027-01-20", "2027-02-01")
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].hour, "bmo");
        let seen = requests.lock().unwrap();
        let query = seen[0].clone();
        assert!(query.contains("from=2027-01-20"));
        assert!(query.contains("to=2027-02-01"));
        // No symbol means every listing the plan covers.
        assert!(!query.contains("symbol="));
    }

    #[tokio::test]
    async fn overview_endpoints_use_their_paths_and_parse() {
        let recommendation = r#"[{"symbol":"AAPL","period":"2026-12-01","strongBuy":12,"buy":21,"hold":13,"sell":3,"strongSell":2}]"#;
        let peers = r#"["AAPL","MSFT","NVDA"]"#;
        let insiders = r#"{"data":[{"name":"Newstead Jennifer","change":-2398,"transactionCode":"S","transactionPrice":350.37}]}"#;
        let calendar =
            r#"{"earningsCalendar":[{"symbol":"AAPL","date":"2027-01-27","epsEstimate":2.96}]}"#;
        let news = r#"[{"category":"company","datetime":1797349326,"headline":"Headline","source":"Yahoo","url":"https://example.test"}]"#;
        let (base, requests) = serve(vec![
            (200, recommendation),
            (200, peers),
            (200, insiders),
            (200, calendar),
            (200, news),
        ])
        .await;
        let client = client(&base);

        let rows = client.recommendation("AAPL").await.unwrap();
        assert_eq!(rows[0].total(), 51);
        assert_eq!(
            client.peers("AAPL").await.unwrap(),
            vec!["AAPL", "MSFT", "NVDA"]
        );
        let insiders = client.insiders("AAPL").await.unwrap();
        assert!(insiders[0].is_sale());
        let calendar = client
            .earnings_calendar("AAPL", "2026-12-01", "2027-06-01")
            .await
            .unwrap();
        assert_eq!(calendar[0].date, "2027-01-27");
        let news = client
            .company_news("AAPL", "2026-12-01", "2026-12-15")
            .await
            .unwrap();
        assert_eq!(news[0].headline, "Headline");

        let seen = requests.lock().unwrap();
        for (request, path) in seen.iter().zip([
            "get /api/v1/stock/recommendation?symbol=aapl",
            "get /api/v1/stock/peers?symbol=aapl",
            "get /api/v1/stock/insider-transactions?symbol=aapl",
            "get /api/v1/calendar/earnings?symbol=aapl&from=2026-12-01&to=2027-06-01",
            "get /api/v1/company-news?symbol=aapl&from=2026-12-01&to=2026-12-15",
        ]) {
            let lower = request.to_ascii_lowercase();
            assert!(lower.contains(path), "{lower}");
        }
    }

    #[test]
    fn quotes_keep_the_provider_timestamp_when_present() {
        let quote = parse_quote(
            &serde_json::json!({"c": 398.42, "t": 1_798_675_200_i64}),
            "AVGO",
        )
        .unwrap();
        assert_eq!(quote.price, 398.42);
        assert_eq!(quote.at.unwrap().timestamp(), 1_798_675_200);

        let quote = parse_quote(&serde_json::json!({"c": 398.42, "t": 0}), "AVGO").unwrap();
        assert_eq!(quote.at, None);
        assert!(parse_quote(&serde_json::json!({"c": 0}), "AVGO").is_err());
    }

    #[tokio::test]
    async fn bad_json_is_reported_without_the_key() {
        let (base, _) = serve(vec![(200, "<html>not json</html>")]).await;
        let error = client(&base).profile("AAPL").await.unwrap_err();
        let text = error.to_string();
        assert!(text.contains("invalid response"), "{text}");
        assert!(!text.contains("test-key"), "{text}");
    }
}
