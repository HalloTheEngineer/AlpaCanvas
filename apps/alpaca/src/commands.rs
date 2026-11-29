use crate::render;
use alpa_client::{
    AlpacaClient, Auth, BarsQuery, Error, MarketStream, MarketSubscriptions, Paths, ResolveOptions,
    StreamEvent,
};
use alpa_domain::{
    Adjustment, EquityRange, Feed, IntradayReporting, Market, OrderStatusFilter, PortfolioRange,
    Symbol, Timeframe,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use std::time::{Duration, Instant};

pub async fn doctor(options: &ResolveOptions, as_json: bool) -> Result<(), Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let profiles = paths.list_profiles();
    let active = paths.active_profile();

    let auth = match Auth::resolve(options) {
        Ok(auth) => auth,
        Err(error) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "config_dir": paths.root(),
                        "active_profile": active,
                        "profiles": profiles,
                        "credentials": null,
                        "error": error.to_string(),
                        "hint": error.hint(),
                    }))
                    .unwrap()
                );
            } else {
                render::kv("config dir", paths.root().display());
                render::kv("active profile", &active);
                render::kv(
                    "profiles",
                    if profiles.is_empty() {
                        "(none)".to_string()
                    } else {
                        profiles.join(", ")
                    },
                );
                render::kv("credentials", "none");
            }
            return Err(error);
        }
    };

    for warning in &auth.warnings {
        eprintln!("warning: {warning}");
    }
    let streaming = auth.can_stream();
    let client = AlpacaClient::new(auth)?;
    let account = client.account().await;

    let clock = match account {
        Ok(_) => client.clock().await.ok(),
        Err(_) => None,
    };

    if as_json {
        let account_json = account.as_ref().ok().map(|account| {
            json!({
                "account_number": account.account_number.as_deref().map(render::mask_account),
                "status": account.status,
                "currency": account.currency,
                "equity": account.equity,
                "buying_power": account.buying_power,
                "cash": account.cash,
                "day_pl": account.day_pl(),
            })
        });
        let value = json!({
            "config_dir": paths.root(),
            "active_profile": client.auth().profile,
            "profiles": profiles,
            "credentials": client.auth().describe_source(),
            "secret_store": client.auth().secret_backend,
            "mode": client.auth().mode_label(),
            "streaming": streaming,
            "base_url": client.auth().base_url.as_str(),
            "data_url": client.auth().data_url.as_str(),
            "account": account_json,
            "clock": clock.map(|clock| json!({
                "is_open": clock.is_open,
                "timestamp": clock.timestamp,
                "next_open": clock.next_open,
                "next_close": clock.next_close,
            })),
            "error": account.as_ref().err().map(|e| e.to_string()),
        });
        println!("{}", serde_json::to_string_pretty(&value).unwrap());
    } else {
        render::kv("config dir", paths.root().display());
        render::kv("active profile", &client.auth().profile);
        render::kv(
            "profiles",
            if profiles.is_empty() {
                "(none)".to_string()
            } else {
                profiles.join(", ")
            },
        );
        render::kv("credentials", client.auth().describe_source());
        render::kv("secret store", client.auth().secret_backend);
        render::kv(
            "base url",
            client.auth().base_url.as_str().trim_end_matches('/'),
        );
        render::kv(
            "data url",
            client.auth().data_url.as_str().trim_end_matches('/'),
        );
        render::kv("mode", client.auth().mode_label());
        render::kv(
            "streaming",
            if streaming {
                "API keys"
            } else {
                "unavailable (OAuth)"
            },
        );

        match &account {
            Ok(account) => {
                let number = account
                    .account_number
                    .as_deref()
                    .map(render::mask_account)
                    .unwrap_or_else(|| "-".to_string());
                render::kv(
                    "account",
                    format!(
                        "{}  {}  {}",
                        number,
                        account.status.as_deref().unwrap_or("?"),
                        account.currency.as_deref().unwrap_or("?")
                    ),
                );
                render::kv("equity", render::money(account.equity));
                render::kv("buying power", render::money(account.buying_power));
                render::kv(
                    "day p&l",
                    format!(
                        "{}  ({})",
                        render::signed(account.day_pl()),
                        render::pct(account.day_pl_pct())
                    ),
                );
            }
            Err(error) => render::kv("account", format!("error: {error}")),
        }

        if let Some(clock) = clock {
            let (next_label, next_at) = clock.next_event();
            render::kv(
                "market",
                format!(
                    "{} (next {} {})",
                    if clock.is_open { "open" } else { "closed" },
                    next_label,
                    next_at.format("%Y-%m-%d %H:%M UTC")
                ),
            );
        }
        render::kv("checked at", Utc::now().format("%Y-%m-%d %H:%M:%S UTC"));
    }

    account.map(|_| ())
}

