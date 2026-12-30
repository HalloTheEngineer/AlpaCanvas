//! Asynchronous, watchlist-only metric snapshots for advanced sorting.

use crate::gui::state as ui_state;
use crate::gui::watch_sort_automatic;
use crate::gui::watch_sort_ui;
use crate::gui::watchlist_rows::watchlist_union;
use crate::gui::{AppState, WatchListUi};
use alpa_client::ResolveOptions;
use alpa_domain::Feed;
use gtk4::glib;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::watch_sort_ui::WatchSortControls;
use alpa_client::{AlpacaClient, Auth, BarsCache, NetworkSource, NetworkTap};
use alpa_domain::{
    FundamentalsSource, ScreenField, ScreenQuery, ScreenRow, ScreenSort, MAX_SCREEN_LIMIT,
};
use std::time::{Duration, Instant};

const METRIC_TTL: Duration = Duration::from_secs(5 * 60);
const REFRESH_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
struct RequestKey {
    symbols: Vec<String>,
    source: ui_state::MarketDataSource,
    feed: Feed,
    fundamentals: FundamentalsSource,
}

#[derive(Clone)]
struct RequestRecord {
    key: RequestKey,
    generation: u64,
    at: Instant,
}

type RefreshCallback = Rc<dyn Fn(bool)>;

thread_local! {
    static ACTIVE: RefCell<Option<RequestRecord>> = const { RefCell::new(None) };
    static COMPLETED: RefCell<Option<RequestRecord>> = const { RefCell::new(None) };
    static REFRESH: RefCell<Option<RefreshCallback>> = const { RefCell::new(None) };
}

/// Install the periodic refresh and the callback used by Settings after a
/// provider or fundamentals key changes.
pub(crate) fn install(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    controls: &WatchSortControls,
) {
    let callback: RefreshCallback = Rc::new({
        let state = state.clone();
        let options = options.clone();
        let watches = watches.clone();
        let controls = controls.clone();
        move |force| request(&state, &options, &watches, &controls, force)
    });
    REFRESH.with(|slot| *slot.borrow_mut() = Some(callback));
    {
        let state = state.clone();
        let options = options.clone();
        let watches = watches.clone();
        let controls = controls.clone();
        glib::timeout_add_local(REFRESH_INTERVAL, move || {
            request(&state, &options, &watches, &controls, false);
            glib::ControlFlow::Continue
        });
    }
    request(state, options, watches, controls, false);
}

pub(crate) fn refresh_soon(force: bool) {
    let callback = REFRESH.with(|slot| slot.borrow().clone());
    if let Some(callback) = callback {
        callback(force);
    }
}

