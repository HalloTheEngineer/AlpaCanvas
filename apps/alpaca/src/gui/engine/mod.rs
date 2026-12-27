//! Background data engine for the desktop shell.
//!
//! Runs a tokio runtime on its own thread, owns the Alpaca client, and pushes
//! immutable updates to the GTK main thread over an async channel.

mod account;
mod bars;
mod helpers;
mod history;
mod market;
mod news;
mod quotes;
mod run;
mod session;
mod streams;
mod tv;
mod tv_live;
mod types;

pub use types::{Command, Snapshot, StreamState, Update};

pub const DEFAULT_SYMBOL: &str = "SPY";
pub const DEFAULT_TIMEFRAME: Timeframe = Timeframe::Day1;

#[cfg(test)]
mod tests;

use alpa_client::{NetworkTap, ResolveOptions};
use alpa_domain::{Feed, Timeframe};
use async_channel::{Receiver, Sender};

use run::run;
pub(crate) use types::{ChartSelection, FallbackSelection};

#[allow(clippy::too_many_arguments)]
pub fn spawn(
    options: ResolveOptions,
    selection: ChartSelection,
    selection_changes: tokio::sync::watch::Receiver<u64>,
    initial_feed: Feed,
    initial_market_data: crate::gui::state::MarketDataSource,
    initial_refresh_secs: u64,
    initial_account_refresh_secs: u64,
    initial_quote_refresh_secs: u64,
    initial_chart_extended: bool,
    initial_news: crate::gui::news::NewsPrefs,
    network: NetworkTap,
) -> (Receiver<Update>, Sender<Command>) {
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
            runtime.block_on(run(
                options,
                update_tx,
                command_rx,
                selection,
                selection_changes,
                initial_feed,
                initial_market_data,
                initial_refresh_secs,
                initial_account_refresh_secs,
                initial_quote_refresh_secs,
                initial_chart_extended,
                initial_news,
                network,
            ));
        })
        .expect("failed to spawn the engine thread");

    (update_rx, command_tx)
}
