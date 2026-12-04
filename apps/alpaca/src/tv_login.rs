//! TradingView browser login and account status commands.
//!
//! The flow mirrors TradingView's Desktop exchange: register a temporary
//! `tradingview://` handler, wait for a loopback callback, complete the token
//! exchange, and store the session in the configured secret backend.
//!
//! Linux only. The handler is restored even when the flow fails.

use alpa_client::{Error, Paths, ResolveOptions};
use alpa_tradingview::{
    build_session, complete_login, complete_two_factor, connect_url, decode_jwt, fetch_quote_token,
    generate_key, key_hash, parse_deeplink, Session, TvError, USER_AGENT,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const DESKTOP_ID: &str = "alpa-tv-auth.desktop";
const SCHEME: &str = "x-scheme-handler/tradingview";
const HANDLER_FILE: &str = "tradingview-handler.json";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct HandlerConfig {
    port: u16,
    secret: String,
    #[serde(default)]
    previous_handler: Option<String>,
}

fn map(error: TvError) -> Error {
    Error::Config(format!("TradingView: {error}"))
}

fn config_error(message: impl Into<String>) -> Error {
    Error::Config(message.into())
}

/// Open the browser login and persist the resulting session.
pub async fn login(
    options: &ResolveOptions,
    no_browser: bool,
    two_factor_code: Option<String>,
    force: bool,
    json: bool,
) -> Result<(), Error> {
    restore_stale_handler(options);

    if !force {
        if let Some(mut existing) = crate::tv_session::load(options)? {
            if existing.ensure_token().await.is_ok() {
                crate::tv_session::save(options, &existing)?;
                return print_session(&existing, options, json, "Already signed in");
            }
        }
    }

    if !cfg!(target_os = "linux") {
        return Err(config_error(
            "TradingView browser login is implemented for Linux only",
        ));
    }

    let previous = previous_handler();
    let key = generate_key().map_err(map)?;
    let digest = key_hash(&key);
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| config_error(format!("could not start the login callback: {error}")))?;
    let port = listener
        .local_addr()
        .map_err(|error| config_error(format!("could not read callback port: {error}")))?
        .port();
    let secret = generate_key().map_err(map)?;
    let mut guard = HandlerGuard::new(options, previous.clone());
    guard
        .install(&HandlerConfig {
            port,
            secret: secret.clone(),
            previous_handler: previous.clone(),
        })
        .map_err(|error| config_error(format!("could not register the login handler: {error}")))?;

    let url = connect_url(&digest, "en");
    if no_browser {
        eprintln!("Open this URL in the browser signed in to TradingView:");
        eprintln!("{url}");
    } else if let Err(error) = open_browser(&url) {
        eprintln!("Could not open a browser ({error}); open this URL manually:");
        eprintln!("{url}");
    } else {
        eprintln!("Opened the TradingView sign-in page in your browser.");
    }
    eprintln!("Waiting for the browser callback (up to 300 seconds)…");

    let token = wait_for_callback(listener, &secret, &digest).await?;
    let mut result = complete_login(&token, &key).await.map_err(map)?;
    if result.two_factor_required() {
        let names = if result.two_factor_types.is_empty() {
            "unknown".to_string()
        } else {
            result.two_factor_types.join(", ")
        };
        let Some(code) = two_factor_code else {
            return Err(config_error(format!(
                "TradingView requires two-factor authentication ({names}); rerun with --2fa-code CODE"
            )));
        };
        let type_name = result
            .two_factor_types
            .first()
            .cloned()
            .unwrap_or_else(|| "totp".to_string());
        let cookies = complete_two_factor(
            &type_name,
            &code,
            &result.cookies,
            result.partial_token.as_deref(),
        )
        .await
        .map_err(map)?;
        result.cookies = cookies;
    }
    if !result.has_session() {
        return Err(config_error(
            "TradingView login finished without a session cookie",
        ));
    }
    let (quote_token, _) = fetch_quote_token(&result.cookies, USER_AGENT)
        .await
        .map_err(map)?;
    let session = build_session(&result, quote_token, USER_AGENT).await;
    crate::tv_session::save(options, &session)?;
    drop(guard);
    print_session(&session, options, json, "Signed in")
}

/// Run the browser login in a child process, used by the Settings dialog.
#[cfg(feature = "gui")]
pub fn run_login_subprocess(options: &ResolveOptions) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = Command::new(exe);
    if let Some(dir) = &options.config_dir {
        command.arg("--config-dir").arg(dir);
    }
    command
        .arg("--secrets")
        .arg(options.effective_backend().label())
        .arg("tv")
        .arg("login");
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("TradingView sign-in failed")
        .trim();
    Err(line.chars().take(120).collect())
}

