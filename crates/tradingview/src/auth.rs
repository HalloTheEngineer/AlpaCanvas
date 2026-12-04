//! TradingView account sessions: quote tokens, cookies, and login exchange.
//!
//! The guest protocol uses a fixed token. An authenticated session instead
//! sends a short-lived quote JWT from `/quote_token/`. Cookies are only needed
//! for HTTP calls (token refresh and profile), never for the data socket.
//!
//! Session values are sensitive. `Session` redacts its token and cookies in
//! `Debug`, and only safe profile fields are persisted.

use crate::error::{Result, TvError};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use reqwest::header::{ACCEPT, COOKIE, ORIGIN, REFERER, SET_COOKIE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fmt;
use std::time::Duration;
use url::Url;

pub const GUEST_TOKEN: &str = "unauthorized_user_token";
pub const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36";
pub const ORIGIN_URL: &str = "https://www.tradingview.com";
pub const AUTH_HOST: &str = "https://auth.tradingview.com";
pub const CONNECT_PATH: &str = "/accounts/tvd/connect/";
pub const COMPLETE_PATH: &str = "/accounts/tvd/complete/";
pub const REDIRECT_URL: &str = "tradingview://browser-auth/";
pub const PROFILE_URL: &str = "https://www.tradingview.com/api/v1/user/profile/me/";
pub const QUOTE_TOKEN_URL: &str = "https://www.tradingview.com/quote_token/";
pub const SESSION_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    #[serde(default = "default_domain")]
    pub domain: String,
    #[serde(default = "default_path")]
    pub path: String,
    #[serde(default)]
    pub expires: Option<i64>,
    #[serde(default)]
    pub secure: bool,
}

fn default_domain() -> String {
    ".tradingview.com".to_string()
}

fn default_path() -> String {
    "/".to_string()
}

fn default_user_agent() -> String {
    USER_AGENT.to_string()
}

