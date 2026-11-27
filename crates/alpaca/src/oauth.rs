//! Alpaca OAuth 2.0 authorization-code flow for paper accounts.
//!
//! Alpaca's market-data WebSockets do not accept OAuth tokens (a licensing
//! restriction), so an OAuth profile is REST-only. API keys remain the only
//! way to receive live trades and 1-minute bars.

use crate::{
    error::{Error, Result},
    secrets::SecretString,
};
use serde::Deserialize;
use std::{
    env, fmt,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Notify,
};
use url::Url;
use zeroize::Zeroize;

pub const AUTHORIZE_URL: &str = "https://app.alpaca.markets/oauth/authorize";
pub const TOKEN_URL: &str = "https://api.alpaca.markets/oauth/token";
pub const DEFAULT_SCOPE: &str = "data";
pub const CALLBACK_PORTS: [u16; 5] = [41920, 41921, 41922, 41923, 41924];

/// Lets a shell abort a login that is waiting for the browser callback.
#[derive(Debug, Default)]
struct CancelState {
    notify: Notify,
    cancelled: AtomicBool,
}

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<CancelState>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.0.notify.notify_one();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::SeqCst)
    }

    async fn cancelled(&self) {
        self.0.notify.notified().await;
    }
}

#[derive(Clone)]
pub struct OAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub authorize_url: String,
    pub token_url: String,
    pub scope: String,
    pub ports: Vec<u16>,
}

impl OAuthConfig {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            authorize_url: AUTHORIZE_URL.to_string(),
            token_url: TOKEN_URL.to_string(),
            scope: DEFAULT_SCOPE.to_string(),
            ports: CALLBACK_PORTS.to_vec(),
        }
    }

    /// Read client credentials from the environment, falling back to values
    /// baked in at build time. Endpoint/scope/port overrides exist for tests
    /// and staging.
    pub fn from_env() -> Result<Self> {
        let client_id = env_value("ALPA_OAUTH_CLIENT_ID")
            .or_else(|| option_env!("ALPA_OAUTH_CLIENT_ID").map(str::to_string));
        let client_secret = env_value("ALPA_OAUTH_CLIENT_SECRET")
            .or_else(|| option_env!("ALPA_OAUTH_CLIENT_SECRET").map(str::to_string));
        let (Some(client_id), Some(client_secret)) = (client_id, client_secret) else {
            return Err(Error::Config(
                "OAuth is not configured in this build. Register an Alpaca OAuth app with \
                 redirect URIs http://localhost:41920/callback through 41924, then set \
                 ALPA_OAUTH_CLIENT_ID and ALPA_OAUTH_CLIENT_SECRET. See docs/oauth.md."
                    .into(),
            ));
        };

        let mut config = Self::new(client_id, client_secret);
        if let Some(url) = env_value("ALPA_OAUTH_AUTHORIZE_URL") {
            config.authorize_url = url;
        }
        if let Some(url) = env_value("ALPA_OAUTH_TOKEN_URL") {
            config.token_url = url;
        }
        if let Some(scope) = env_value("ALPA_OAUTH_SCOPE") {
            config.scope = scope;
        }
        if let Some(raw) = env_value("ALPA_OAUTH_PORT") {
            let port = raw.parse::<u16>().map_err(|error| {
                Error::Config(format!("invalid ALPA_OAUTH_PORT {raw:?}: {error}"))
            })?;
            config.ports = vec![port];
        }
        Ok(config)
    }
}

impl fmt::Debug for OAuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthConfig")
            .field("client_id", &self.client_id)
            .field("client_secret", &"[REDACTED]")
            .field("authorize_url", &self.authorize_url)
            .field("token_url", &self.token_url)
            .field("scope", &self.scope)
            .field("ports", &self.ports)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct OAuthLoginOptions {
    pub timeout: Duration,
    pub cancel: CancelToken,
}

impl Default for OAuthLoginOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(120),
            cancel: CancelToken::new(),
        }
    }
}

#[derive(Clone)]
pub struct OAuthToken {
    access_token: SecretString,
    pub token_type: Option<String>,
    pub scope: Option<String>,
}