/// Request a fresh snapshot when the active field needs one. Repeated list
/// synchronization is cheap: identical active requests and fresh completed
/// snapshots are reused.
pub(crate) fn request(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    controls: &WatchSortControls,
    force: bool,
) {
    let (field, symbols, source, feed, fundamentals, metric_columns) = {
        let state = state.borrow();
        (
            state.watchlist.sort.field,
            watchlist_union(&state.watchlist.lists),
            state.settings.market_data,
            state.settings.feed,
            state.settings.local_fundamentals,
            state.settings.watch_columns.needs_metrics(),
        )
    };
    // A visible volume or market-cap column needs the same snapshot the
    // advanced sorts use, so the table has values without a sort being active.
    if !field.requires_metrics() && !metric_columns {
        let cancelled = {
            let mut state = state.borrow_mut();
            if state.watchlist.metrics.loading {
                state.watchlist.metrics.cancel_request();
                true
            } else {
                false
            }
        };
        if cancelled {
            ACTIVE.with(|slot| *slot.borrow_mut() = None);
        }
        controls.sync(&state.borrow());
        return;
    }

    let key = RequestKey {
        symbols,
        source,
        feed,
        fundamentals,
    };
    if key.symbols.is_empty() {
        let mut st = state.borrow_mut();
        st.watchlist.metrics.cancel_request();
        st.watchlist.metrics.rows.clear();
        st.watchlist.metrics.updated = None;
        st.watchlist.metrics.error = None;
        drop(st);
        ACTIVE.with(|slot| *slot.borrow_mut() = None);
        controls.sync(&state.borrow());
        watch_sort_ui::invalidate(watches);
        return;
    }

    let active = ACTIVE.with(|slot| slot.borrow().clone());
    if !force && active.as_ref().is_some_and(|record| record.key == key) {
        return;
    }
    let completed = COMPLETED.with(|slot| slot.borrow().clone());
    if !force
        && completed
            .as_ref()
            .is_some_and(|record| record.key == key && record.at.elapsed() < METRIC_TTL)
    {
        return;
    }

    let previous_key = active
        .as_ref()
        .map(|record| record.key.clone())
        .or_else(|| completed.as_ref().map(|record| record.key.clone()));
    let generation = {
        let mut state = state.borrow_mut();
        if previous_key.as_ref() != Some(&key) {
            state.watchlist.metrics.rows.clear();
            state.watchlist.metrics.updated = None;
        }
        state.watchlist.metrics.begin_request()
    };
    ACTIVE.with(|slot| {
        *slot.borrow_mut() = Some(RequestRecord {
            key: key.clone(),
            generation,
            at: Instant::now(),
        })
    });
    controls.sync(&state.borrow());
    watch_sort_automatic::invalidate(state, watches);

    let network = state.borrow().core.network.clone();
    let options = options.clone();
    let completed_key = key.clone();
    let (tx, rx) = async_channel::bounded(1);
    let worker = std::thread::Builder::new()
        .name("alpa-watch-metrics".into())
        .spawn(move || {
            let outcome =
                crate::runtime::block_on(fetch_metrics(key, options, NetworkTap::new(&network)));
            let _ = tx.send_blocking(outcome);
        });
    if let Err(error) = worker {
        let mut st = state.borrow_mut();
        st.watchlist.metrics.complete_request(
            generation,
            Err(format!("metric worker unavailable: {error}")),
            None,
        );
        drop(st);
        ACTIVE.with(|slot| *slot.borrow_mut() = None);
        controls.sync(&state.borrow());
        return;
    }

    let state = state.clone();
    let watches = watches.clone();
    let controls = controls.clone();
    glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("metric worker stopped before returning data".to_string()));
        let applied = {
            let mut state = state.borrow_mut();
            match outcome {
                Ok((rows, notice)) => {
                    state
                        .watchlist
                        .metrics
                        .complete_request(generation, Ok(rows), notice)
                }
                Err(error) => {
                    state
                        .watchlist
                        .metrics
                        .complete_request(generation, Err(error), None)
                }
            }
        };
        if !applied {
            return;
        }
        ACTIVE.with(|slot| {
            let matches = slot
                .borrow()
                .as_ref()
                .is_some_and(|record| record.generation == generation);
            if matches {
                *slot.borrow_mut() = None;
            }
        });
        let completed = RequestRecord {
            key: completed_key,
            generation,
            at: Instant::now(),
        };
        COMPLETED.with(|slot| *slot.borrow_mut() = Some(completed));
        controls.sync(&state.borrow());
        // Refresh the metric columns from the snapshot that just landed.
        crate::gui::watch_columns_values::metrics_changed();
        watch_sort_automatic::invalidate(&state, &watches);
    });
}

