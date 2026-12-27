//! Market-data stream lifecycle and subscription management.

use super::types::{StreamState, Update};
use alpa_client::{Auth, MarketStream, MarketSubscriptions, NetworkTap, StreamEvent};
use alpa_domain::{Bar, Feed, Market};
use async_channel::Sender;
use chrono::Utc;

struct StreamHandle {
    stream_task: tokio::task::JoinHandle<()>,
    forward_task: tokio::task::JoinHandle<()>,
}

impl StreamHandle {
    pub(super) fn abort(&self) {
        self.stream_task.abort();
        self.forward_task.abort();
    }

    pub(super) fn is_finished(&self) -> bool {
        self.stream_task.is_finished() || self.forward_task.is_finished()
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.abort();
    }
}

const MAX_STREAM_SYMBOLS: usize = 30;

#[derive(Default)]
pub(super) struct StreamSet {
    handles: Vec<StreamHandle>,
    network: NetworkTap,
}

impl StreamSet {
    pub(super) fn set_network(&mut self, network: NetworkTap) {
        self.network = network;
    }

    pub(super) fn abort(&mut self) {
        for handle in self.handles.drain(..) {
            handle.abort();
        }
    }

    pub(super) fn is_finished(&self) -> bool {
        self.handles.iter().any(StreamHandle::is_finished)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn restart(
        &mut self,
        auth: &Auth,
        selected: &str,
        selected_ok: bool,
        watchlist: &[String],
        positions: &[String],
        feed: Feed,
        updates: &Sender<Update>,
    ) {
        self.abort();
        for market in [Market::Equity, Market::Crypto] {
            let mut trades = Vec::new();
            let mut bars = Vec::new();
            if selected_ok && Market::from_symbol(selected) == market {
                trades.push(selected.to_string());
                bars.push(selected.to_string());
            }
            // Alpaca counts trade and bar subscriptions together. Keep room
            // for the selected bar feed even with a full watchlist.
            let trade_limit = MAX_STREAM_SYMBOLS.saturating_sub(bars.len());
            for symbol in positions {
                if Market::from_symbol(symbol) == market {
                    push_unique(&mut trades, symbol, trade_limit);
                }
            }
            for symbol in watchlist {
                if !selected_ok && symbol.eq_ignore_ascii_case(selected) {
                    continue;
                }
                if Market::from_symbol(symbol) == market {
                    push_unique(&mut trades, symbol, trade_limit);
                }
            }
            if trades.is_empty() {
                continue;
            }
            self.handles.push(start_stream(
                auth.clone(),
                self.network.clone(),
                market,
                trades,
                bars,
                feed,
                updates,
            ));
        }
    }
}

pub(super) fn push_unique(list: &mut Vec<String>, symbol: &str, limit: usize) {
    if list.len() >= limit {
        return;
    }
    if list
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(symbol))
    {
        return;
    }
    list.push(symbol.to_string());
}

pub(super) fn any_crypto(symbol: &str, watchlist: &[String]) -> bool {
    Market::from_symbol(symbol).is_crypto()
        || watchlist
            .iter()
            .any(|next| Market::from_symbol(next).is_crypto())
}

fn start_stream(
    auth: Auth,
    network: NetworkTap,
    market: Market,
    trades: Vec<String>,
    bars: Vec<String>,
    feed: Feed,
    updates: &Sender<Update>,
) -> StreamHandle {
    let url = auth.market_data_ws_url_for(market, feed);
    tracing::debug!(%url, ?market, "starting market stream");
    let forward_symbol = bars.first().cloned().unwrap_or_default();
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let subscriptions = MarketSubscriptions {
        trades,
        bars,
        quotes: Vec::new(),
    };
    let stream = MarketStream::new(auth)
        .with_network(network)
        .with_market(market)
        .with_feed(feed);
    let stream_task = tokio::spawn(async move {
        let _ = stream.run(subscriptions, tx).await;
    });

    let updates_for_forward = updates.clone();
    let forward_task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            forward_event(event, &updates_for_forward, &forward_symbol, market).await;
        }
    });

    let _ = updates.try_send(Update::StreamStatus {
        market,
        state: StreamState::Connecting,
    });
    StreamHandle {
        stream_task,
        forward_task,
    }
}

async fn forward_event(event: StreamEvent, updates: &Sender<Update>, symbol: &str, market: Market) {
    match event {
        StreamEvent::Connected | StreamEvent::Authenticated => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Connecting,
            });
        }
        StreamEvent::Subscription { .. } => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Live,
            });
        }
        StreamEvent::Trade {
            symbol: trade_symbol,
            price,
            time,
            ..
        } => {
            let _ = updates.try_send(Update::WatchPrice {
                symbol: trade_symbol.clone(),
                price,
                trade_at: time,
            });
            if trade_symbol == symbol {
                let _ = updates.try_send(Update::Trade {
                    symbol: trade_symbol,
                    price,
                    time: time.unwrap_or_else(Utc::now),
                });
            }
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
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Reconnecting { attempt, delay_ms },
            });
        }
        StreamEvent::Error(message) => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Offline(message),
            });
        }
        _ => {}
    }
}