pub async fn account(options: &ResolveOptions, as_json: bool) -> Result<(), Error> {
    let client = client(options).await?;
    let account = client.account().await?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&account).unwrap());
        return Ok(());
    }

    render::kv(
        "account",
        account
            .account_number
            .as_deref()
            .map(render::mask_account)
            .unwrap_or_else(|| "-".to_string()),
    );
    render::kv("status", account.status.as_deref().unwrap_or("-"));
    render::kv("currency", account.currency.as_deref().unwrap_or("-"));
    render::kv("mode", client.auth().mode_label());
    render::kv("equity", render::money(account.equity));
    render::kv("last equity", render::money(account.last_equity));
    render::kv("cash", render::money(account.cash));
    render::kv("buying power", render::money(account.buying_power));
    render::kv("long value", render::money(account.long_market_value));
    render::kv("short value", render::money(account.short_market_value));
    render::kv(
        "day p&l",
        format!(
            "{}  ({})",
            render::signed(account.day_pl()),
            render::pct(account.day_pl_pct())
        ),
    );
    render::kv("daytrades", account.daytrade_count.unwrap_or(0));
    render::kv(
        "blocked",
        format!(
            "trading={} account={}",
            account.trading_blocked.unwrap_or(false),
            account.account_blocked.unwrap_or(false)
        ),
    );
    Ok(())
}

pub async fn positions(options: &ResolveOptions, as_json: bool) -> Result<(), Error> {
    let client = client(options).await?;
    let positions = client.positions().await?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&positions).unwrap());
        return Ok(());
    }

    if positions.is_empty() {
        println!("No open positions.");
        return Ok(());
    }

    let rows = positions
        .iter()
        .map(|position| {
            vec![
                position.symbol.to_string(),
                position.side.clone().unwrap_or_else(|| "-".to_string()),
                render::money(Some(position.qty)),
                render::money(position.avg_entry_price),
                render::money(position.current_price),
                render::money(position.market_value),
                render::signed(position.unrealized_pl),
                render::pct(position.unrealized_plpc),
            ]
        })
        .collect::<Vec<_>>();

    render::table(
        &[
            "SYMBOL", "SIDE", "QTY", "AVG", "LAST", "MKT VAL", "UNREAL", "PL%",
        ],
        &rows,
    );

    let total: rust_decimal::Decimal = positions
        .iter()
        .filter_map(|position| position.unrealized_pl)
        .sum();
    println!("\nUnrealized P&L: {}", render::signed(Some(total)));
    Ok(())
}

pub async fn orders(options: &ResolveOptions, status: &str, as_json: bool) -> Result<(), Error> {
    let filter: OrderStatusFilter = status.parse().map_err(Error::Config)?;
    let client = client(options).await?;
    let orders = client.orders(filter).await?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&orders).unwrap());
        return Ok(());
    }

    if orders.is_empty() {
        println!("No {} orders.", filter);
        return Ok(());
    }

    let rows = orders
        .iter()
        .map(|order| {
            vec![
                render::short_id(&order.id),
                order.symbol.to_string(),
                order.side.to_string(),
                order.order_type.to_string(),
                render::money(order.qty),
                render::money(order.filled_qty),
                render::money(order.limit_price),
                order
                    .status
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "-".to_string()),
                render::ts(order.submitted_at),
            ]
        })
        .collect::<Vec<_>>();

    render::table(
        &[
            "ID",
            "SYMBOL",
            "SIDE",
            "TYPE",
            "QTY",
            "FILLED",
            "LIMIT",
            "STATUS",
            "SUBMITTED",
        ],
        &rows,
    );
    Ok(())
}

pub struct BarsRequest<'a> {
    pub symbol: &'a str,
    pub timeframe: &'a str,
    pub limit: u32,
    pub feed: &'a str,
    pub adjustment: &'a str,
    pub start: Option<&'a str>,
    pub end: Option<&'a str>,
    pub as_json: bool,
}