/// Show the stored account without contacting TradingView.
pub fn status(options: &ResolveOptions, json: bool) -> Result<(), Error> {
    let backend = crate::tv_session::backend_label(options);
    let session = crate::tv_session::load(options)?;
    let now = Utc::now().timestamp();
    if json {
        let value = match &session {
            Some(session) => {
                let summary = session.summary(now);
                json!({
                    "signed_in": !summary.guest,
                    "username": summary.username,
                    "plan": summary.plan,
                    "expires_at": summary.expires_at,
                    "expires_in": summary.expires_in,
                    "backend": backend,
                })
            }
            None => json!({"signed_in": false, "backend": backend}),
        };
        println!("{}", serde_json::to_string_pretty(&value).unwrap());
        return Ok(());
    }
    match session {
        Some(session) => {
            let summary = session.summary(now);
            if summary.guest {
                println!("TradingView: guest (no quote token)");
            } else {
                println!(
                    "TradingView: {} ({})",
                    summary.username.as_deref().unwrap_or("account"),
                    summary.plan.as_deref().unwrap_or("unknown plan")
                );
            }
            if let Some(expires) = summary.expires_at {
                let remaining = summary.expires_in.unwrap_or(0).max(0);
                println!(
                    "  quote token expires in {}m ({}), stored in {backend}",
                    remaining / 60,
                    chrono::DateTime::from_timestamp(expires, 0)
                        .map(|time| time.format("%Y-%m-%d %H:%M UTC").to_string())
                        .unwrap_or_else(|| "-".to_string())
                );
            }
            println!("  cookies: {}", session.cookies.len());
            Ok(())
        }
        None => {
            println!("TradingView: guest (not signed in)");
            println!("  run: alpa tv login");
            Ok(())
        }
    }
}

/// Restore the user's `tradingview://` handler after a crashed login.
pub fn restore_handler_command(options: &ResolveOptions) -> Result<(), Error> {
    let path = handler_config_path(options);
    let Ok(raw) = fs::read_to_string(&path) else {
        println!("No temporary TradingView handler is registered");
        return Ok(());
    };
    let previous = serde_json::from_str::<HandlerConfig>(&raw)
        .ok()
        .and_then(|config| config.previous_handler);
    restore_handler(previous.as_deref())
        .map_err(|error| config_error(format!("could not restore the handler: {error}")))?;
    let _ = fs::remove_file(path);
    println!("TradingView URL handler restored");
    Ok(())
}

pub fn logout(options: &ResolveOptions, json: bool) -> Result<(), Error> {
    restore_stale_handler(options);
    let removed = crate::tv_session::clear(options)?;
    if json {
        println!("{}", json!({ "removed": removed }));
    } else if removed {
        println!("TradingView session removed");
    } else {
        println!("No TradingView session was stored");
    }
    Ok(())
}

/// Forward a `tradingview://` deeplink to the waiting login process.
pub async fn handle_deeplink(options: &ResolveOptions, url: &str) -> Result<(), Error> {
    if !url.starts_with("tradingview://browser-auth") {
        return Ok(());
    }
    let path = handler_config_path(options);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(config) = serde_json::from_str::<HandlerConfig>(&raw) else {
        return Ok(());
    };
    let body = json!({"secret": config.secret, "url": url}).to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", config.port))
        .await
        .map_err(|error| config_error(format!("login callback unavailable: {error}")))?;
    let request = format!(
        "POST /callback HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|error| config_error(format!("login callback write failed: {error}")))?;
    let mut response = [0u8; 256];
    let _ = stream.read(&mut response).await;
    Ok(())
}

async fn wait_for_callback(
    listener: TcpListener,
    secret: &str,
    digest: &str,
) -> Result<String, Error> {
    let deadline = tokio::time::Instant::now() + LOGIN_TIMEOUT;
    loop {
        let (mut socket, _) = tokio::time::timeout_at(deadline, listener.accept())
            .await
            .map_err(|_| config_error("timed out waiting for the browser login"))?
            .map_err(|error| config_error(format!("login callback accept failed: {error}")))?;
        let body = match read_request_body(&mut socket).await {
            Ok(body) => body,
            Err(error) => {
                respond(&mut socket, 400, json!({"error": error.to_string()})).await;
                continue;
            }
        };
        let payload: serde_json::Value = match serde_json::from_slice(&body) {
            Ok(value) => value,
            Err(_) => {
                respond(&mut socket, 400, json!({"error": "invalid json"})).await;
                continue;
            }
        };
        if payload.get("secret").and_then(|value| value.as_str()) != Some(secret) {
            respond(&mut socket, 403, json!({"error": "bad secret"})).await;
            continue;
        }
        let url = payload
            .get("url")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let token = match parse_deeplink(url) {
            Ok(token) => token,
            Err(error) => {
                respond(&mut socket, 400, json!({"error": error.to_string()})).await;
                continue;
            }
        };
        let claims = match decode_jwt(&token) {
            Ok(claims) => claims,
            Err(error) => {
                respond(&mut socket, 400, json!({"error": error.to_string()})).await;
                continue;
            }
        };
        if claims.jti.as_deref() != Some(digest) {
            respond(
                &mut socket,
                400,
                json!({"error": "token does not match this login"}),
            )
            .await;
            continue;
        }
        let now = Utc::now().timestamp();
        if claims.exp.unwrap_or(0) <= now {
            respond(&mut socket, 400, json!({"error": "token expired"})).await;
            continue;
        }
        respond(&mut socket, 200, json!({"ok": true})).await;
        return Ok(token);
    }
}

async fn read_request_body(socket: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let read = socket.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(header_end) = find_header_end(&buffer) {
            let length = content_length(&buffer[..header_end]).unwrap_or(0);
            let body_start = header_end + 4;
            if buffer.len() >= body_start.saturating_add(length) {
                return Ok(buffer[body_start..body_start + length].to_vec());
            }
        }
        if buffer.len() > 64 * 1024 {
            break;
        }
    }
    Ok(Vec::new())
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn content_length(headers: &[u8]) -> Option<usize> {
    String::from_utf8_lossy(headers).lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("content-length") {
            value.trim().parse().ok()
        } else {
            None
        }
    })
}

