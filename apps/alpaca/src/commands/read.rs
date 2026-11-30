//! Read-only CLI commands and diagnostics.

use crate::render;
use alpa_client::{AlpacaClient, Auth, BarsQuery, Error, Paths, ResolveOptions};
use alpa_domain::{Adjustment, Feed, OrderStatusFilter, Symbol, Timeframe};
use chrono::Utc;
use serde_json::json;

use super::{client, parse_timestamp};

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
