//! Typed REST client for the Alpaca trading and market-data APIs.

use crate::{
    auth::Auth,
    error::{api_error, Error, Result},
};
use alpa_domain::{
    Account, Adjustment, Asset, Bar, BarsResponse, Clock, EquityRange, Feed, IntradayReporting,
    Order, OrderStatusFilter, PortfolioHistory, PortfolioHistoryResponse, Position, Symbol,
    Timeframe,
};
use chrono::{NaiveDate, TimeZone, Utc};
use chrono_tz::America::New_York;
use reqwest::{
    header::{HeaderMap, RETRY_AFTER},
    Client, StatusCode, Url,
};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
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

    pub async fn account(&self) -> Result<Account> {
        self.get(&self.auth.base_url, "/v2/account", &[]).await
    }

    pub async fn positions(&self) -> Result<Vec<Position>> {
        self.get(&self.auth.base_url, "/v2/positions", &[]).await
    }

    pub async fn orders(&self, filter: OrderStatusFilter) -> Result<Vec<Order>> {
        let query = [("status", filter.as_api().to_string())];
        self.get(&self.auth.base_url, "/v2/orders", &query).await
    }

    pub async fn clock(&self) -> Result<Clock> {
        self.get(&self.auth.base_url, "/v2/clock", &[]).await
    }

    /// Fetch the account equity curve for a preset or custom range.
    pub async fn assets(&self) -> Result<Vec<Asset>> {
        let params = [
            ("status", "active".to_string()),
            ("asset_class", "us_equity".to_string()),
        ];
        self.get(&self.auth.base_url, "/v2/assets", &params).await
    }

    pub async fn portfolio_history(
        &self,
        range: EquityRange,
        reporting: IntradayReporting,
    ) -> Result<PortfolioHistory> {
        if !range.is_valid() {
            return Err(Error::Config(
                "custom range end date must be on or after the start date".into(),
            ));
        }
        let path = "/v2/account/portfolio/history";
        let timeframe = range.timeframe();
        let response: PortfolioHistoryResponse = match self
            .get(
                &self.auth.base_url,
                path,
                &portfolio_params(range, timeframe, reporting),
            )
            .await
        {
            Ok(response) => response,
            Err(Error::Api {
                status,
                ref message,
                ..
            }) if timeframe != "1D"
                && matches!(status, 400 | 422)
                && message.to_ascii_lowercase().contains("timeframe") =>
            {
                tracing::debug!(%range, "retrying portfolio history with daily bars");
                self.get(
                    &self.auth.base_url,
                    path,
                    &portfolio_params(range, "1D", reporting),
                )
                .await?
            }
            Err(error) => return Err(error),
        };
        Ok(PortfolioHistory::from_response(response, range, reporting))
    }

    pub async fn bars(&self, symbol: &Symbol, query: &BarsQuery) -> Result<Vec<Bar>> {
        let params = bars_params(query);
        let path = format!("/v2/stocks/{}/bars", symbol.as_str());
        let response: BarsResponse = self.get(&self.auth.data_url, &path, &params).await?;
        let mut bars = response.bars;
        bars.reverse();
        Ok(bars)
    }

    /// Fetch bars for several symbols in one request. Used by the watchlist
    /// quote refresh to avoid one request per symbol.
    pub async fn bars_multi(
        &self,
        symbols: &[Symbol],
        query: &BarsQuery,
    ) -> Result<HashMap<String, Vec<Bar>>> {
        if symbols.is_empty() {
            return Ok(HashMap::new());
        }
        let mut params = bars_params(query);
        let symbols = symbols
            .iter()
            .map(Symbol::as_str)
            .collect::<Vec<_>>()
            .join(",");
        params.push(("symbols", symbols));
        let response: MultiBarsResponse = self
            .get(&self.auth.data_url, "/v2/stocks/bars", &params)
            .await?;
        let mut bars = response.bars;
        for series in bars.values_mut() {
            series.reverse();
        }
        Ok(bars)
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

#[derive(Debug, Clone)]
pub struct BarsQuery {
    pub timeframe: Timeframe,
    pub limit: u32,
    pub feed: Feed,
    pub adjustment: Adjustment,
    pub start: Option<chrono::DateTime<chrono::Utc>>,
    pub end: Option<chrono::DateTime<chrono::Utc>>,
}

impl Default for BarsQuery {
    fn default() -> Self {
        Self {
            timeframe: Timeframe::Day1,
            limit: 30,
            feed: Feed::Iex,
            adjustment: Adjustment::All,
            start: None,
            end: None,
        }
    }
}

impl BarsQuery {
    /// Build a query with an explicit recent window.
    ///
    /// Alpaca defaults `start` to the beginning of the current day when it is
    /// omitted, which makes a daily request return just one bar regardless of
    /// `limit`. The lookback is deliberately generous to cover weekends and
    /// market holidays.
    pub fn recent(timeframe: Timeframe, limit: u32, feed: Feed) -> Self {
        let limit_i64 = i64::from(limit);
        let lookback_days = match timeframe {
            Timeframe::Min1 => 7,
            Timeframe::Min5 => 14,
            Timeframe::Min15 => 30,
            Timeframe::Min30 => 45,
            Timeframe::Hour1 => 120,
            Timeframe::Hour4 => 400,
            Timeframe::Day1 => (limit_i64 * 2 + 10).max(30),
            Timeframe::Week1 => (limit_i64 * 14 + 30).max(120),
            Timeframe::Month1 => (limit_i64 * 62 + 30).max(400),
        };
        let end = chrono::Utc::now();
        let start = end - chrono::TimeDelta::days(lookback_days);
        Self {
            timeframe,
            limit,
            feed,
            adjustment: Adjustment::All,
            start: Some(start),
            end: Some(end),
        }
    }
}

fn portfolio_params(
    range: EquityRange,
    timeframe: &str,
    reporting: IntradayReporting,
) -> Vec<(&'static str, String)> {
    let mut params = vec![
        ("timeframe", timeframe.to_string()),
        ("cashflow_types", "JNLC,CSD,CSW".to_string()),
    ];
    match range {
        EquityRange::Preset { range } => {
            params.push(("period", range.period().to_string()));
        }
        EquityRange::Custom { start, end } => {
            let (start, end) = custom_bounds(start, end, timeframe);
            params.push(("start", start));
            params.push(("end", end));
        }
    }
    if timeframe != "1D" {
        params.push(("intraday_reporting", reporting.as_api().to_string()));
    }
    params
}

fn custom_bounds(start: NaiveDate, end: NaiveDate, timeframe: &str) -> (String, String) {
    let start_naive = start.and_hms_opt(0, 0, 0).expect("valid start time");
    let end_naive = end.and_hms_opt(23, 59, 59).expect("valid end time");
    if timeframe == "1D" {
        return (
            format!("{}T00:00:00Z", start.format("%Y-%m-%d")),
            format!("{}T23:59:59Z", end.format("%Y-%m-%d")),
        );
    }
    let start_utc = New_York
        .from_local_datetime(&start_naive)
        .earliest()
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&start_naive));
    let end_utc = New_York
        .from_local_datetime(&end_naive)
        .earliest()
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&end_naive));
    (start_utc.to_rfc3339(), end_utc.to_rfc3339())
}

