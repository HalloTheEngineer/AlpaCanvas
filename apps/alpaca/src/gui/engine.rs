//! Background data engine for the desktop shell.
//!
//! Runs a tokio runtime on its own thread, owns the Alpaca client, and pushes
//! immutable updates to the GTK main thread over an async channel.

use alpa_client::{
    AlpacaClient, Auth, BarsQuery, Error, MarketStream, MarketSubscriptions, ResolveOptions,
    StreamEvent,
};
use alpa_domain::{
    Account, Bar, Clock, Feed, Order, OrderStatusFilter, Position, Symbol, Timeframe,
};
use async_channel::{Receiver, Sender};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use std::time::Duration;

pub const DEFAULT_SYMBOL: &str = "SPY";
pub const DEFAULT_TIMEFRAME: Timeframe = Timeframe::Day1;
const REFRESH_SECS: u64 = 20;

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub account: Option<Account>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub clock: Option<Clock>,
}

#[derive(Debug, Clone)]
pub enum Update {
    Session {
        mode: String,
        source: String,
        live: bool,
        warnings: Vec<String>,
    },
    Loading {
        symbol: String,
        timeframe: Timeframe,
    },
    Bars {
        symbol: String,
        timeframe: Timeframe,
        bars: Vec<Bar>,
        at: DateTime<Utc>,
    },
    Snapshot(Box<Snapshot>),
    Trade {
        symbol: String,
        price: Decimal,
        time: DateTime<Utc>,
    },
    LiveBar {
        symbol: String,
        bar: Bar,
    },
    WatchQuote {
        symbol: String,
        price: Option<Decimal>,
        change_pct: Option<Decimal>,
    },
    StreamStatus(StreamState),
    Error(String),
    AuthError {
        message: String,
        hint: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum Command {
    Select {
        symbol: String,
        timeframe: Timeframe,
    },
    Refresh,
    SetWatchlist {
        symbols: Vec<String>,
    },
    Retry,
    Reauthenticate,
    Stop,
}

#[derive(Debug, Clone)]
pub enum StreamState {
    Connecting,
    Live,
    RestOnly,
    Reconnecting { attempt: u32, delay_ms: u64 },
    Offline(String),
}

enum Outcome {
    Retry,
    Stop,
}

#[derive(PartialEq, Eq)]
enum Step {
    Continue,
    Retry,
}

/// Start the engine thread. The returned receiver is consumed on the GTK main
/// thread with `glib::spawn_future_local`.
pub fn spawn(options: ResolveOptions) -> (Receiver<Update>, Sender<Command>) {
    let (update_tx, update_rx) = async_channel::unbounded();
    let (command_tx, command_rx) = async_channel::unbounded();

    std::thread::Builder::new()
        .name("alpa-engine".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = update_tx.send_blocking(Update::Error(format!(
                        "could not start the async runtime: {error}"
                    )));
                    return;
                }
            };
            runtime.block_on(run(options, update_tx, command_rx));
        })
        .expect("failed to spawn the engine thread");

    (update_rx, command_tx)
}

async fn run(options: ResolveOptions, updates: Sender<Update>, commands: Receiver<Command>) {
    'session: loop {
        let auth = match Auth::resolve(&options) {
            Ok(auth) => auth,
            Err(error) => {
                send_auth(&updates, &error).await;
                if !wait_for_retry(&commands).await {
                    return;
                }
                continue 'session;
            }
        };

        let mut warnings = auth.warnings.clone();
        if !auth.can_stream() {
            warnings.push(
                "OAuth profiles refresh via REST every 20 seconds; add API keys for live trades."
                    .to_string(),
            );
        }
        let _ = updates
            .send(Update::Session {
                mode: auth.mode_label().to_string(),
                source: auth.describe_source_short(),
                live: auth.live,
                warnings,
            })
            .await;

        let client = match AlpacaClient::new(auth) {
            Ok(client) => client,
            Err(error) => {
                let _ = updates
                    .send(Update::Error(format!(
                        "could not build the HTTP client: {error}"
                    )))
                    .await;
                if !wait_for_retry(&commands).await {
                    return;
                }
                continue 'session;
            }
        };

        match session(&client, &updates, &commands).await {
            Outcome::Retry => continue 'session,
            Outcome::Stop => return,
        }
    }
}