impl OAuthToken {
    pub fn new(
        access_token: impl Into<String>,
        token_type: Option<String>,
        scope: Option<String>,
    ) -> Self {
        Self {
            access_token: SecretString::new(access_token.into()),
            token_type,
            scope,
        }
    }

    pub fn access_token(&self) -> &str {
        self.access_token.expose()
    }
}

impl fmt::Debug for OAuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthToken")
            .field("access_token", &"[REDACTED]")
            .field("token_type", &self.token_type)
            .field("scope", &self.scope)
            .finish()
    }
}

/// Run the authorization-code flow. The callback receives the URL to open in
/// a browser before the loopback listener starts waiting.
pub async fn login<F>(
    config: &OAuthConfig,
    options: OAuthLoginOptions,
    on_authorize_url: F,
) -> Result<OAuthToken>
where
    F: FnOnce(&str),
{
    let state = random_state()?;
    let (listener, port) = bind_listener(&config.ports).await?;
    let redirect_uri = format!("http://localhost:{port}/callback");
    let url = build_authorize_url(config, &redirect_uri, &state)?;
    on_authorize_url(&url);
    let code = wait_for_callback(listener, &state, options.timeout, options.cancel).await?;
    exchange_code(config, &code, &redirect_uri).await
}

fn build_authorize_url(config: &OAuthConfig, redirect_uri: &str, state: &str) -> Result<String> {
    let mut url = Url::parse(&config.authorize_url)
        .map_err(|error| Error::Config(format!("invalid OAuth authorize URL: {error}")))?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", &config.client_id);
        query.append_pair("redirect_uri", redirect_uri);
        query.append_pair("state", state);
        query.append_pair("env", "paper");
        if !config.scope.trim().is_empty() {
            query.append_pair("scope", config.scope.trim());
        }
    }
    Ok(url.to_string())
}

fn random_state() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::Config(format!("generating OAuth state: {error}")))?;
    let mut state = String::with_capacity(32);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(state, "{byte:02x}");
    }
    Ok(state)
}

async fn bind_listener(ports: &[u16]) -> Result<(TcpListener, u16)> {
    if ports.is_empty() {
        return Err(Error::Config("no OAuth callback ports configured".into()));
    }
    let mut errors = Vec::new();
    for &port in ports {
        match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                let address = listener.local_addr().map_err(|error| {
                    Error::Config(format!("reading OAuth listener address: {error}"))
                })?;
                return Ok((listener, address.port()));
            }
            Err(error) => errors.push(format!("127.0.0.1:{port}: {error}")),
        }
    }
    Err(Error::Config(format!(
        "could not bind an OAuth callback port: {}",
        errors.join("; ")
    )))
}

enum CallbackOutcome {
    Authorized(String),
    Ignored,
}

async fn wait_for_callback(
    listener: TcpListener,
    expected_state: &str,
    timeout: Duration,
    cancel: CancelToken,
) -> Result<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(timeout_error(timeout));
        }
        let accepted = tokio::select! {
            _ = cancel.cancelled() => {
                return Err(Error::Config("OAuth login cancelled".into()));
            }
            result = tokio::time::timeout(remaining, listener.accept()) => result,
        };
        let (mut stream, _) = match accepted {
            Ok(Ok(pair)) => pair,
            Ok(Err(error)) => {
                return Err(Error::Config(format!(
                    "OAuth callback listener failed: {error}"
                )))
            }
            Err(_) => return Err(timeout_error(timeout)),
        };
        match handle_connection(&mut stream, expected_state).await {
            Ok(CallbackOutcome::Authorized(code)) => return Ok(code),
            Ok(CallbackOutcome::Ignored) => continue,
            Err(error) => return Err(error),
        }
    }
}

async fn handle_connection(
    stream: &mut TcpStream,
    expected_state: &str,
) -> Result<CallbackOutcome> {
    let Some(request) = read_request(stream).await? else {
        return Ok(CallbackOutcome::Ignored);
    };
    let Some(path) = request_path(&request) else {
        let _ = write_response(stream, 400, &error_page("Invalid request")).await;
        return Ok(CallbackOutcome::Ignored);
    };
    if path != "/callback" && !path.starts_with("/callback?") {
        let _ = write_response(stream, 404, &error_page("Not found")).await;
        return Ok(CallbackOutcome::Ignored);
    }
    match parse_callback(path, expected_state) {
        Ok(code) => {
            write_response(stream, 200, &success_page()).await?;
            Ok(CallbackOutcome::Authorized(code))
        }
        Err(error) => {
            let _ = write_response(stream, 400, &error_page(&error.to_string())).await;
            Err(error)
        }
    }
}

