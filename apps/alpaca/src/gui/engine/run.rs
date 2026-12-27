//! Engine thread entry point and session restart loop.

use super::helpers::{send_auth, wait_for_retry};
use super::session::session;
use super::types::{ChartSelection, Command, Outcome, Update};
use alpa_client::{AlpacaClient, AssetCache, Auth, NetworkTap, ResolveOptions};
use alpa_domain::Feed;
use async_channel::{Receiver, Sender};

#[allow(clippy::too_many_arguments)]
pub(super) async fn run(
    options: ResolveOptions,
    updates: Sender<Update>,
    commands: Receiver<Command>,
    mut selection: ChartSelection,
    selection_changes: tokio::sync::watch::Receiver<u64>,
    initial_feed: Feed,
    initial_market_data: crate::gui::state::MarketDataSource,
    initial_refresh_secs: u64,
    initial_account_refresh_secs: u64,
    initial_quote_refresh_secs: u64,
    initial_chart_extended: bool,
    initial_news: crate::gui::news::NewsPrefs,
    network: NetworkTap,
) {
    let mut watchlist: Vec<String> = Vec::new();
    let asset_cache = AssetCache::discover();
    if let Some(cached) = asset_cache.load() {
        let _ = updates.send(Update::Assets(cached.assets)).await;
    }
    'session: loop {
        let auth = match Auth::resolve(&options) {
            Ok(auth) => auth,
            Err(error) => {
                send_auth(&updates, &error).await;
                if !wait_for_retry(&commands, &mut selection).await {
                    return;
                }
                continue 'session;
            }
        };

        let mut warnings = auth.warnings.clone();
        if !auth.can_stream() {
            warnings
                .push("OAuth profiles use REST polling; add API keys for live trades.".to_string());
        }
        let _ = updates
            .send(Update::Session {
                mode: auth.mode_label().to_string(),
                source: auth.describe_source_short(),
                live: auth.live,
                warnings,
            })
            .await;

        let client = match AlpacaClient::with_network(auth, network.clone()) {
            Ok(client) => client,
            Err(error) => {
                let _ = updates
                    .send(Update::Error(format!(
                        "could not build the HTTP client: {error}"
                    )))
                    .await;
                if !wait_for_retry(&commands, &mut selection).await {
                    return;
                }
                continue 'session;
            }
        };

        match session(
            &client,
            &options,
            &updates,
            &commands,
            &mut watchlist,
            &mut selection,
            &selection_changes,
            initial_feed,
            initial_market_data,
            initial_refresh_secs,
            initial_account_refresh_secs,
            initial_quote_refresh_secs,
            initial_chart_extended,
            initial_news.clone(),
            &network,
        )
        .await
        {
            Outcome::Retry => continue 'session,
            Outcome::Stop => return,
        }
    }
}
