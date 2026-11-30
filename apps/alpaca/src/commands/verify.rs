//! End-to-end credential and connectivity verification.

use crate::render;
use alpa_client::{
    AlpacaClient, Auth, BarsQuery, Error, MarketStream, MarketSubscriptions, ResolveOptions,
    StreamEvent,
};
use alpa_domain::{
    EquityRange, Feed, IntradayReporting, Market, OrderStatusFilter, PortfolioRange, Symbol,
    Timeframe,
};
use chrono::Utc;
use serde_json::json;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckStatus {
    Pass,
    Fail,
    Skip,
}

impl CheckStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Skip => "skip",
        }
    }
}

struct VerifyCheck {
    name: &'static str,
    status: CheckStatus,
    detail: String,
}

/// Exercise every read-only surface the desktop app uses. Intended as the
/// first command to run with real paper credentials.
pub async fn verify(
    options: &ResolveOptions,
    symbol: &str,
    feed: &str,
    timeout_secs: u64,
    require_stream: bool,
    as_json: bool,
) -> Result<(), Error> {
    let started = Instant::now();
    let auth = Auth::resolve(options)?;
    for warning in &auth.warnings {
        if !as_json {
            eprintln!("warning: {warning}");
        }
    }

    let symbol = symbol.trim().to_ascii_uppercase();
    if symbol.is_empty() {
        return Err(Error::Config("symbol cannot be empty".into()));
    }
    let feed: Feed = feed.parse().map_err(Error::Config)?;
    let client = AlpacaClient::new(auth.clone())?;
    let mut checks = Vec::new();
    let mut first_error: Option<Error> = None;

    let account = match client.account().await {
        Ok(account) => account,
        Err(error) => {
            checks.push(VerifyCheck {
                name: "account",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            return finish_verify(&auth, &checks, started.elapsed(), as_json, Some(error));
        }
    };
    checks.push(VerifyCheck {
        name: "account",
        status: CheckStatus::Pass,
        detail: format!(
            "{}  {}  {}",
            account
                .account_number
                .as_deref()
                .map(render::mask_account)
                .unwrap_or_else(|| "-".to_string()),
            account.status.as_deref().unwrap_or("?"),
            account.currency.as_deref().unwrap_or("?")
        ),
    });

    match client.clock().await {
        Ok(clock) => {
            let (label, at) = clock.next_event();
            checks.push(VerifyCheck {
                name: "clock",
                status: CheckStatus::Pass,
                detail: format!(
                    "{} · next {} {}",
                    if clock.is_open { "open" } else { "closed" },
                    label,
                    at.format("%Y-%m-%d %H:%M UTC")
                ),
            });
        }
        Err(error) => {
            checks.push(VerifyCheck {
                name: "clock",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            first_error.get_or_insert(error);
        }
    }

    match client.positions().await {
        Ok(positions) => checks.push(VerifyCheck {
            name: "positions",
            status: CheckStatus::Pass,
            detail: format!("{} open", positions.len()),
        }),
        Err(error) => {
            checks.push(VerifyCheck {
                name: "positions",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            first_error.get_or_insert(error);
        }
    }

    match client.orders(OrderStatusFilter::Open).await {
        Ok(orders) => checks.push(VerifyCheck {
            name: "orders",
            status: CheckStatus::Pass,
            detail: format!("{} open", orders.len()),
        }),
        Err(error) => {
            checks.push(VerifyCheck {
                name: "orders",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            first_error.get_or_insert(error);
        }
    }

    match client
        .portfolio_history(
            EquityRange::preset(PortfolioRange::Month),
            IntradayReporting::MarketHours,
        )
        .await
    {
        Ok(history) if !history.is_empty() => {
            let last = history.latest().expect("checked non-empty");
            checks.push(VerifyCheck {
                name: "equity",
                status: CheckStatus::Pass,
                detail: format!(
                    "1M · {} points · latest {}",
                    history.points.len(),
                    render::money(Some(last.equity))
                ),
            });
        }
        Ok(_) => checks.push(VerifyCheck {
            name: "equity",
            status: CheckStatus::Skip,
            detail: "no portfolio history for this account".into(),
        }),
        Err(error) => {
            checks.push(VerifyCheck {
                name: "equity",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            first_error.get_or_insert(error);
        }
    }

    let query = BarsQuery::recent(Timeframe::Day1, 5, feed);
    match client.bars(&Symbol::new(&symbol), &query).await {
        Ok(bars) if bars.len() >= 2 => {
            let last = bars.last().expect("checked non-empty");
            let age_days = (Utc::now() - last.time).num_days();
            if age_days > 7 {
                let error = Error::Config(format!(
                    "latest bar for {symbol} is {age_days} days old; check the bars window and sort order"
                ));
                checks.push(VerifyCheck {
                    name: "bars",
                    status: CheckStatus::Fail,
                    detail: error.to_string(),
                });
                first_error.get_or_insert(error);
            } else {
                checks.push(VerifyCheck {
                    name: "bars",
                    status: CheckStatus::Pass,
                    detail: format!(
                        "{symbol} 1Day · {} bars · last {} close {}",
                        bars.len(),
                        last.time.format("%Y-%m-%d"),
                        render::money(Some(last.close))
                    ),
                });
            }
        }
        Ok(bars) => {
            let count = bars.len();
            let noun = if count == 1 { "bar" } else { "bars" };
            let error = Error::Config(format!(
                "only {count} {noun} returned for {symbol}; expected a multi-day window \
                 (Alpaca defaults start to today when no range is supplied)"
            ));
            checks.push(VerifyCheck {
                name: "bars",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            first_error.get_or_insert(error);
        }
        Err(error) => {
            checks.push(VerifyCheck {
                name: "bars",
                status: CheckStatus::Fail,
                detail: error.to_string(),
            });
            first_error.get_or_insert(error);
        }
    }

    if !auth.can_stream() {
        if require_stream {
            let error = Error::OAuthStream;
            checks.push(VerifyCheck {
                name: "stream",
                status: CheckStatus::Fail,
                detail: "OAuth profiles cannot authenticate market-data websockets".into(),
            });
            first_error.get_or_insert(error);
        } else {
            checks.push(VerifyCheck {
                name: "stream",
                status: CheckStatus::Skip,
                detail: "OAuth profile: add API keys for live trades".into(),
            });
        }
    } else {
        match verify_stream(&auth, &symbol, feed, timeout_secs).await {
            Ok(detail) => checks.push(VerifyCheck {
                name: "stream",
                status: CheckStatus::Pass,
                detail,
            }),
            Err(error) => {
                checks.push(VerifyCheck {
                    name: "stream",
                    status: CheckStatus::Fail,
                    detail: error.to_string(),
                });
                first_error.get_or_insert(error);
            }
        }
    }

    finish_verify(&auth, &checks, started.elapsed(), as_json, first_error)
}

fn finish_verify(
    auth: &Auth,
    checks: &[VerifyCheck],
    elapsed: Duration,
    as_json: bool,
    error: Option<Error>,
) -> Result<(), Error> {
    let passed = checks
        .iter()
        .filter(|check| check.status == CheckStatus::Pass)
        .count();
    let failed = checks
        .iter()
        .filter(|check| check.status == CheckStatus::Fail)
        .count();
    let skipped = checks
        .iter()
        .filter(|check| check.status == CheckStatus::Skip)
        .count();
    let ok = failed == 0;

    if as_json {
        let checks = checks
            .iter()
            .map(|check| {
                json!({
                    "name": check.name,
                    "status": check.status.label(),
                    "ok": check.status == CheckStatus::Pass,
                    "detail": check.detail,
                })
            })
            .collect::<Vec<_>>();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "ok": ok,
                "mode": auth.mode_label(),
                "profile": auth.profile,
                "credentials": auth.describe_source(),
                "secret_store": auth.secret_backend,
                "base_url": auth.base_url.as_str(),
                "data_url": auth.data_url.as_str(),
                "checks": checks,
                "passed": passed,
                "failed": failed,
                "skipped": skipped,
                "warnings": auth.warnings,
                "elapsed_ms": elapsed.as_millis() as u64,
                "error": error.as_ref().map(ToString::to_string),
            }))
            .unwrap()
        );
    } else {
        println!(
            "Alpaca read-only verification · {} · profile {:?}",
            auth.mode_label(),
            auth.profile
        );
        println!("  {}", auth.describe_source());
        println!();
        for check in checks {
            let marker = match check.status {
                CheckStatus::Pass => "[ok]  ",
                CheckStatus::Fail => "[fail]",
                CheckStatus::Skip => "[skip]",
            };
            println!("  {marker} {:<10} {}", check.name, check.detail);
        }
        let mut summary = format!("{passed} passed");
        if failed > 0 {
            summary.push_str(&format!(", {failed} failed"));
        }
        if skipped > 0 {
            summary.push_str(&format!(", {skipped} skipped"));
        }
        println!();
        println!("{summary} in {:.1}s", elapsed.as_secs_f64());
    }

    match (ok, error) {
        (true, _) => Ok(()),
        (false, Some(error)) => Err(error),
        (false, None) => Err(Error::Config("verification failed".into())),
    }
}

async fn verify_stream(
    auth: &Auth,
    symbol: &str,
    feed: Feed,
    timeout_secs: u64,
) -> Result<String, Error> {
    auth.market_auth_message()?;
    let timeout = Duration::from_secs(timeout_secs.clamp(3, 60));
    let subscriptions = MarketSubscriptions {
        trades: vec![symbol.to_string()],
        bars: vec![symbol.to_string()],
        quotes: Vec::new(),
    };
    let stream = MarketStream::new(auth.clone())
        .with_market(Market::from_symbol(symbol))
        .with_feed(feed);
    let (tx, mut rx) = tokio::sync::mpsc::channel(128);
    let handle = tokio::spawn(async move { stream.run(subscriptions, tx).await });

    let deadline = tokio::time::Instant::now() + timeout;
    let mut authenticated = false;
    let outcome = loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break Err(Error::Stream(format!(
                "no subscription confirmation within {}s (market closed is fine; \
                 authentication should still succeed)",
                timeout.as_secs()
            )));
        }
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Some(StreamEvent::Authenticated)) => authenticated = true,
            Ok(Some(StreamEvent::Subscription { .. })) => break Ok(()),
            Ok(Some(StreamEvent::Error(message))) => break Err(Error::Stream(message)),
            Ok(Some(_)) => {}
            Ok(None) => {
                break Err(Error::Stream(
                    "stream closed before the subscription was confirmed".into(),
                ))
            }
            Err(_) => {
                break Err(Error::Stream(format!(
                    "no subscription confirmation within {}s",
                    timeout.as_secs()
                )))
            }
        }
    };
    handle.abort();
    let _ = handle.await;

    outcome.map(|()| {
        format!(
            "{} · subscribed trades+bars ({})",
            if authenticated {
                "authenticated"
            } else {
                "connected"
            },
            feed.as_api()
        )
    })
}