async fn session(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    commands: &Receiver<Command>,
) -> Outcome {
    let mut symbol = DEFAULT_SYMBOL.to_string();
    let mut timeframe = DEFAULT_TIMEFRAME;
    let mut watchlist: Vec<String> = Vec::new();

    let _ = updates
        .send(Update::Loading {
            symbol: symbol.clone(),
            timeframe,
        })
        .await;
    if refresh(client, updates, &symbol, timeframe).await == Step::Retry {
        return Outcome::Retry;
    }

    let mut stream = if client.auth().can_stream() {
        Some(start_stream(client.auth().clone(), &symbol, updates))
    } else {
        let _ = updates
            .send(Update::StreamStatus(StreamState::RestOnly))
            .await;
        None
    };

    let mut ticker = tokio::time::interval(Duration::from_secs(REFRESH_SECS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;

    let mut quote_ticker = tokio::time::interval(Duration::from_secs(60));
    quote_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    quote_ticker.tick().await;

    loop {
        tokio::select! {
            _ = quote_ticker.tick() => {
                refresh_quotes(client, updates, &watchlist).await;
            }
            _ = ticker.tick() => {
                if stream
                    .as_ref()
                    .is_some_and(|handle| handle.is_finished())
                {
                    stream = Some(start_stream(client.auth().clone(), &symbol, updates));
                }
                if refresh(client, updates, &symbol, timeframe).await == Step::Retry {
                    return Outcome::Retry;
                }
            }
            command = commands.recv() => {
                match command {
                    Ok(Command::Select { symbol: next_symbol, timeframe: next_timeframe }) => {
                        if next_symbol != symbol {
                            if let Some(handle) = stream.as_ref() {
                                handle.abort();
                            }
                            stream = if client.auth().can_stream() {
                                Some(start_stream(client.auth().clone(), &next_symbol, updates))
                            } else {
                                None
                            };
                        }
                        symbol = next_symbol;
                        timeframe = next_timeframe;
                        let _ = updates.send(Update::Loading {
                            symbol: symbol.clone(),
                            timeframe,
                        }).await;
                        if refresh(client, updates, &symbol, timeframe).await == Step::Retry {
                            return Outcome::Retry;
                        }
                    }
                    Ok(Command::Refresh) => {
                        if refresh(client, updates, &symbol, timeframe).await == Step::Retry {
                            return Outcome::Retry;
                        }
                    }
                    Ok(Command::SetWatchlist { symbols }) => {
                        watchlist = symbols
                            .into_iter()
                            .map(|value| value.trim().to_ascii_uppercase())
                            .filter(|value| !value.is_empty())
                            .collect();
                        watchlist.sort();
                        watchlist.dedup();
                        refresh_quotes(client, updates, &watchlist).await;
                    }
                    Ok(Command::Retry) => {}
                    Ok(Command::Reauthenticate) => return Outcome::Retry,
                    Ok(Command::Stop) | Err(_) => return Outcome::Stop,
                }
            }
        }
    }
}

async fn refresh_quotes(client: &AlpacaClient, updates: &Sender<Update>, symbols: &[String]) {
    for symbol in symbols {
        let query = BarsQuery::recent(Timeframe::Day1, 2, Feed::Iex);
        match client.bars(&Symbol::new(symbol), &query).await {
            Ok(bars) => {
                let price = bars.last().map(|bar| bar.close);
                let change_pct = if bars.len() >= 2 {
                    let last = bars[bars.len() - 1].close;
                    let previous = bars[bars.len() - 2].close;
                    if previous.is_zero() {
                        None
                    } else {
                        Some((last - previous) / previous * Decimal::from(100))
                    }
                } else {
                    None
                };
                if price.is_some() {
                    let _ = updates
                        .send(Update::WatchQuote {
                            symbol: symbol.clone(),
                            price,
                            change_pct,
                        })
                        .await;
                }
            }
            Err(error) => tracing::debug!(%symbol, %error, "watchlist quote failed"),
        }
    }
}

async fn refresh(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    symbol: &str,
    timeframe: Timeframe,
) -> Step {
    match load_bars(client, symbol, timeframe).await {
        Ok(bars) => {
            let _ = updates
                .send(Update::Bars {
                    symbol: symbol.to_string(),
                    timeframe,
                    bars,
                    at: Utc::now(),
                })
                .await;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => {
            let _ = updates
                .send(Update::Error(format!("{symbol} bars: {error}")))
                .await;
        }
    }

    match client.account().await {
        Ok(account) => {
            let positions = client.positions().await.unwrap_or_default();
            let orders = client
                .orders(OrderStatusFilter::Open)
                .await
                .unwrap_or_default();
            let clock = client.clock().await.ok();
            let _ = updates
                .send(Update::Snapshot(Box::new(Snapshot {
                    account: Some(account),
                    positions,
                    orders,
                    clock,
                })))
                .await;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => {
            let _ = updates
                .send(Update::Error(format!("account: {error}")))
                .await;
        }
    }

    Step::Continue
}

async fn load_bars(
    client: &AlpacaClient,
    symbol: &str,
    timeframe: Timeframe,
) -> Result<Vec<Bar>, Error> {
    let limit = match timeframe {
        Timeframe::Day1 | Timeframe::Week1 | Timeframe::Month1 => 260,
        _ => 300,
    };
    let query = BarsQuery::recent(timeframe, limit, Feed::Iex);
    client.bars(&Symbol::new(symbol), &query).await
}

async fn send_auth(updates: &Sender<Update>, error: &Error) {
    let _ = updates
        .send(Update::AuthError {
            message: error.to_string(),
            hint: error.hint().map(str::to_string),
        })
        .await;
}

async fn wait_for_retry(commands: &Receiver<Command>) -> bool {
    loop {
        match commands.recv().await {
            Ok(Command::Retry) | Ok(Command::Reauthenticate) => return true,
            Ok(Command::Stop) | Err(_) => return false,
            _ => {}
        }
    }
}

struct StreamHandle {
    stream_task: tokio::task::JoinHandle<()>,
    forward_task: tokio::task::JoinHandle<()>,
}

impl StreamHandle {
    fn abort(&self) {
        self.stream_task.abort();
        self.forward_task.abort();
    }

    fn is_finished(&self) -> bool {
        self.stream_task.is_finished() || self.forward_task.is_finished()
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.abort();
    }
}

fn start_stream(auth: Auth, symbol: &str, updates: &Sender<Update>) -> StreamHandle {
    tracing::debug!(url = %auth.market_data_ws_url(Feed::Iex), %symbol, "starting market stream");
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let subscriptions = MarketSubscriptions {
        trades: vec![symbol.to_string()],
        bars: vec![symbol.to_string()],
        quotes: Vec::new(),
    };
    let stream = MarketStream::new(auth).with_feed(Feed::Iex);
    let stream_task = tokio::spawn(async move {
        let _ = stream.run(subscriptions, tx).await;
    });

    let updates_for_forward = updates.clone();
    let forward_symbol = symbol.to_string();
    let forward_task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            forward_event(event, &updates_for_forward, &forward_symbol).await;
        }
    });

    let _ = updates.try_send(Update::StreamStatus(StreamState::Connecting));
    StreamHandle {
        stream_task,
        forward_task,
    }
}

async fn forward_event(event: StreamEvent, updates: &Sender<Update>, symbol: &str) {
    match event {
        StreamEvent::Connected | StreamEvent::Authenticated => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Connecting));
        }
        StreamEvent::Subscription { .. } => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Live));
        }
        StreamEvent::Trade {
            symbol: trade_symbol,
            price,
            time,
            ..
        } if trade_symbol == symbol => {
            let _ = updates.try_send(Update::Trade {
                symbol: trade_symbol,
                price,
                time: time.unwrap_or_else(Utc::now),
            });
        }
        StreamEvent::Bar {
            symbol: bar_symbol,
            bar,
        } if bar_symbol == symbol => {
            let bar = Bar {
                time: bar.time.unwrap_or_else(Utc::now),
                open: bar.open,
                high: bar.high,
                low: bar.low,
                close: bar.close,
                volume: bar.volume,
                trade_count: None,
                vwap: None,
            };
            let _ = updates.try_send(Update::LiveBar {
                symbol: bar_symbol,
                bar,
            });
        }
        StreamEvent::Reconnecting { attempt, delay_ms } => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Reconnecting {
                attempt,
                delay_ms,
            }));
        }
        StreamEvent::Error(message) => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Offline(message)));
        }
        _ => {}
    }
}