async fn fetch_metrics(
    key: RequestKey,
    options: ResolveOptions,
    tap: NetworkTap,
) -> Result<(Vec<ScreenRow>, Option<String>), String> {
    match key.source {
        ui_state::MarketDataSource::Alpaca => {
            let auth = Auth::resolve(&options).map_err(|error| {
                let mut message = error.to_string();
                if let Some(hint) = error.hint() {
                    message.push_str(" — ");
                    message.push_str(hint);
                }
                message
            })?;
            let client =
                AlpacaClient::with_network(auth, tap).map_err(|error| error.to_string())?;
            fetch_local(&client, &key, &options).await
        }
        ui_state::MarketDataSource::TradingView => {
            let started = Instant::now();
            tap.http_request(
                NetworkSource::TradingViewHttp,
                "POST",
                alpa_tradingview::heatmap::HEATMAP_URL,
                1,
            );
            match alpa_tradingview::metrics_for(&key.symbols).await {
                Ok(response) => {
                    tap.http_response_meta(
                        NetworkSource::TradingViewHttp,
                        "POST",
                        &response.url,
                        response.status,
                        response
                            .elapsed_ms
                            .max(started.elapsed().as_millis() as u64),
                        response.bytes,
                        1,
                        Some(format!("{} watchlist metrics", response.result.rows.len())),
                        false,
                    );
                    Ok((response.result.rows, None))
                }
                Err(error) => {
                    tap.http_error(
                        NetworkSource::TradingViewHttp,
                        "POST",
                        alpa_tradingview::heatmap::HEATMAP_URL,
                        1,
                        started.elapsed().as_millis() as u64,
                        &error.to_string(),
                    );
                    Err(error.to_string())
                }
            }
        }
    }
}

async fn fetch_local(
    client: &AlpacaClient,
    key: &RequestKey,
    options: &ResolveOptions,
) -> Result<(Vec<ScreenRow>, Option<String>), String> {
    let symbols = key
        .symbols
        .iter()
        .filter(|symbol| !symbol.contains(':'))
        .cloned()
        .collect::<Vec<_>>();
    let mut notices = Vec::new();
    if symbols.len() != key.symbols.len() {
        notices.push("exchange-qualified symbols need TradingView metrics".to_string());
    }
    let fundamentals = if key.fundamentals.is_enabled() && !symbols.is_empty() {
        match crate::fundamentals::fetch(key.fundamentals, &symbols, options).await {
            Ok(map) => map,
            Err(error) => {
                notices.push(format!("fundamentals unavailable: {error}"));
                alpa_domain::FundamentalsMap::new()
            }
        }
    } else {
        alpa_domain::FundamentalsMap::new()
    };

    let cache = BarsCache::discover();
    let mut rows = Vec::new();
    for chunk in symbols.chunks(MAX_SCREEN_LIMIT) {
        let universe = alpa_screener::LocalUniverse {
            symbols: chunk.to_vec(),
            most_active: Vec::new(),
            notice: None,
        };
        let query = ScreenQuery {
            filters: Vec::new(),
            sort: ScreenSort {
                field: ScreenField::Symbol,
                descending: false,
            },
            limit: chunk.len(),
            offset: 0,
        };
        match alpa_screener::scan_universe(
            client,
            &query,
            &universe,
            key.feed,
            &fundamentals,
            key.fundamentals.is_enabled(),
            Some(&cache),
        )
        .await
        {
            Ok(scan) => {
                rows.extend(scan.result.rows);
                if let Some(notice) = scan.notice {
                    notices.push(notice);
                }
            }
            Err(error) => notices.push(local_message(error)),
        }
    }
    Ok((rows, join_notices(notices)))
}

fn local_message(error: alpa_screener::LocalError) -> String {
    match error {
        alpa_screener::LocalError::Client(error) => {
            let mut message = error.to_string();
            if let Some(hint) = error.hint() {
                message.push_str(" — ");
                message.push_str(hint);
            }
            message
        }
        alpa_screener::LocalError::Config(message) => message,
    }
}

fn join_notices(notices: Vec<String>) -> Option<String> {
    let notices = notices
        .into_iter()
        .filter(|notice| !notice.trim().is_empty())
        .collect::<Vec<_>>();
    (!notices.is_empty()).then(|| notices.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_are_compact_and_empty_is_none() {
        assert_eq!(join_notices(Vec::new()), None);
        assert_eq!(join_notices(vec![" ".into()]), None);
        assert_eq!(
            join_notices(vec!["one".into(), "two".into()]),
            Some("one; two".into())
        );
    }
}