async fn respond(socket: &mut TcpStream, status: u16, body: serde_json::Value) {
    let body = body.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
}

fn print_session(
    session: &Session,
    options: &ResolveOptions,
    json: bool,
    prefix: &str,
) -> Result<(), Error> {
    if json {
        let summary = session.summary(Utc::now().timestamp());
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "signed_in": !summary.guest,
                "username": summary.username,
                "plan": summary.plan,
                "expires_at": summary.expires_at,
                "backend": crate::tv_session::backend_label(options),
            }))
            .unwrap()
        );
    } else {
        println!(
            "{prefix} as {} ({})",
            session.username.as_deref().unwrap_or("TradingView account"),
            session.plan.as_deref().unwrap_or("unknown plan")
        );
        println!(
            "Session stored in {}.",
            crate::tv_session::backend_label(options)
        );
    }
    Ok(())
}

fn handler_config_path(options: &ResolveOptions) -> PathBuf {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.root().join(HANDLER_FILE)
}

fn write_handler_config(path: &Path, config: &HandlerConfig) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let body =
        serde_json::to_string(config).map_err(|error| io::Error::other(error.to_string()))?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(body.as_bytes())?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        fs::write(path, body)?;
    }
    Ok(())
}

fn restore_stale_handler(options: &ResolveOptions) {
    let path = handler_config_path(options);
    let Ok(raw) = fs::read_to_string(&path) else {
        return;
    };
    let previous = serde_json::from_str::<HandlerConfig>(&raw)
        .ok()
        .and_then(|config| config.previous_handler);
    match restore_handler(previous.as_deref()) {
        Ok(()) => {
            let _ = fs::remove_file(path);
        }
        Err(error) => {
            tracing::warn!(%error, "could not restore the previous tradingview:// handler")
        }
    }
}

struct HandlerGuard {
    options: ResolveOptions,
    previous: Option<String>,
    active: bool,
}

impl HandlerGuard {
    fn new(options: &ResolveOptions, previous: Option<String>) -> Self {
        Self {
            options: options.clone(),
            previous,
            active: false,
        }
    }

    fn install(&mut self, config: &HandlerConfig) -> io::Result<()> {
        let path = handler_config_path(&self.options);
        let root = path.parent().unwrap_or_else(|| Path::new("."));
        write_handler_config(&path, config)?;
        self.active = true;
        install_handler(self.previous.as_deref(), root)
    }
}

impl Drop for HandlerGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if let Err(error) = restore_handler(self.previous.as_deref()) {
            tracing::warn!(%error, "could not restore the tradingview:// handler");
            return;
        }
        let _ = fs::remove_file(handler_config_path(&self.options));
    }
}

fn applications_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("applications")
}

fn desktop_path() -> PathBuf {
    applications_dir().join(DESKTOP_ID)
}