fn bars_params(query: &BarsQuery) -> Vec<(&'static str, String)> {
    let mut params: Vec<(&'static str, String)> = vec![
        ("timeframe", query.timeframe.as_api().to_string()),
        ("limit", query.limit.to_string()),
        ("feed", query.feed.as_api().to_string()),
        ("adjustment", query.adjustment.as_api().to_string()),
        // Ask for the newest bars first; with sort=asc and a limit, Alpaca
        // returns the oldest bars in the requested range.
        ("sort", "desc".to_string()),
    ];
    if let Some(start) = query.start {
        params.push(("start", start.to_rfc3339()));
    }
    if let Some(end) = query.end {
        params.push(("end", end.to_rfc3339()));
    }
    params
}

#[derive(Debug, serde::Deserialize)]
struct MultiBarsResponse {
    #[serde(default)]
    bars: HashMap<String, Vec<Bar>>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{AuthSource, Credentials, EnvSnapshot};
    use crate::secrets::SecretString;
    use alpa_domain::PortfolioRange;

    fn auth() -> Auth {
        Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot::default(),
        )
        .unwrap()
    }

    #[test]
    fn recent_bars_query_has_a_padded_window() {
        let query = BarsQuery::recent(Timeframe::Day1, 260, Feed::Iex);
        let start = query.start.expect("start");
        let end = query.end.expect("end");
        assert!(start < end);
        assert!((end - start).num_days() >= 400);
        assert_eq!(query.limit, 260);
        assert_eq!(query.adjustment, Adjustment::All);
    }

    #[test]
    fn short_timeframes_still_get_a_multi_day_window() {
        let query = BarsQuery::recent(Timeframe::Min1, 300, Feed::Iex);
        let start = query.start.expect("start");
        let end = query.end.expect("end");
        assert!((end - start).num_days() >= 7);
    }

    #[test]
    fn client_uses_configured_base_urls() {
        let client = AlpacaClient::new(auth()).unwrap();
        assert_eq!(
            client.auth().base_url.host_str(),
            Some("paper-api.alpaca.markets")
        );
        assert_eq!(
            client.auth().data_url.host_str(),
            Some("data.alpaca.markets")
        );
    }

    async fn capture_request(credentials: Credentials) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();

            let body = r#"{"id":"test-account"}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
            request
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            credentials,
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                base_url: Some(format!("http://{addr}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        client.account().await.unwrap();
        server.await.unwrap()
    }

    #[tokio::test]
    async fn bars_request_newest_first_and_return_chronologically() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = r#"{"bars":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":1},{"t":"2026-11-26T04:00:00Z","o":99,"h":100,"l":98,"c":99.5,"v":1}],"symbol":"SPY","next_page_token":null}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            request
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                data_url: Some(format!("http://{address}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        let bars = client
            .bars(
                &Symbol::new("SPY"),
                &BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex),
            )
            .await
            .unwrap();
        let request = server.await.unwrap();

        assert!(request.contains("sort=desc"));
        assert_eq!(bars.len(), 2);
        assert!(bars[0].time < bars[1].time);
        assert_eq!(bars[1].time.format("%Y-%m-%d").to_string(), "2026-11-27");
    }

    #[tokio::test]
    async fn multi_bars_are_grouped_and_chronological() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = r#"{"bars":{"SPY":[{"t":"2026-11-27T04:00:00Z","o":100,"h":101,"l":99,"c":100.5,"v":1},{"t":"2026-11-26T04:00:00Z","o":99,"h":100,"l":98,"c":99.5,"v":1}],"QQQ":[{"t":"2026-11-27T04:00:00Z","o":400,"h":401,"l":399,"c":400.5,"v":2}]}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            request
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                data_url: Some(format!("http://{address}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        let bars = client
            .bars_multi(
                &[Symbol::new("SPY"), Symbol::new("QQQ")],
                &BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex),
            )
            .await
            .unwrap();
        let request = server.await.unwrap();

        assert!(request.contains("symbols=SPY"));
        assert!(request.contains("QQQ"));
        assert_eq!(bars["SPY"].len(), 2);
        assert!(bars["SPY"][0].time < bars["SPY"][1].time);
        assert_eq!(bars["QQQ"].len(), 1);
    }

    #[test]
    fn portfolio_history_params_cover_presets_and_custom_days() {
        let preset = portfolio_params(
            EquityRange::preset(PortfolioRange::Month),
            "1H",
            IntradayReporting::MarketHours,
        );
        assert!(preset.contains(&("period", "1M".to_string())));
        assert!(preset.contains(&("timeframe", "1H".to_string())));
        assert!(preset.contains(&("cashflow_types", "JNLC,CSD,CSW".to_string())));
        assert!(preset.contains(&("intraday_reporting", "market_hours".to_string())));

        let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let end = chrono::NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let custom = portfolio_params(
            EquityRange::Custom { start, end },
            "1D",
            IntradayReporting::ExtendedHours,
        );
        assert!(custom.contains(&("start", "2026-01-01T00:00:00Z".to_string())));
        assert!(custom.contains(&("end", "2026-01-31T23:59:59Z".to_string())));
        assert!(!custom.iter().any(|(key, _)| *key == "period"));
        assert!(!custom.iter().any(|(key, _)| *key == "intraday_reporting"));
    }

    #[tokio::test]
    async fn assets_parse_and_request_active_equities() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = r#"[{"symbol":"AAPL","name":"Apple Inc.","class":"us_equity","exchange":"NASDAQ","status":"active","tradable":true}]"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
            request
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                base_url: Some(format!("http://{address}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        let assets = client.assets().await.unwrap();
        let request = server.await.unwrap();
        assert!(request.contains("GET /v2/assets"));
        assert!(request.contains("status=active"));
        assert!(request.contains("asset_class=us_equity"));
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].symbol, "AAPL");
        assert_eq!(assets[0].name, "Apple Inc.");
    }

    #[tokio::test]
    async fn portfolio_history_parses_equity_points() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = r#"{"base_value":100000.0,"base_value_asof":"2026-11-20","equity":[100000.5,null,100250.25],"profit_loss":[0.5,null,250.25],"profit_loss_pct":[0.000005,null,0.0025],"timeframe":"1H","timestamp":[1763703000,1763706600,1763710200]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
            request
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                base_url: Some(format!("http://{address}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        let history = client
            .portfolio_history(
                EquityRange::preset(PortfolioRange::Month),
                IntradayReporting::MarketHours,
            )
            .await
            .unwrap();
        let request = server.await.unwrap();

        assert!(request.contains("GET /v2/account/portfolio/history"));
        assert!(request.contains("period=1M"));
        assert!(request.contains("timeframe=1H"));
        assert_eq!(history.points.len(), 2);
        assert_eq!(
            history.points[0].equity,
            rust_decimal::Decimal::new(1000005, 1)
        );
        assert_eq!(
            history.points[1].equity,
            rust_decimal::Decimal::new(10025025, 2)
        );
        assert_eq!(history.base_value_asof.unwrap().to_string(), "2026-11-20");
        assert_eq!(history.timeframe, "1H");
        assert!(history.change().unwrap() > rust_decimal::Decimal::ZERO);
    }

    #[tokio::test]
    async fn portfolio_history_custom_range_uses_dates_and_extended_hours() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let body = r#"{"base_value":100.0,"equity":[100.0,101.0],"cashflow":{"CSD":[0.0,10.0]},"timeframe":"5Min","timestamp":[1767243600,1767243900]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
            request
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                base_url: Some(format!("http://{address}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let end = chrono::NaiveDate::from_ymd_opt(2026, 1, 7).unwrap();
        let history = client
            .portfolio_history(
                EquityRange::Custom { start, end },
                IntradayReporting::ExtendedHours,
            )
            .await
            .unwrap();
        let request = server.await.unwrap();

        assert!(request.contains("timeframe=5Min"));
        assert!(request.contains("start=2026-01-01T05%3A00%3A00"));
        assert!(request.contains("end=2026-01-08T04%3A59%3A59"));
        assert!(request.contains("intraday_reporting=extended_hours"));
        assert!(request.contains("cashflow_types=JNLC%2CCSD%2CCSW"));
        assert!(!request.contains("period="));
        assert_eq!(history.points.len(), 2);
        assert_eq!(
            history.cashflows,
            vec![rust_decimal::Decimal::ZERO, rust_decimal::Decimal::from(10)]
        );
        assert_eq!(
            history.summary(true).change,
            Some(rust_decimal::Decimal::from(-9))
        );
    }

    #[tokio::test]
    async fn portfolio_history_retries_with_daily_bars() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            for attempt in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = vec![0u8; 8192];
                let read = socket.read(&mut buffer).await.unwrap();
                requests.push(String::from_utf8_lossy(&buffer[..read]).to_string());
                let (status, body) = if attempt == 0 {
                    (
                        "400 Bad Request",
                        r#"{"code":400,"message":"invalid timeframe provided: 1H"}"#.to_string(),
                    )
                } else {
                    (
                        "200 OK",
                        r#"{"base_value":100.0,"equity":[100.0,101.0],"profit_loss":[0.0,1.0],"profit_loss_pct":[0.0,0.01],"timeframe":"1D","timestamp":[1763703000,1763710200]}"#.to_string(),
                    )
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                socket.flush().await.ok();
            }
            requests
        });

        let auth = Auth::from_credentials(
            "test",
            false,
            Credentials::ApiKey {
                key: SecretString::new("PK"),
                secret: SecretString::new("SECRET"),
            },
            AuthSource::ProfileApiKey,
            &EnvSnapshot {
                base_url: Some(format!("http://{address}")),
                ..Default::default()
            },
        )
        .unwrap();
        let client = AlpacaClient::new(auth).unwrap();
        let history = client
            .portfolio_history(
                EquityRange::preset(PortfolioRange::Month),
                IntradayReporting::MarketHours,
            )
            .await
            .unwrap();
        let requests = server.await.unwrap();

        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("timeframe=1H"));
        assert!(requests[1].contains("timeframe=1D"));
        assert_eq!(history.timeframe, "1D");
        assert_eq!(history.points.len(), 2);
    }

    #[tokio::test]
    async fn api_keys_use_apca_headers() {
        let request = capture_request(Credentials::ApiKey {
            key: SecretString::new("PK_TEST"),
            secret: SecretString::new("SECRET_TEST"),
        })
        .await;
        let lower = request.to_ascii_lowercase();
        assert!(request.starts_with("GET /v2/account "), "{request}");
        assert!(lower.contains("apca-api-key-id: pk_test"), "{request}");
        assert!(
            lower.contains("apca-api-secret-key: secret_test"),
            "{request}"
        );
        assert!(!lower.contains("authorization:"), "{request}");
    }

    #[tokio::test]
    async fn oauth_uses_bearer_header() {
        let request = capture_request(Credentials::OAuth {
            token: SecretString::new("OAUTH_TOKEN"),
            scopes: None,
        })
        .await;
        let lower = request.to_ascii_lowercase();
        assert!(
            lower.contains("authorization: bearer oauth_token"),
            "{request}"
        );
        assert!(!lower.contains("apca-api-key-id"), "{request}");
    }

    #[test]
    fn backoff_honors_retry_after() {
        assert_eq!(
            backoff(0, Some(Duration::from_secs(2))),
            Duration::from_secs(2)
        );
        assert!(backoff(0, None) >= Duration::from_millis(500));
    }
}
