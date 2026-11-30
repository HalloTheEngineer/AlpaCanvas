//! Live market-data stream command.

use alpa_client::{Auth, Error, MarketStream, MarketSubscriptions, ResolveOptions, StreamEvent};
use alpa_domain::{Feed, Market};
use chrono::Utc;
use std::time::Duration;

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