pub async fn bars(options: &ResolveOptions, request: BarsRequest<'_>) -> Result<(), Error> {
    let BarsRequest {
        symbol,
        timeframe,
        limit,
        feed,
        adjustment,
        start,
        end,
        as_json,
    } = request;
    let timeframe = timeframe.parse::<Timeframe>().map_err(Error::Config)?;
    let feed = feed.parse::<Feed>().map_err(Error::Config)?;
    let mut query = BarsQuery::recent(timeframe, limit, feed);
    query.adjustment = adjustment.parse::<Adjustment>().map_err(Error::Config)?;
    if let Some(start) = start {
        query.start = Some(parse_timestamp(start, "start")?);
    }
    if let Some(end) = end {
        query.end = Some(parse_timestamp(end, "end")?);
    }
    let symbol = Symbol::new(symbol);
    let client = client(options).await?;
    let bars = client.bars(&symbol, &query).await?;

    if as_json {
        println!("{}", serde_json::to_string_pretty(&bars).unwrap());
        return Ok(());
    }

    if bars.is_empty() {
        println!("No bars returned for {symbol} ({}).", query.timeframe);
        return Ok(());
    }

    let rows = bars
        .iter()
        .map(|bar| {
            vec![
                bar.time.format("%Y-%m-%d %H:%M").to_string(),
                render::money(Some(bar.open)),
                render::money(Some(bar.high)),
                render::money(Some(bar.low)),
                render::money(Some(bar.close)),
                bar.volume.to_string(),
                render::money(bar.vwap),
            ]
        })
        .collect::<Vec<_>>();

    render::table(
        &[
            "TIME (UTC)",
            "OPEN",
            "HIGH",
            "LOW",
            "CLOSE",
            "VOLUME",
            "VWAP",
        ],
        &rows,
    );
    Ok(())
}

pub async fn clock(options: &ResolveOptions, as_json: bool) -> Result<(), Error> {
    let client = client(options).await?;
    let clock = client.clock().await?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&clock).unwrap());
        return Ok(());
    }

    render::kv("state", if clock.is_open { "open" } else { "closed" });
    render::kv("timestamp", clock.timestamp.format("%Y-%m-%d %H:%M:%S UTC"));
    render::kv("next open", clock.next_open.format("%Y-%m-%d %H:%M UTC"));
    render::kv("next close", clock.next_close.format("%Y-%m-%d %H:%M UTC"));
    Ok(())
}