fn default_version() -> u32 {
    SESSION_VERSION
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Session {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub created_at: String,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
    #[serde(default)]
    pub cookies: Vec<Cookie>,
    #[serde(default)]
    pub quote_token: String,
    #[serde(default)]
    pub quote_token_exp: Option<i64>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub user_id: Option<i64>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("version", &self.version)
            .field("username", &self.username)
            .field("plan", &self.plan)
            .field("cookies", &format!("[{} redacted]", self.cookies.len()))
            .field("quote_token", &"[REDACTED]")
            .field("quote_token_exp", &self.quote_token_exp)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    pub guest: bool,
    pub username: Option<String>,
    pub plan: Option<String>,
    pub expires_at: Option<i64>,
    pub expires_in: Option<i64>,
}

impl Session {
    pub fn cookie_header(&self) -> String {
        cookie_header(&self.cookies)
    }

    pub fn token(&self) -> &str {
        if self.quote_token.is_empty() {
            GUEST_TOKEN
        } else {
            &self.quote_token
        }
    }

    pub fn needs_refresh(&self, now: i64) -> bool {
        match self.quote_token_exp {
            None => true,
            Some(exp) => exp - 300 <= now,
        }
    }

    pub fn summary(&self, now: i64) -> SessionSummary {
        SessionSummary {
            guest: self.quote_token.is_empty(),
            username: self.username.clone(),
            plan: self.plan.clone(),
            expires_at: self.quote_token_exp,
            expires_in: self.quote_token_exp.map(|exp| exp - now),
        }
    }

    pub fn label(&self) -> String {
        match (&self.username, &self.plan) {
            (Some(username), Some(plan)) if !plan.is_empty() => format!("{username} · {plan}"),
            (Some(username), _) => username.clone(),
            (None, Some(plan)) if !plan.is_empty() => format!("TradingView account · {plan}"),
            _ => "TradingView account".to_string(),
        }
    }

    /// Refresh the quote token when it is missing or close to expiry.
    pub async fn ensure_token(&mut self) -> Result<bool> {
        if !self.quote_token.is_empty() && !self.needs_refresh(Utc::now().timestamp()) {
            return Ok(false);
        }
        self.refresh().await?;
        Ok(true)
    }

    pub async fn refresh(&mut self) -> Result<()> {
        if self.cookies.is_empty() {
            return Err(TvError::Auth(
                "TradingView session has no cookies; run `alpa tv login`".to_string(),
            ));
        }
        let user_agent = if self.user_agent.is_empty() {
            USER_AGENT
        } else {
            &self.user_agent
        };
        let (token, exp) = fetch_quote_token(&self.cookies, user_agent).await?;
        self.quote_token = token;
        self.quote_token_exp = exp;
        Ok(())
    }
}

pub fn cookie_header(cookies: &[Cookie]) -> String {
    // Prefer the broad .tradingview.com cookie when both a host-only and a
    // domain cookie share a name.
    let mut by_name: Vec<(&str, &str, &str)> = Vec::new();
    for cookie in cookies {
        if let Some(existing) = by_name.iter_mut().find(|(name, _, _)| *name == cookie.name) {
            if cookie.domain.starts_with('.') && !existing.2.starts_with('.') {
                *existing = (&cookie.name, &cookie.value, &cookie.domain);
            }
        } else {
            by_name.push((&cookie.name, &cookie.value, &cookie.domain));
        }
    }
    by_name
        .into_iter()
        .map(|(name, value, _)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn parse_set_cookie(header: &str) -> Option<Cookie> {
    let mut parts = header.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut cookie = Cookie {
        name: name.to_string(),
        value: value.trim().to_string(),
        domain: default_domain(),
        path: default_path(),
        expires: None,
        secure: false,
    };
    let now = Utc::now().timestamp();
    for attribute in parts {
        let attribute = attribute.trim();
        let (key, value) = attribute.split_once('=').unwrap_or((attribute, ""));
        match key.trim().to_ascii_lowercase().as_str() {
            "domain" => cookie.domain = value.trim().to_string(),
            "path" => cookie.path = value.trim().to_string(),
            "max-age" => {
                if let Ok(seconds) = value.trim().parse::<i64>() {
                    cookie.expires = Some(now.saturating_add(seconds));
                }
            }
            "expires" => {
                cookie.expires = DateTime::parse_from_rfc2822(value.trim())
                    .ok()
                    .map(|time| time.timestamp());
            }
            "secure" => cookie.secure = true,
            _ => {}
        }
    }
    Some(cookie)
}

pub fn generate_key() -> Result<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| TvError::Protocol(format!("random key failed: {error}")))?;
    Ok(bytes
        .iter()
        .map(|byte| ALPHABET[*byte as usize % ALPHABET.len()] as char)
        .collect())
}

pub fn key_hash(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

pub fn connect_url(digest: &str, locale: &str) -> String {
    let mut url =
        Url::parse(&format!("{AUTH_HOST}{CONNECT_PATH}")).expect("auth connect URL is valid");
    url.query_pairs_mut()
        .append_pair("locale", locale)
        .append_pair("key", digest)
        .append_pair("redirect_url", REDIRECT_URL);
    url.to_string()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Claims {
    pub exp: Option<i64>,
    pub iat: Option<i64>,
    pub jti: Option<String>,
    pub user_id: Option<i64>,
    pub plan: Option<String>,
}

pub fn decode_jwt(token: &str) -> Result<Claims> {
    let mut parts = token.split('.');
    let _header = parts
        .next()
        .ok_or_else(|| TvError::Auth("invalid token: not a JWT".to_string()))?;
    let payload = parts
        .next()
        .ok_or_else(|| TvError::Auth("invalid token: not a JWT".to_string()))?;
    if parts.next().is_none() {
        return Err(TvError::Auth("invalid token: not a JWT".to_string()));
    }
    let encoded = payload.trim_end_matches('=');
    let raw = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| TvError::Auth("invalid token payload".to_string()))?;
    let value: Value = serde_json::from_slice(&raw)
        .map_err(|_| TvError::Auth("invalid token payload".to_string()))?;
    Ok(Claims {
        exp: value.get("exp").and_then(Value::as_i64),
        iat: value.get("iat").and_then(Value::as_i64),
        jti: value.get("jti").and_then(Value::as_str).map(str::to_string),
        user_id: value.get("user_id").and_then(Value::as_i64),
        plan: value
            .get("plan")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

pub fn parse_deeplink(raw: &str) -> Result<String> {
    let url =
        Url::parse(raw).map_err(|_| TvError::Auth("not a tradingview:// deeplink".to_string()))?;
    if url.scheme() != "tradingview" || url.host_str() != Some("browser-auth") {
        return Err(TvError::Auth(
            "unexpected tradingview:// deeplink".to_string(),
        ));
    }
    url.query_pairs()
        .find(|(key, _)| key == "token")
        .map(|(_, value)| value.into_owned())
        .filter(|token| !token.is_empty())
        .ok_or_else(|| TvError::Auth("deeplink has no token".to_string()))
}

pub struct CompleteResult {
    pub cookies: Vec<Cookie>,
    pub user: Value,
    pub two_factor_types: Vec<String>,
    pub partial_token: Option<String>,
}

impl CompleteResult {
    pub fn has_session(&self) -> bool {
        self.cookies.iter().any(|cookie| cookie.name == "sessionid")
    }

    pub fn two_factor_required(&self) -> bool {
        !self.two_factor_types.is_empty()
    }
}

pub async fn complete_login(token: &str, key_source: &str) -> Result<CompleteResult> {
    let client = http_client()?;
    let response = client
        .post(format!("{AUTH_HOST}{COMPLETE_PATH}"))
        .query(&[("token", token), ("key_source", key_source)])
        .header(REFERER, format!("{ORIGIN_URL}/"))
        .header(ACCEPT, "application/json")
        .header("x-requested-with", "XMLHttpRequest")
        .header("x-language", "en")
        .send()
        .await
        .map_err(TvError::Http)?;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.text().await.map_err(TvError::Http)?;
    let payload: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({ "raw": body }));
    let cookies = cookies_from_headers(&headers);
    let code = payload
        .get("code")
        .or_else(|| payload.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if matches!(code, "2FA_required" | "2FA_challenge_not_generated") {
        let types = payload
            .get("two_factor_types")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("name").and_then(Value::as_str))
            .map(str::to_string)
            .collect();
        return Ok(CompleteResult {
            cookies,
            user: payload.get("user").cloned().unwrap_or(Value::Null),
            two_factor_types: types,
            partial_token: payload
                .get("partial_token")
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }
    // 409 means the exchange was already completed; cookies decide whether
    // the session is usable.
    if !status.is_success() && status.as_u16() != 409 {
        return Err(TvError::Auth(format!(
            "login completion failed: HTTP {status}: {}",
            truncate(&body)
        )));
    }
    let result = CompleteResult {
        cookies,
        user: payload.get("user").cloned().unwrap_or(payload),
        two_factor_types: Vec::new(),
        partial_token: None,
    };
    if !result.has_session() {
        return Err(TvError::Auth(
            "login completed but no sessionid cookie was returned".to_string(),
        ));
    }
    Ok(result)
}

pub async fn complete_two_factor(
    type_name: &str,
    code: &str,
    cookies: &[Cookie],
    partial_token: Option<&str>,
) -> Result<Vec<Cookie>> {
    let client = http_client()?;
    let quoted = urlencoding_name(type_name);
    let mut payload = json!({ "code": code });
    if let Some(partial_token) = partial_token {
        payload["partial_token"] = json!(partial_token);
    }
    let mut last_error = "unknown error".to_string();
    // The web client has used both JSON and form endpoints; try both.
    for form in [false, true] {
        let url = if form {
            format!("{AUTH_HOST}/accounts/two-factor/complete/{quoted}/")
        } else {
            format!("{AUTH_HOST}/accounts/two-factor/signin/{quoted}/")
        };
        let mut request = client
            .post(url.clone())
            .header(COOKIE, cookie_header(cookies))
            .header(REFERER, format!("{ORIGIN_URL}/"))
            .header(ACCEPT, "application/json")
            .header("x-requested-with", "XMLHttpRequest")
            .header("x-language", "en");
        if form {
            let mut fields = vec![("code", code.to_string())];
            if let Some(partial_token) = partial_token {
                fields.push(("partial_token", partial_token.to_string()));
            }
            request = request.form(&fields);
        } else {
            request = request.json(&payload);
        }
        let response = request.send().await.map_err(TvError::Http)?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.text().await.map_err(TvError::Http)?;
        if !status.is_success() {
            last_error = format!("HTTP {status}: {}", truncate(&body));
            continue;
        }
        let mut merged = cookies.to_vec();
        merge_cookies(&mut merged, cookies_from_headers(&headers));
        if !merged.iter().any(|cookie| cookie.name == "sessionid") {
            last_error = format!("no sessionid cookie from {url}");
            continue;
        }
        return Ok(merged);
    }
    Err(TvError::Auth(format!(
        "2FA completion failed: {last_error}"
    )))
}

pub async fn fetch_quote_token(
    cookies: &[Cookie],
    user_agent: &str,
) -> Result<(String, Option<i64>)> {
    let client = http_client()?;
    let response = client
        .post(QUOTE_TOKEN_URL)
        .header(COOKIE, cookie_header(cookies))
        .header(ORIGIN, ORIGIN_URL)
        .header(REFERER, format!("{ORIGIN_URL}/chart/"))
        .header(reqwest::header::USER_AGENT, user_agent)
        .form(&Vec::<(String, String)>::new())
        .send()
        .await
        .map_err(TvError::Http)?;
    let status = response.status();
    let body = response.text().await.map_err(TvError::Http)?;
    if matches!(status.as_u16(), 401 | 403) {
        return Err(TvError::Auth(
            "TradingView rejected the session; run `alpa tv login --force`".to_string(),
        ));
    }
    if !status.is_success() {
        return Err(TvError::Auth(format!(
            "quote token request failed: HTTP {status}: {}",
            truncate(&body)
        )));
    }
    parse_quote_token_body(&body)
}

fn parse_quote_token_body(body: &str) -> Result<(String, Option<i64>)> {
    let value: Value = serde_json::from_str(body)
        .map_err(|_| TvError::Auth("quote token response was not JSON".to_string()))?;
    let token = match value {
        Value::String(token) => token,
        Value::Object(object) => object
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| TvError::Auth("quote token response had no token".to_string()))?,
        _ => {
            return Err(TvError::Auth(
                "quote token response was unexpected".to_string(),
            ))
        }
    };
    let exp = decode_jwt(&token).ok().and_then(|claims| claims.exp);
    Ok((token, exp))
}

pub async fn fetch_profile(cookies: &[Cookie]) -> Result<Value> {
    let client = http_client()?;
    let response = client
        .get(PROFILE_URL)
        .header(COOKIE, cookie_header(cookies))
        .header(ACCEPT, "application/json")
        .header(REFERER, format!("{ORIGIN_URL}/"))
        .send()
        .await
        .map_err(TvError::Http)?;
    if !response.status().is_success() {
        return Ok(Value::Null);
    }
    response.json::<Value>().await.map_err(TvError::Http)
}

pub async fn build_session(
    result: &CompleteResult,
    quote_token: String,
    user_agent: &str,
) -> Session {
    let profile = fetch_profile(&result.cookies).await.unwrap_or(Value::Null);
    let claims = decode_jwt(&quote_token).unwrap_or_default();
    let text = |key: &str| {
        profile
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                result
                    .user
                    .get(key)
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
    };
    let username = text("username");
    let plan = text("pro_plan")
        .or_else(|| claims.plan.clone())
        .or_else(|| Some("free".to_string()));
    let user_id = profile.get("id").and_then(Value::as_i64).or(claims.user_id);
    Session {
        version: SESSION_VERSION,
        created_at: Utc::now().to_rfc3339(),
        user_agent: user_agent.to_string(),
        cookies: result.cookies.clone(),
        quote_token,
        quote_token_exp: claims.exp,
        username,
        plan,
        user_id,
    }
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(TvError::Http)
}

fn cookies_from_headers(headers: &reqwest::header::HeaderMap) -> Vec<Cookie> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(parse_set_cookie)
        .collect()
}

fn merge_cookies(into: &mut Vec<Cookie>, from: Vec<Cookie>) {
    for cookie in from {
        if let Some(existing) = into
            .iter_mut()
            .find(|existing| existing.name == cookie.name && existing.domain == cookie.domain)
        {
            *existing = cookie;
        } else {
            into.push(cookie);
        }
    }
}

fn truncate(body: &str) -> String {
    body.chars().take(300).collect()
}

fn urlencoding_name(value: &str) -> String {
    let mut url = Url::parse("https://example.invalid/").expect("valid base");
    url.path_segments_mut()
        .expect("base URL supports path segments")
        .push(value);
    url.path().trim_start_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(payload: &str) -> String {
        let encoded = URL_SAFE_NO_PAD.encode(payload.as_bytes());
        format!("eyJhbGciOiJub25lIn0.{encoded}.sig")
    }

    #[test]
    fn decodes_jwt_claims() {
        let claims = decode_jwt(&token(
            r#"{"exp":1770000000,"iat":1760000000,"jti":"abc","user_id":42,"plan":"pro"}"#,
        ))
        .unwrap();
        assert_eq!(claims.exp, Some(1_770_000_000));
        assert_eq!(claims.jti.as_deref(), Some("abc"));
        assert_eq!(claims.user_id, Some(42));
        assert_eq!(claims.plan.as_deref(), Some("pro"));
    }

    #[test]
    fn hashes_keys_and_builds_connect_url() {
        assert_eq!(
            key_hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let url = connect_url("digest", "en");
        assert!(url.contains("redirect_url=tradingview%3A%2F%2Fbrowser-auth%2F"));
        assert!(url.contains("key=digest"));
    }

    #[test]
    fn parses_deeplinks_and_rejects_other_hosts() {
        assert_eq!(
            parse_deeplink("tradingview://browser-auth/?token=abc").unwrap(),
            "abc"
        );
        assert!(parse_deeplink("tradingview://other/?token=abc").is_err());
        assert!(parse_deeplink("https://example.com/?token=abc").is_err());
    }

    #[test]
    fn parses_and_merges_cookies() {
        let first =
            parse_set_cookie("sessionid=abc; Domain=.tradingview.com; Path=/; Secure; HttpOnly")
                .unwrap();
        assert_eq!(first.name, "sessionid");
        assert_eq!(first.domain, ".tradingview.com");
        assert!(first.secure);
        let expired =
            parse_set_cookie("sessionid_sign=xyz; Expires=Wed, 09 Jun 2021 10:18:14 GMT; Path=/")
                .unwrap();
        assert_eq!(expired.expires, Some(1_623_233_894));
        let header = cookie_header(&[
            Cookie {
                name: "sessionid".to_string(),
                value: "host".to_string(),
                domain: "www.tradingview.com".to_string(),
                ..first.clone()
            },
            first,
            expired,
        ]);
        assert!(header.contains("sessionid=abc"));
        assert!(header.contains("sessionid_sign=xyz"));
    }

    #[test]
    fn refresh_window_is_five_minutes() {
        let mut session = Session {
            version: SESSION_VERSION,
            created_at: String::new(),
            user_agent: USER_AGENT.to_string(),
            cookies: Vec::new(),
            quote_token: "jwt".to_string(),
            quote_token_exp: Some(1_000),
            username: None,
            plan: None,
            user_id: None,
        };
        assert!(!session.needs_refresh(699));
        assert!(session.needs_refresh(700));
        assert!(session.needs_refresh(701));
        session.quote_token_exp = None;
        assert!(session.needs_refresh(0));
    }

    #[test]
    fn session_round_trips_and_redacts_debug() {
        let session = Session {
            version: SESSION_VERSION,
            created_at: "now".to_string(),
            user_agent: USER_AGENT.to_string(),
            cookies: vec![Cookie {
                name: "sessionid".to_string(),
                value: "secret-cookie".to_string(),
                domain: ".tradingview.com".to_string(),
                path: "/".to_string(),
                expires: None,
                secure: true,
            }],
            quote_token: "secret-token".to_string(),
            quote_token_exp: Some(5),
            username: Some("alice".to_string()),
            plan: Some("pro".to_string()),
            user_id: Some(1),
        };
        let debug = format!("{session:?}");
        assert!(!debug.contains("secret-token"));
        assert!(!debug.contains("secret-cookie"));
        let json = serde_json::to_string(&session).unwrap();
        let back: Session = serde_json::from_str(&json).unwrap();
        assert_eq!(back.quote_token, "secret-token");
        assert_eq!(back.label(), "alice · pro");
    }

    #[test]
    fn parses_quote_token_responses() {
        let jwt = token(r#"{"exp":1770000000,"plan":"pro"}"#);
        let (parsed, exp) = parse_quote_token_body(&serde_json::to_string(&jwt).unwrap()).unwrap();
        assert_eq!(parsed, jwt);
        assert_eq!(exp, Some(1_770_000_000));
        let (parsed, _) = parse_quote_token_body(&json!({"token": jwt}).to_string()).unwrap();
        assert_eq!(parsed, jwt);
        assert!(parse_quote_token_body("not json").is_err());
        assert!(parse_quote_token_body("{\"other\":1}").is_err());
    }

    #[test]
    fn guest_session_uses_guest_token() {
        let session = Session {
            version: SESSION_VERSION,
            created_at: String::new(),
            user_agent: USER_AGENT.to_string(),
            cookies: Vec::new(),
            quote_token: String::new(),
            quote_token_exp: None,
            username: None,
            plan: None,
            user_id: None,
        };
        assert_eq!(session.token(), GUEST_TOKEN);
    }
}
