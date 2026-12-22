//! Screener state, background scans, and saved screens.

use super::AppState;
use alpa_client::{AlpacaClient, Auth, BarsCache, NetworkTap, ResolveOptions};
use alpa_domain::{SavedScreen, ScreenProvider, ScreenQuery, ScreenResult, MAX_SAVED_SCREENS};
use chrono::{DateTime, Utc};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

thread_local! {
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

#[derive(Debug, Default)]
pub struct ScreenerState {
    pub provider: ScreenProvider,
    pub query: ScreenQuery,
    pub result: Option<ScreenResult>,
    pub loading: bool,
    pub error: Option<String>,
    pub updated: Option<DateTime<Utc>>,
    pub universe: Option<usize>,
    pub notice: Option<String>,
    pub(crate) generation: u64,
}

impl ScreenerState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }
}

/// Re-render the open screener dialog after a background scan.
pub(crate) fn refresh_open() {
    let refresh = REFRESH.with(|slot| slot.borrow().clone());
    if let Some(refresh) = refresh {
        refresh();
    }
}

pub(crate) fn set_refresh(refresh: Option<Rc<dyn Fn()>>) {
    REFRESH.with(|slot| *slot.borrow_mut() = refresh);
}

pub(crate) fn invalidate(state: &Rc<RefCell<AppState>>) {
    let mut state = state.borrow_mut();
    state.screener.begin_request();
    state.screener.loading = false;
}

/// Save the current query under a name, replacing an existing screen with the
/// same name (case-insensitive).
pub fn save_screen(
    state: &Rc<RefCell<AppState>>,
    name: &str,
    provider: ScreenProvider,
    query: ScreenQuery,
) -> Result<(), String> {
    let name = SavedScreen::clean_name(name).ok_or_else(|| "Enter a screen name.".to_string())?;
    let mut state = state.borrow_mut();
    let screens = &mut state.screens;
    if let Some(existing) = screens
        .iter_mut()
        .find(|screen| screen.name.eq_ignore_ascii_case(&name))
    {
        existing.name = name;
        existing.query = query.normalize();
        existing.provider = provider;
        return Ok(());
    }
    if screens.len() >= MAX_SAVED_SCREENS {
        return Err(format!("At most {MAX_SAVED_SCREENS} screens can be saved."));
    }
    screens.push(SavedScreen {
        name,
        query: query.normalize(),
        provider,
    });
    Ok(())
}

pub fn delete_screen(state: &Rc<RefCell<AppState>>, name: &str) -> bool {
    let mut state = state.borrow_mut();
    let before = state.screens.len();
    state
        .screens
        .retain(|screen| !screen.name.eq_ignore_ascii_case(name));
    state.screens.len() != before
}

struct ScanOutcome {
    result: ScreenResult,
    universe: Option<usize>,
    notice: Option<String>,
}

fn complete_scan(
    state: &mut ScreenerState,
    generation: u64,
    outcome: Result<ScanOutcome, String>,
) -> bool {
    if state.generation != generation {
        return false;
    }
    state.loading = false;
    match outcome {
        Ok(outcome) => {
            state.result = Some(outcome.result);
            state.universe = outcome.universe;
            state.notice = outcome.notice;
            state.error = None;
        }
        Err(error) => state.error = Some(error),
    }
    state.updated = Some(Utc::now());
    true
}

const FINNHUB_URL: &str = "https://finnhub.io/api/v1";