fn desktop_quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn install_handler(previous: Option<&str>, config_root: &Path) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let applications = applications_dir();
    fs::create_dir_all(&applications)?;
    let exe = desktop_quote(&exe.to_string_lossy());
    let root = desktop_quote(&config_root.to_string_lossy());
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=AlpaCanvas TradingView Login\nComment=Temporary handler for TradingView browser login\nExec={exe} --config-dir {root} tv handle %u\nMimeType={SCHEME};\nNoDisplay=true\nTerminal=false\n"
    );
    fs::write(desktop_path(), body)?;
    update_desktop_database(&applications);
    set_default_handler(DESKTOP_ID).map_err(|error| {
        io::Error::other(format!(
            "{error} (previous: {})",
            previous.unwrap_or("none")
        ))
    })
}

fn restore_handler(previous: Option<&str>) -> io::Result<()> {
    let path = desktop_path();
    if path.exists() {
        fs::remove_file(&path)?;
    }
    update_desktop_database(&applications_dir());
    if let Some(previous) = previous.filter(|value| !value.is_empty() && *value != DESKTOP_ID) {
        set_default_handler(previous)?;
    } else {
        remove_association(&scheme_config_path(), DESKTOP_ID);
        remove_association(&applications_dir().join("mimeapps.list"), DESKTOP_ID);
    }
    Ok(())
}

fn update_desktop_database(dir: &Path) {
    let _ = Command::new("update-desktop-database")
        .arg(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

fn previous_handler() -> Option<String> {
    if let Some(value) = command_value("gio", &["mime", SCHEME]) {
        let value = value
            .lines()
            .find(|line| line.contains(SCHEME))
            .and_then(|line| line.rsplit_once(':'))
            .map(|(_, value)| value.trim().trim_matches('"').to_string());
        if value.as_deref().is_some_and(|value| !value.is_empty()) {
            return value;
        }
    }
    command_value("xdg-mime", &["query", "default", SCHEME]).and_then(|value| {
        let value = value.trim().to_string();
        (!value.is_empty()).then_some(value)
    })
}

fn set_default_handler(desktop_id: &str) -> io::Result<()> {
    if command_ok("xdg-mime", &["default", desktop_id, SCHEME]) {
        return Ok(());
    }
    if command_ok("gio", &["mime", SCHEME, desktop_id]) {
        return Ok(());
    }
    Err(io::Error::other(
        "neither xdg-mime nor gio could register the scheme handler",
    ))
}

fn command_value(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn command_ok(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn scheme_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mimeapps.list")
}

fn remove_association(path: &Path, desktop_id: &str) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let key = format!("{SCHEME}=");
    let mut changed = false;
    let mut output = String::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix(&key) {
            let remaining = value
                .split(';')
                .filter(|entry| !entry.is_empty() && *entry != desktop_id)
                .collect::<Vec<_>>();
            changed = true;
            if !remaining.is_empty() {
                output.push_str(&key);
                output.push_str(&remaining.join(";"));
                output.push_str(";\n");
            }
        } else {
            output.push_str(line);
            output.push('\n');
        }
    }
    if changed {
        let _ = fs::write(path, output);
    }
}

fn open_browser(url: &str) -> io::Result<()> {
    let status = Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if status.is_ok() {
        return Ok(());
    }
    Command::new("gio")
        .args(["open", url])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_callback_http_requests() {
        let request =
            b"POST /callback HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 5\r\n\r\nhello";
        let end = find_header_end(request).unwrap();
        assert_eq!(content_length(&request[..end]), Some(5));
        assert_eq!(&request[end + 4..], b"hello");
        assert_eq!(find_header_end(b"no headers"), None);
    }

    #[test]
    fn removes_only_our_handler_association() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mimeapps.list");
        fs::write(
            &path,
            "[Default Applications]\nx-scheme-handler/tradingview=alpa-tv-auth.desktop;tradingview.desktop;\n[Added Associations]\napplication/pdf=zen.desktop;\n",
        )
        .unwrap();
        remove_association(&path, DESKTOP_ID);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains(DESKTOP_ID));
        assert!(text.contains("tradingview.desktop"));
        assert!(text.contains("application/pdf=zen.desktop;"));
    }

    #[test]
    fn quotes_desktop_exec_arguments() {
        assert_eq!(desktop_quote("/a b"), "\"/a b\"");
        assert_eq!(desktop_quote("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn handler_config_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("handler.json");
        let config = HandlerConfig {
            port: 4321,
            secret: "secret".to_string(),
            previous_handler: Some("tradingview.desktop".to_string()),
        };
        write_handler_config(&path, &config).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        let parsed: HandlerConfig = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.port, 4321);
        assert_eq!(
            parsed.previous_handler.as_deref(),
            Some("tradingview.desktop")
        );
    }
}