async fn read_request(stream: &mut TcpStream) -> Result<Option<String>> {
    let mut buffer = Vec::with_capacity(2048);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") || buffer.len() >= 16 * 1024 {
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let mut chunk = [0u8; 1024];
        match tokio::time::timeout(remaining, stream.read(&mut chunk)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(read)) => buffer.extend_from_slice(&chunk[..read]),
            Ok(Err(error)) => {
                return Err(Error::Config(format!("reading OAuth callback: {error}")))
            }
            Err(_) => break,
        }
    }
    if buffer.is_empty() {
        Ok(None)
    } else {
        Ok(Some(String::from_utf8_lossy(&buffer).into_owned()))
    }
}

fn request_path(request: &str) -> Option<&str> {
    let line = request.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    parts.next()
}

fn parse_callback(target: &str, expected_state: &str) -> Result<String> {
    let url = Url::parse(&format!("http://localhost{target}"))
        .map_err(|error| Error::Config(format!("invalid OAuth callback: {error}")))?;
    let mut state = None;
    let mut code = None;
    let mut error = None;
    let mut description = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" => state = Some(value.into_owned()),
            "code" => code = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            "error_description" => description = Some(value.into_owned()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return Err(Error::Config(
            "OAuth state mismatch (possible CSRF attack)".into(),
        ));
    }
    if let Some(error) = error {
        let message = description
            .filter(|value| !value.is_empty())
            .unwrap_or(error);
        return Err(Error::Config(format!("authorization denied: {message}")));
    }
    code.filter(|value| !value.is_empty())
        .ok_or_else(|| Error::Config("no authorization code received".into()))
}

async fn write_response(stream: &mut TcpStream, status: u16, body: &str) -> Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "OK",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .await
        .map_err(|error| Error::Config(format!("writing OAuth callback response: {error}")))?;
    let _ = stream.shutdown().await;
    Ok(())
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    token_type: Option<String>,
    #[serde(default)]
    scope: Option<String>,
}

async fn exchange_code(config: &OAuthConfig, code: &str, redirect_uri: &str) -> Result<OAuthToken> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(format!("alpa/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(Error::Network)?;
    let response = client
        .post(&config.token_url)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .map_err(Error::Network)?;

    let status = response.status();
    let mut body = response.text().await.map_err(Error::Network)?;
    if !status.is_success() {
        let message = token_error_message(&body);
        body.zeroize();
        return Err(Error::Config(format!(
            "OAuth token exchange failed (HTTP {}): {message}",
            status.as_u16()
        )));
    }

    let parsed: std::result::Result<TokenResponse, _> = serde_json::from_str(&body);
    body.zeroize();
    let parsed = parsed.map_err(Error::Decode)?;
    if parsed.access_token.is_empty() {
        return Err(Error::Config(
            "OAuth token exchange returned an empty access token".into(),
        ));
    }
    Ok(OAuthToken {
        access_token: SecretString::new(parsed.access_token),
        token_type: parsed.token_type,
        scope: parsed.scope,
    })
}

fn token_error_message(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        for key in ["error_description", "error", "message"] {
            if let Some(message) = value.get(key).and_then(|value| value.as_str()) {
                return message.to_string();
            }
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "empty response".to_string()
    } else {
        trimmed.chars().take(300).collect()
    }
}

fn env_value(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().to_string())
}

fn timeout_error(timeout: Duration) -> Error {
    Error::Config(format!(
        "timed out waiting for OAuth authorization after {}s. Check the browser window and try again.",
        timeout.as_secs()
    ))
}

fn success_page() -> String {
    page(
        "Authorization successful",
        "You can close this tab and return to AlpaCanvas.",
        "#26a69a",
    )
}

fn error_page(message: &str) -> String {
    page("Authorization failed", &escape_html(message), "#ef5350")
}

