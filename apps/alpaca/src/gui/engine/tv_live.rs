//! Live TradingView bars and quotes for the engine.
//!
//! One persistent socket serves both the selected chart and the watchlist.
//! The task reconnects with backoff and resubscribes to the last requested
//! chart and quote set. Alpaca streams still own positions and account data.

use super::tv::{bar_count, tv_symbol};
use super::types::Update;
use alpa_client::{NetworkSource, NetworkTap};
use alpa_domain::Timeframe;
use alpa_tradingview::{
    resolution_for, Session, TvError, TvStream, TvStreamEvent, DATA_URL, GUEST_TOKEN,
};
use async_channel::Sender;
use std::time::Duration;
use tokio::sync::mpsc;

const EVENT_TIMEOUT: Duration = Duration::from_secs(1);
const RECONNECT_MIN_MS: u64 = 2_000;
const RECONNECT_MAX_MS: u64 = 30_000;

pub(super) enum TvCommand {
    Chart(TvChartRequest),
    Quotes(Vec<String>),
    Stop,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct TvChartRequest {
    pub symbol: String,
    pub timeframe: Timeframe,
    pub extended: bool,
}

/// Owns the live TradingView task and its subscription state.
#[derive(Default)]
pub(super) struct TvLiveSet {
    command: Option<mpsc::Sender<TvCommand>>,
    task: Option<tokio::task::JoinHandle<()>>,
    network: NetworkTap,
    chart: Option<TvChartRequest>,
    quotes: Vec<String>,
    session: Option<Session>,
}

impl TvLiveSet {
    pub(super) fn new(session: Option<Session>) -> Self {
        Self {
            command: None,
            task: None,
            network: NetworkTap::default(),
            chart: None,
            quotes: Vec::new(),
            session,
        }
    }

    pub(super) fn set_network(&mut self, network: NetworkTap) {
        self.network = network;
    }

    pub(super) fn set_session(&mut self, session: Option<Session>) {
        self.session = session;
    }

    /// Start, update, or stop the live task to match the current selection.
    pub(super) fn apply(
        &mut self,
        updates: &Sender<Update>,
        chart: Option<TvChartRequest>,
        quotes: &[String],
        active: bool,
    ) {
        if !active {
            self.stop();
            return;
        }
        if self.task.as_ref().is_none_or(|task| task.is_finished()) {
            self.start(updates, chart, quotes);
            return;
        }
        self.sync(chart, quotes);
    }