/// Fetch optional fundamentals for a local scan. A failure is reported as a
/// notice so the scan still returns bar-derived rows without fundamentals.
fn fetch_fundamentals(
    runtime: &tokio::runtime::Runtime,
    tap: &NetworkTap,
    source: alpa_domain::FundamentalsSource,
    symbols: &[String],
    options: &ResolveOptions,
) -> (alpa_domain::FundamentalsMap, Option<String>) {
    if !source.is_enabled() || symbols.is_empty() {
        return (alpa_domain::FundamentalsMap::new(), None);
    }
    let (network, method, url) = if source == alpa_domain::FundamentalsSource::Finnhub {
        (alpa_client::NetworkSource::FinnhubHttp, "GET", FINNHUB_URL)
    } else {
        (
            alpa_client::NetworkSource::TradingViewHttp,
            "POST",
            alpa_tradingview::SCANNER_URL,
        )
    };
    let started = Instant::now();
    tap.http_request(network, method, url, 1);
    match runtime.block_on(crate::fundamentals::fetch(source, symbols, options)) {
        Ok(map) => {
            tap.http_response_meta(
                network,
                method,
                url,
                200,
                started.elapsed().as_millis() as u64,
                0,
                1,
                Some(format!("fundamentals for {} symbols", map.len())),
                false,
            );
            if map.is_empty() {
                (
                    map,
                    Some("fundamentals source returned nothing".to_string()),
                )
            } else {
                (map, None)
            }
        }
        Err(error) => {
            tap.http_error(
                network,
                method,
                url,
                1,
                started.elapsed().as_millis() as u64,
                &error,
            );
            (
                alpa_domain::FundamentalsMap::new(),
                Some(format!("fundamentals unavailable: {error}")),
            )
        }
    }
}

/// Turn a screener failure into a message, keeping client hints.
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

