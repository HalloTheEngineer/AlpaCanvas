//! Acceptance probes for the unofficial TradingView guest protocol.

use alpa_client::Error;
use alpa_tradingview::{TvClient, TvError};
use rust_decimal::Decimal;
use serde_json::json;

fn map(error: TvError) -> Error {
    Error::Config(format!("TradingView: {error}"))
}

pub async fn resolve(symbol: &str, json: bool) -> Result<(), Error> {
    let mut client = TvClient::connect().await.map_err(map)?;
    let info = client.resolve(symbol).await.map_err(map)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&info).unwrap());
    } else {
        println!("{} -> {}", info.requested, info.symbol);
        if let Some(description) = &info.description {
            println!("  {description}");
        }
        println!(
            "  exchange={} type={} session={} timezone={}",
            info.exchange.as_deref().unwrap_or("-"),
            info.kind.as_deref().unwrap_or("-"),
            info.session.as_deref().unwrap_or("-"),
            info.timezone.as_deref().unwrap_or("-")
        );
        println!(
            "  update={}{}",
            info.update_mode.as_deref().unwrap_or("-"),
            if info.delayed() { " (delayed)" } else { "" }
        );
    }
    Ok(())
}

pub async fn history(
    symbol: &str,
    resolution: &str,
    count: usize,
    total: Option<usize>,
    json: bool,
) -> Result<(), Error> {
    let mut client = TvClient::connect().await.map_err(map)?;
    let bars = client
        .history(symbol, resolution, count, total)
        .await
        .map_err(map)?;
    if json {
        let rows = bars
            .iter()
            .map(|bar| {
                json!({
                    "t": bar.time,
                    "o": bar.open,
                    "h": bar.high,
                    "l": bar.low,
                    "c": bar.close,
                    "v": bar.volume,
                })
            })
            .collect::<Vec<_>>();
        println!("{}", serde_json::to_string_pretty(&rows).unwrap());
        return Ok(());
    }
    println!(
        "{} {} bars ({resolution})",
        bars.len(),
        symbol.to_ascii_uppercase()
    );
    println!(
        "{:<20} {:>12} {:>12} {:>12} {:>12} {:>14}",
        "time", "open", "high", "low", "close", "volume"
    );
    for bar in &bars {
        println!(
            "{:<20} {:>12} {:>12} {:>12} {:>12} {:>14}",
            bar.time.format("%Y-%m-%d %H:%M"),
            money(bar.open),
            money(bar.high),
            money(bar.low),
            money(bar.close),
            bar.volume
        );
    }
    Ok(())
}

pub async fn quote(symbols: &[String], json: bool) -> Result<(), Error> {
    let mut client = TvClient::connect().await.map_err(map)?;
    let quotes = client.quotes(symbols).await.map_err(map)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&quotes).unwrap());
        return Ok(());
    }
    println!(
        "{:<22} {:>12} {:>10} {:>9} {:>16}",
        "symbol", "last", "change", "change%", "update"
    );
    for quote in &quotes {
        println!(
            "{:<22} {:>12} {:>10} {:>9} {:>16}",
            quote.symbol,
            quote.last.map(money).unwrap_or_else(|| "-".to_string()),
            quote
                .change
                .map(|value| format!("{value:+.2}"))
                .unwrap_or_else(|| "-".to_string()),
            quote
                .change_percent
                .map(|value| format!("{value:+.2}%"))
                .unwrap_or_else(|| "-".to_string()),
            quote.update_mode.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}

pub async fn search(text: &str, limit: usize, json: bool) -> Result<(), Error> {
    let hits = alpa_tradingview::search(text, limit).await.map_err(map)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&hits).unwrap());
        return Ok(());
    }
    for hit in &hits {
        println!(
            "{:<22} {:<10} {}",
            hit.symbol,
            hit.kind,
            if hit.description.is_empty() {
                &hit.name
            } else {
                &hit.description
            }
        );
    }
    Ok(())
}

pub async fn stream(
    symbol: &str,
    resolution: &str,
    seconds: u64,
    quotes: &[String],
    json: bool,
) -> Result<(), Error> {
    use alpa_tradingview::{TvStream, TvStreamEvent};
    use std::time::Duration;

    let mut stream = TvStream::connect().await.map_err(map)?;
    stream
        .subscribe_bars(symbol, resolution, 30)
        .await
        .map_err(map)?;
    if !quotes.is_empty() {
        stream.subscribe_quotes(quotes).await.map_err(map)?;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds.max(1));
    while tokio::time::Instant::now() < deadline {
        match stream.next_event(Duration::from_millis(500)).await {
            Ok(TvStreamEvent::Bars(bars)) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string(&json!({
                            "event": "bars",
                            "symbol": symbol,
                            "bars": bars.iter().map(bar_json).collect::<Vec<_>>(),
                        }))
                        .unwrap()
                    );
                } else {
                    println!("{} initial bars ({resolution})", bars.len());
                }
            }
            Ok(TvStreamEvent::BarUpdate(bars)) => {
                if json {
                    for bar in &bars {
                        println!(
                            "{}",
                            serde_json::to_string(&json!({
                                "event": "bar",
                                "symbol": symbol,
                                "bar": bar_json(bar),
                            }))
                            .unwrap()
                        );
                    }
                } else {
                    for bar in &bars {
                        println!(
                            "bar {} {} close={} vol={}",
                            bar.time.format("%Y-%m-%d %H:%M"),
                            symbol,
                            money(bar.close),
                            bar.volume
                        );
                    }
                }
            }
            Ok(TvStreamEvent::Quote(quote)) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string(&json!({
                            "event": "quote",
                            "quote": quote,
                        }))
                        .unwrap()
                    );
                } else {
                    println!(
                        "quote {} last={} chg={} mode={}",
                        quote.symbol,
                        quote.last.map(money).unwrap_or_else(|| "-".to_string()),
                        quote
                            .change_percent
                            .map(|value| format!("{value:+.2}%"))
                            .unwrap_or_else(|| "-".to_string()),
                        quote.update_mode.as_deref().unwrap_or("-")
                    );
                }
            }
            Err(TvError::Timeout(_)) => {}
            Err(error) => return Err(map(error)),
        }
    }
    Ok(())
}

fn bar_json(bar: &alpa_domain::Bar) -> serde_json::Value {
    json!({
        "t": bar.time,
        "o": bar.open,
        "h": bar.high,
        "l": bar.low,
        "c": bar.close,
        "v": bar.volume,
    })
}

fn money(value: Decimal) -> String {
    format!("{value:.4}")
}