    pub(super) fn stop(&mut self) {
        if let Some(command) = &self.command {
            let _ = command.try_send(TvCommand::Stop);
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.command = None;
        self.chart = None;
        self.quotes.clear();
    }

    fn start(
        &mut self,
        updates: &Sender<Update>,
        chart: Option<TvChartRequest>,
        quotes: &[String],
    ) {
        let (command_tx, command_rx) = mpsc::channel(16);
        let updates = updates.clone();
        let network = self.network.clone();
        let initial_chart = chart.clone();
        let initial_quotes = quotes.to_vec();
        let session = self.session.clone();
        self.chart = chart;
        self.quotes = quotes.to_vec();
        self.command = Some(command_tx);
        self.task = Some(tokio::spawn(run(
            updates,
            command_rx,
            initial_chart,
            initial_quotes,
            session,
            network,
        )));
    }

    fn sync(&mut self, chart: Option<TvChartRequest>, quotes: &[String]) {
        let Some(command) = &self.command else {
            return;
        };
        if self.chart != chart {
            if let Some(request) = &chart {
                let _ = command.try_send(TvCommand::Chart(request.clone()));
            }
            self.chart = chart;
        }
        if self.quotes != quotes {
            let _ = command.try_send(TvCommand::Quotes(quotes.to_vec()));
            self.quotes = quotes.to_vec();
        }
    }
}

impl Drop for TvLiveSet {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Watchlist plus the selected symbol, deduplicated case-insensitively.
pub(super) fn quote_symbols(selected: &str, watchlist: &[String]) -> Vec<String> {
    let mut symbols = watchlist.to_vec();
    if !symbols
        .iter()
        .any(|symbol| symbol.eq_ignore_ascii_case(selected))
    {
        symbols.push(selected.to_string());
    }
    symbols
}

async fn run(
    updates: Sender<Update>,
    mut commands: mpsc::Receiver<TvCommand>,
    mut chart: Option<TvChartRequest>,
    mut quotes: Vec<String>,
    mut session: Option<Session>,
    network: NetworkTap,
) {
    let mut attempt = 0u32;
    let mut force_refresh = false;
    loop {
        let mut token = GUEST_TOKEN.to_string();
        let mut drop_session = false;
        if let Some(current) = session.as_mut() {
            if force_refresh || current.needs_refresh(chrono::Utc::now().timestamp()) {
                match current.refresh().await {
                    Ok(()) => force_refresh = false,
                    Err(TvError::Auth(_)) => drop_session = true,
                    Err(error) => {
                        tracing::debug!(%error, "TradingView session refresh failed");
                    }
                }
            }
            if !drop_session {
                token = current.token().to_string();
            }
        }
        if drop_session {
            tracing::warn!("TradingView session expired; streaming as guest");
            session = None;
            force_refresh = false;
        }
        network.ws_connect_for(
            NetworkSource::TradingViewSocket,
            "tradingview",
            "guest",
            DATA_URL,
        );
        match TvStream::connect_with(&token).await {
            Ok(mut stream) => {
                attempt = 0;
                let session = stream.session();
                tracing::info!(
                    session = %session.session_id,
                    release = ?session.release,
                    "TradingView stream connected"
                );
                if !subscribe(&mut stream, &chart, &quotes, &network).await {
                    // Back off before retrying an invalid symbol or rejected series.
                    force_refresh = true;
                    attempt = attempt.saturating_add(1);
                    tokio::time::sleep(backoff(attempt)).await;
                    continue;
                }
                loop {
                    tokio::select! {
                        command = commands.recv() => {
                            match command {
                                Some(TvCommand::Chart(request)) => {
                                    chart = Some(request.clone());
                                    if !subscribe_chart(&mut stream, &request, &network).await {
                                        force_refresh = true;
                                        break;
                                    }
                                }
                                Some(TvCommand::Quotes(symbols)) => {
                                    quotes = symbols;
                                    if !subscribe_quotes(&mut stream, &quotes, &network).await {
                                        force_refresh = true;
                                        break;
                                    }
                                }
                                Some(TvCommand::Stop) | None => return,
                            }
                        }
                        event = stream.next_event(EVENT_TIMEOUT) => {
                            match event {
                                Ok(TvStreamEvent::Bars(bars)) => {
                                    if let Some(request) = &chart {
                                        network.ws_receive_for(
                                            NetworkSource::TradingViewSocket,
                                            "bars",
                                            Some(&request.symbol),
                                            &format!("{} bars", bars.len()),
                                        );
                                        let _ = updates
                                            .send(Update::Bars {
                                                symbol: request.symbol.clone(),
                                                timeframe: request.timeframe,
                                                bars,
                                                at: chrono::Utc::now(),
                                                cached: false,
                                                fallback: false,
                                                listing: None,
                                            })
                                            .await;
                                    }
                                }
                                Ok(TvStreamEvent::BarUpdate(bars)) => {
                                    if let Some(request) = &chart {
                                        for bar in bars {
                                            let _ = updates
                                                .send(Update::TvBar {
                                                    symbol: request.symbol.clone(),
                                                    bar,
                                                })
                                                .await;
                                        }
                                    }
                                }
                                Ok(TvStreamEvent::Quote(quote)) => {
                                    if let Some(symbol) = match_requested(&quote.symbol, &quotes) {
                                        let _ = updates
                                            .send(Update::WatchQuote {
                                                source: crate::gui::state::MarketDataSource::TradingView,
                                                symbol,
                                                price: quote.last,
                                                extended: quote.extended,
                                                trade_at: quote.time,
                                                extended_trade_at: quote.extended_time,
                                                last_close: quote.regular_close,
                                                prior_close: quote.previous_close,
                                                last_close_date: None,
                                                direct_change: quote.change_percent,
                                            })
                                            .await;
                                        network.ws_receive_for(
                                            NetworkSource::TradingViewSocket,
                                            "quote",
                                            Some(&quote.symbol),
                                            "quote update",
                                        );
                                    }
                                }
                                Err(TvError::Timeout(_)) => {}
                                Err(error) => {
                                    tracing::debug!(%error, "TradingView stream ended");
                                    if matches!(&error, TvError::Auth(_)) {
                                        force_refresh = true;
                                    }
                                    network.ws_error_for(
                                        NetworkSource::TradingViewSocket,
                                        "tradingview/guest",
                                        &error.to_string(),
                                    );
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            Err(error) => {
                tracing::debug!(%error, "TradingView stream connect failed");
                network.ws_error_for(
                    NetworkSource::TradingViewSocket,
                    "tradingview/guest",
                    &error.to_string(),
                );
            }
        }

        attempt = attempt.saturating_add(1);
        let delay = backoff(attempt);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            command = commands.recv() => {
                match command {
                    Some(TvCommand::Chart(request)) => {
                        chart = Some(request);
                    }
                    Some(TvCommand::Quotes(symbols)) => {
                        quotes = symbols;
                    }
                    Some(TvCommand::Stop) | None => return,
                }
            }
        }
    }
}

async fn subscribe(
    stream: &mut TvStream,
    chart: &Option<TvChartRequest>,
    quotes: &[String],
    network: &NetworkTap,
) -> bool {
    if let Some(request) = chart {
        if !subscribe_chart(stream, request, network).await {
            return false;
        }
    }
    subscribe_quotes(stream, quotes, network).await
}

async fn subscribe_chart(
    stream: &mut TvStream,
    request: &TvChartRequest,
    network: &NetworkTap,
) -> bool {
    let mapped = tv_symbol(&request.symbol);
    match stream
        .subscribe_bars(
            &mapped,
            resolution_for(request.timeframe),
            bar_count(request.timeframe),
            request.extended,
        )
        .await
    {
        Ok(()) => {
            network.ws_send_for(
                NetworkSource::TradingViewSocket,
                "subscribe_bars",
                Some(&request.symbol),
                &mapped,
            );
            true
        }
        Err(error) => {
            tracing::debug!(%error, symbol = %request.symbol, "TradingView bar subscription failed");
            network.ws_error_for(
                NetworkSource::TradingViewSocket,
                "tradingview/guest",
                &error.to_string(),
            );
            false
        }
    }
}

async fn subscribe_quotes(stream: &mut TvStream, quotes: &[String], network: &NetworkTap) -> bool {
    let mapped = quotes
        .iter()
        .map(|symbol| tv_symbol(symbol))
        .collect::<Vec<_>>();
    match stream.subscribe_quotes(&mapped).await {
        Ok(()) => {
            if !mapped.is_empty() {
                network.ws_send_for(
                    NetworkSource::TradingViewSocket,
                    "subscribe_quotes",
                    None,
                    &mapped.join(","),
                );
            }
            true
        }
        Err(error) => {
            tracing::debug!(%error, "TradingView quote subscription failed");
            network.ws_error_for(
                NetworkSource::TradingViewSocket,
                "tradingview/guest",
                &error.to_string(),
            );
            false
        }
    }
}

fn match_requested(symbol: &str, requested: &[String]) -> Option<String> {
    requested
        .iter()
        .find(|value| value.eq_ignore_ascii_case(symbol))
        .cloned()
        .or_else(|| {
            let tail = symbol_tail(symbol);
            requested
                .iter()
                .find(|value| symbol_tail(value) == tail)
                .cloned()
        })
}

fn symbol_tail(symbol: &str) -> String {
    symbol
        .rsplit(':')
        .next()
        .unwrap_or(symbol)
        .replace('/', "")
        .to_ascii_uppercase()
}

fn backoff(attempt: u32) -> Duration {
    let shift = attempt.saturating_sub(1).min(4);
    Duration::from_millis(
        RECONNECT_MIN_MS
            .saturating_mul(1u64 << shift)
            .min(RECONNECT_MAX_MS),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_quotes_by_exchange_or_tail() {
        let requested = vec!["AAPL".to_string(), "BTC/USD".to_string()];
        assert_eq!(
            match_requested("BATS:AAPL", &requested).as_deref(),
            Some("AAPL")
        );
        assert_eq!(
            match_requested("BTCUSD", &requested).as_deref(),
            Some("BTC/USD")
        );
        assert_eq!(match_requested("MSFT", &requested), None);
    }

    #[test]
    fn adds_selected_symbol_to_quotes_once() {
        let watchlist = vec!["SPY".to_string(), "AAPL".to_string()];
        assert_eq!(
            quote_symbols("AAPL", &watchlist),
            vec!["SPY".to_string(), "AAPL".to_string()]
        );
        assert_eq!(
            quote_symbols("NVDA", &watchlist),
            vec!["SPY".to_string(), "AAPL".to_string(), "NVDA".to_string()]
        );
    }

    #[test]
    fn reconnect_delay_is_capped() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(2), Duration::from_secs(4));
        assert_eq!(backoff(9), Duration::from_secs(30));
    }
}