fn page(heading: &str, message: &str, color: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>AlpaCanvas</title></head>
<body style="margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0a0c11;color:#e8ecf3;font-family:system-ui,sans-serif">
<main style="max-width:34rem;padding:2rem;text-align:center">
<h1 style="color:{color};font-size:1.4rem">{heading}</h1>
<p style="color:#9aa4b2;line-height:1.5">{message}</p>
<p style="color:#5b6472;font-size:.85rem">AlpaCanvas · read-only Alpaca dashboard</p>
</main>
</body>
</html>"#
    )
}

fn escape_html(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read as _, Write as _};
    use tokio::net::TcpListener;

    #[test]
    fn authorize_url_requests_paper_data_scope() {
        let config = OAuthConfig::new("client-123", "secret");
        let url =
            build_authorize_url(&config, "http://localhost:41920/callback", "state-abc").unwrap();
        let parsed = Url::parse(&url).unwrap();
        let params: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["client_id"], "client-123");
        assert_eq!(params["env"], "paper");
        assert_eq!(params["scope"], "data");
        assert_eq!(params["state"], "state-abc");
        assert_eq!(params["redirect_uri"], "http://localhost:41920/callback");
    }

    #[test]
    fn callback_requires_matching_state() {
        assert_eq!(
            parse_callback("/callback?code=abc&state=xyz", "xyz").unwrap(),
            "abc"
        );
        assert!(parse_callback("/callback?code=abc&state=other", "xyz").is_err());
        assert!(parse_callback("/callback?code=abc", "xyz").is_err());
    }

    #[test]
    fn callback_reports_denial_and_missing_code() {
        let denied = parse_callback(
            "/callback?error=access_denied&error_description=user%20said%20no&state=xyz",
            "xyz",
        )
        .unwrap_err();
        assert!(denied.to_string().contains("user said no"));
        assert!(parse_callback("/callback?state=xyz", "xyz").is_err());
    }

    #[test]
    fn html_is_escaped() {
        assert_eq!(escape_html("<script>"), "&lt;script&gt;");
    }

    #[tokio::test]
    async fn loopback_flow_exchanges_the_code() {
        let token_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let token_address = token_listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = token_listener.accept().await.unwrap();
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let read = socket.read(&mut chunk).await.unwrap();
                if read == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..read]);
                if let Some(head_end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buffer[..head_end]);
                    let content_length = head
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if buffer.len() >= head_end + 4 + content_length {
                        break;
                    }
                }
            }
            let request = String::from_utf8_lossy(&buffer);
            assert!(request.contains("grant_type=authorization_code"));
            assert!(request.contains("code=test-code"));
            let body = r#"{"access_token":"token-123","token_type":"bearer","scope":"data"}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });

        let mut config = OAuthConfig::new("client", "secret");
        config.token_url = format!("http://{token_address}/oauth/token");
        config.ports = vec![0];

        let token = login(
            &config,
            OAuthLoginOptions {
                timeout: Duration::from_secs(5),
                cancel: CancelToken::new(),
            },
            |authorize_url| {
                let parsed = Url::parse(authorize_url).unwrap();
                let mut redirect = String::new();
                let mut state = String::new();
                for (key, value) in parsed.query_pairs() {
                    match key.as_ref() {
                        "redirect_uri" => redirect = value.into_owned(),
                        "state" => state = value.into_owned(),
                        _ => {}
                    }
                }
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(100));
                    let redirect = Url::parse(&redirect).unwrap();
                    let port = redirect.port().unwrap();
                    let target = format!("/callback?code=test-code&state={state}");
                    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                    write!(
                        stream,
                        "GET {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    let mut response = String::new();
                    stream.read_to_string(&mut response).unwrap();
                    assert!(response.contains("200 OK"));
                });
            },
        )
        .await
        .unwrap();

        assert_eq!(token.access_token(), "token-123");
        assert_eq!(token.scope.as_deref(), Some("data"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn login_can_be_cancelled() {
        let mut config = OAuthConfig::new("client", "secret");
        config.ports = vec![0];
        let cancel = CancelToken::new();
        let cancel_for_task = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_for_task.cancel();
        });
        let result = login(
            &config,
            OAuthLoginOptions {
                timeout: Duration::from_secs(5),
                cancel,
            },
            |_| {},
        )
        .await;
        let error = result.unwrap_err();
        assert!(error.to_string().contains("cancelled"));
    }
}