/// Start a scan on a worker thread and apply the result on the main thread.
pub fn run(state: &Rc<RefCell<AppState>>, options: &ResolveOptions, query: ScreenQuery) {
    let query = query.normalize();
    let generation = state.borrow_mut().screener.begin_request();
    let (provider, feed, fundamentals_source) = {
        let state = state.borrow();
        (
            state.screener.provider,
            state.feed,
            state.local_fundamentals,
        )
    };
    let fundamentals_enabled =
        provider == ScreenProvider::Local && fundamentals_source.is_enabled();
    if let Err(error) = query.validate_for_with(provider, fundamentals_enabled) {
        let mut state = state.borrow_mut();
        state.screener.query = query;
        state.screener.loading = false;
        state.screener.error = Some(error);
        drop(state);
        refresh_open();
        return;
    }
    let base_symbols = {
        let state = state.borrow();
        let mut symbols = vec![state.selected.clone()];
        for list in &state.watchlists {
            symbols.extend(list.symbols.iter().cloned());
        }
        symbols.extend(
            state
                .positions
                .iter()
                .map(|position| position.symbol.as_str().to_string()),
        );
        symbols
    };

    {
        let mut state = state.borrow_mut();
        state.screener.query = query.clone();
        state.screener.provider = provider;
        state.screener.loading = true;
        state.screener.error = None;
        state.screener.notice = None;
    }
    refresh_open();
    let tap = NetworkTap::new(&state.borrow().network);
    let options = options.clone();
    let (tx, rx) = async_channel::bounded::<Result<ScanOutcome, String>>(1);
    std::thread::spawn(move || {
        let started = Instant::now();
        let outcome = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| match provider {
                ScreenProvider::TradingView => {
                    tap.http_request(
                        alpa_client::NetworkSource::TradingViewHttp,
                        "POST",
                        alpa_tradingview::SCANNER_URL,
                        1,
                    );
                    match runtime.block_on(alpa_tradingview::scan(&query)) {
                        Ok(response) => {
                            tap.http_response_meta(
                                alpa_client::NetworkSource::TradingViewHttp,
                                "POST",
                                &response.url,
                                response.status,
                                response
                                    .elapsed_ms
                                    .max(started.elapsed().as_millis() as u64),
                                response.bytes,
                                1,
                                Some(format!(
                                    "{} rows of {}",
                                    response.result.rows.len(),
                                    response.result.total
                                )),
                                false,
                            );
                            Ok(ScanOutcome {
                                result: response.result,
                                universe: None,
                                notice: None,
                            })
                        }
                        Err(error) => {
                            tap.http_error(
                                alpa_client::NetworkSource::TradingViewHttp,
                                "POST",
                                alpa_tradingview::SCANNER_URL,
                                1,
                                started.elapsed().as_millis() as u64,
                                &error.to_string(),
                            );
                            Err(error.to_string())
                        }
                    }
                }
                ScreenProvider::Local => {
                    let auth = Auth::resolve(&options).map_err(|error| {
                        let mut message = error.to_string();
                        if let Some(hint) = error.hint() {
                            message.push_str(" — ");
                            message.push_str(hint);
                        }
                        message
                    })?;
                    let client = AlpacaClient::with_network(auth, tap.clone())
                        .map_err(|error| error.to_string())?;
                    // Reuse recent daily bars across filter tweaks; the scan
                    // still refetches anything older than the cache TTL.
                    let bars_cache = BarsCache::discover();
                    let mut notices = Vec::new();
                    let scan = if fundamentals_source.is_enabled() && query.uses_fundamentals() {
                        // A fundamental filter or sort needs the whole
                        // candidate universe filled before rows are chosen.
                        let universe = runtime
                            .block_on(alpa_screener::build_local_universe(&client, &base_symbols))
                            .map_err(local_message)?;
                        let (map, notice) = fetch_fundamentals(
                            &runtime,
                            &tap,
                            fundamentals_source,
                            &universe.symbols,
                            &options,
                        );
                        notices.extend(notice);
                        runtime.block_on(alpa_screener::scan_universe(
                            &client,
                            &query,
                            &universe,
                            feed,
                            &map,
                            true,
                            Some(&bars_cache),
                        ))
                    } else {
                        let mut scan = runtime
                            .block_on(alpa_screener::scan(
                                &client,
                                &query,
                                &base_symbols,
                                feed,
                                &alpa_domain::FundamentalsMap::new(),
                                Some(&bars_cache),
                            ))
                            .map_err(local_message)?;
                        if fundamentals_source.is_enabled() && !scan.result.rows.is_empty() {
                            // Page-first: only displayed rows need
                            // fundamentals, roughly halving the cold cost.
                            let wanted = scan
                                .result
                                .rows
                                .iter()
                                .map(|row| row.symbol.clone())
                                .collect::<Vec<_>>();
                            let (map, notice) = fetch_fundamentals(
                                &runtime,
                                &tap,
                                fundamentals_source,
                                &wanted,
                                &options,
                            );
                            notices.extend(notice);
                            alpa_screener::merge_scan_fundamentals(&mut scan.result, &map);
                        }
                        Ok(scan)
                    }
                    .map_err(local_message)?;
                    let notice = {
                        let mut all = Vec::new();
                        all.extend(scan.notice.clone());
                        all.extend(notices);
                        (!all.is_empty()).then(|| all.join("; "))
                    };
                    Ok(ScanOutcome {
                        result: scan.result,
                        universe: Some(scan.universe),
                        notice,
                    })
                }
            });
        let _ = tx.send_blocking(outcome);
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("scan worker stopped before returning data".to_string()));
        let applied = complete_scan(&mut state.borrow_mut().screener, generation, outcome);
        if applied {
            refresh_open();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(total: usize) -> Result<ScanOutcome, String> {
        Ok(ScanOutcome {
            result: ScreenResult {
                total,
                ..ScreenResult::default()
            },
            universe: Some(total),
            notice: None,
        })
    }

    #[test]
    fn stale_scan_completion_cannot_replace_the_latest_result() {
        let mut state = ScreenerState::default();
        let stale = state.begin_request();
        let latest = state.begin_request();
        state.loading = true;

        assert!(!complete_scan(&mut state, stale, outcome(1)));
        assert!(state.loading);
        assert!(state.result.is_none());
        assert!(state.updated.is_none());

        assert!(complete_scan(&mut state, latest, outcome(2)));
        assert!(!state.loading);
        assert_eq!(state.result.map(|result| result.total), Some(2));
        assert_eq!(state.universe, Some(2));
        assert!(state.updated.is_some());
    }

    #[test]
    fn stale_error_does_not_clear_the_current_loading_state() {
        let mut state = ScreenerState::default();
        let stale = state.begin_request();
        let _latest = state.begin_request();
        state.loading = true;

        assert!(!complete_scan(&mut state, stale, Err("old failure".into())));
        assert!(state.loading);
        assert!(state.error.is_none());
    }
}