pub async fn watch(
    options: &ResolveOptions,
    symbols: &[String],
    count: usize,
    trades: bool,
    bars: bool,
    quotes: bool,
    feed: &str,
) -> Result<(), Error> {
    let auth = Auth::resolve(options)?;
    for warning in &auth.warnings {
        eprintln!("warning: {warning}");
    }
    // Fail before spawning if this credential type cannot stream at all.
    auth.market_auth_message()?;
    let symbols: Vec<String> = symbols
        .iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
        .collect();
    let all = !trades && !bars && !quotes;
    let subscriptions = MarketSubscriptions {
        trades: if trades || all {
            symbols.clone()
        } else {
            Vec::new()
        },
        bars: if bars { symbols.clone() } else { Vec::new() },
        quotes: if quotes { symbols } else { Vec::new() },
    };

    println!(
        "streaming {} via {} ({} events, Ctrl-C to stop)",
        client_name(&subscriptions),
        feed,
        count
    );

    let feed = feed.parse::<Feed>().map_err(Error::Config)?;
    let mut groups = Vec::new();
    for market in [Market::Equity, Market::Crypto] {
        let group = MarketSubscriptions {
            trades: subscriptions
                .trades
                .iter()
                .filter(|symbol| Market::from_symbol(symbol) == market)
                .cloned()
                .collect(),
            bars: subscriptions
                .bars
                .iter()
                .filter(|symbol| Market::from_symbol(symbol) == market)
                .cloned()
                .collect(),
            quotes: subscriptions
                .quotes
                .iter()
                .filter(|symbol| Market::from_symbol(symbol) == market)
                .cloned()
                .collect(),
        };
        if !group.is_empty() {
            groups.push((market, group));
        }
    }
    if groups.is_empty() {
        return Err(Error::Config("no symbols to stream".into()));
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let mut handles = Vec::new();
    for (market, group) in groups {
        let auth = auth.clone();
        let tx = tx.clone();
        handles.push(tokio::spawn(async move {
            let stream = MarketStream::new(auth).with_market(market).with_feed(feed);
            stream.run(group, tx).await
        }));
    }
    drop(tx);

    let mut seen = 0usize;
    let mut last_error: Option<String> = None;
    while seen < count {
        match tokio::time::timeout(Duration::from_secs(25), rx.recv()).await {
            Ok(Some(event)) => {
                if let StreamEvent::Error(message) = &event {
                    last_error = Some(message.clone());
                }
                print_event(&event);
                if event.is_data() {
                    seen += 1;
                }
            }
            Ok(None) => break,
            Err(_) => {
                eprintln!("no events in 25s (market closed, or the feed is quiet)");
                break;
            }
        }
    }

    for handle in handles {
        handle.abort();
        let _ = handle.await;
    }

    if seen < count {
        if let Some(message) = last_error {
            return Err(Error::Stream(message));
        }
    }
    Ok(())
}

fn print_event(event: &StreamEvent) {
    match event {
        StreamEvent::Connected => println!("[connected]"),
        StreamEvent::Authenticated => println!("[authenticated]"),
        StreamEvent::Subscription {
            trades,
            quotes,
            bars,
        } => println!(
            "[subscribed] trades={} quotes={} bars={}",
            trades.len(),
            quotes.len(),
            bars.len()
        ),
        StreamEvent::Trade {
            symbol,
            price,
            size,
            time,
        } => println!(
            "{}  TRADE  {:<6} {:>10} x {}",
            fmt_time(*time),
            symbol,
            price,
            size
        ),
        StreamEvent::Quote {
            symbol,
            bid,
            ask,
            bid_size,
            ask_size,
            time,
        } => println!(
            "{}  QUOTE  {:<6} bid {} x {} / ask {} x {}",
            fmt_time(*time),
            symbol,
            bid,
            bid_size,
            ask,
            ask_size
        ),
        StreamEvent::Bar { symbol, bar } => println!(
            "{}  BAR    {:<6} O {} H {} L {} C {} V {}",
            fmt_time(bar.time),
            symbol,
            bar.open,
            bar.high,
            bar.low,
            bar.close,
            bar.volume
        ),
        StreamEvent::Reconnecting { attempt, delay_ms } => {
            eprintln!("[reconnecting] attempt {attempt} in {delay_ms}ms")
        }
        StreamEvent::Error(message) => eprintln!("[stream error] {message}"),
        StreamEvent::Other(value) => println!("[frame] {value}"),
    }
}

fn fmt_time(time: Option<chrono::DateTime<Utc>>) -> String {
    time.map(|dt| dt.format("%H:%M:%S%.3f").to_string())
        .unwrap_or_else(|| "--:--:--".to_string())
}

fn client_name(subscriptions: &MarketSubscriptions) -> String {
    let mut channels = Vec::new();
    if !subscriptions.trades.is_empty() {
        channels.push("trades");
    }
    if !subscriptions.bars.is_empty() {
        channels.push("bars");
    }
    if !subscriptions.quotes.is_empty() {
        channels.push("quotes");
    }
    channels.join("+")
}

async fn client(options: &ResolveOptions) -> Result<AlpacaClient, Error> {
    let auth = Auth::resolve(options)?;
    for warning in &auth.warnings {
        eprintln!("warning: {warning}");
    }
    if auth.live {
        eprintln!("! LIVE account ({})", auth.base_url);
    }
    AlpacaClient::new(auth)
}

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

fn parse_timestamp(value: &str, name: &str) -> Result<DateTime<Utc>, Error> {
    if let Ok(timestamp) = DateTime::parse_from_rfc3339(value) {
        return Ok(timestamp.with_timezone(&Utc));
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let time = if name == "end" {
            date.and_hms_opt(23, 59, 59)
        } else {
            date.and_hms_opt(0, 0, 0)
        };
        return Ok(time.expect("valid time of day").and_utc());
    }
    Err(Error::Config(format!(
        "invalid {name} {value:?}; use RFC3339 or YYYY-MM-DD"
    )))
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
