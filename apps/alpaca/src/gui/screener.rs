//! Screener state, background scans, and saved screens.

use super::AppState;
use alpa_client::{AlpacaClient, Auth, NetworkTap, ResolveOptions};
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
    /// Which filter the Webull histogram describes.
    pub distribution_filter: alpa_webull::ScreenerFilter,
    /// Webull's histogram for that filter, with its scope and any fetch error.
    pub distribution: Option<crate::screen_service::DistributionView>,
    pub(crate) generation: u64,
    /// Histogram requests have their own counter: changing the picker must not
    /// invalidate the rows, and a late histogram must not replace a newer one.
    pub(crate) distribution_generation: u64,
}

impl ScreenerState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn begin_distribution(&mut self) -> u64 {
        self.distribution_generation = self.distribution_generation.wrapping_add(1);
        self.distribution_generation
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
    state.markets.screener.begin_request();
    state.markets.screener.loading = false;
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
    let screens = &mut state.markets.screens;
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
    let before = state.markets.screens.len();
    state
        .markets
        .screens
        .retain(|screen| !screen.name.eq_ignore_ascii_case(name));
    state.markets.screens.len() != before
}

struct ScanOutcome {
    result: ScreenResult,
    universe: Option<usize>,
    notice: Option<String>,
}

/// What a scan worker reports. Rows arrive first so a slow histogram never
/// holds back the table; the histogram follows as its own message and is only
/// applied if the scan generation is still current.
enum ScanMessage {
    Rows(Result<ScanOutcome, String>),
    Distribution(u64, crate::screen_service::DistributionView),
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

/// Apply a histogram that arrived after its rows. A late bucket set from an
/// earlier provider or query is dropped rather than shown beside newer rows.
fn complete_distribution(
    state: &mut ScreenerState,
    generation: u64,
    view: crate::screen_service::DistributionView,
) -> bool {
    if state.distribution_generation != generation {
        return false;
    }
    state.distribution = Some(view);
    true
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
    let generation = state.borrow_mut().markets.screener.begin_request();
    let distribution_generation = state.borrow_mut().markets.screener.begin_distribution();
    let (provider, feed, fundamentals_source, distribution_filter) = {
        let state = state.borrow();
        (
            state.markets.screener.provider,
            state.settings.feed,
            state.settings.local_fundamentals,
            state.markets.screener.distribution_filter,
        )
    };
    let fundamentals_enabled =
        provider == ScreenProvider::Local && fundamentals_source.is_enabled();
    if let Err(error) = query.validate_for_with(provider, fundamentals_enabled) {
        let mut state = state.borrow_mut();
        state.markets.screener.query = query;
        state.markets.screener.loading = false;
        state.markets.screener.error = Some(error);
        drop(state);
        refresh_open();
        return;
    }
    let base_symbols = {
        let state = state.borrow();
        let mut symbols = vec![state.selection.symbol.clone()];
        for list in &state.watchlist.lists {
            symbols.extend(list.symbols.iter().cloned());
        }
        symbols.extend(
            state
                .account
                .positions
                .iter()
                .map(|position| position.symbol.as_str().to_string()),
        );
        symbols
    };

    {
        let mut state = state.borrow_mut();
        state.markets.screener.query = query.clone();
        state.markets.screener.provider = provider;
        state.markets.screener.loading = true;
        state.markets.screener.error = None;
        state.markets.screener.notice = None;
        // Buckets from another provider or query must never sit beside these
        // rows; they are refilled by this scan's own distribution message.
        state.markets.screener.distribution = None;
    }
    refresh_open();
    let tap = NetworkTap::new(&state.borrow().core.network);
    let options = options.clone();
    let (tx, rx) = async_channel::bounded::<ScanMessage>(8);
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
                            Ok(Some(ScanOutcome {
                                result: response.result,
                                universe: None,
                                notice: None,
                            }))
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
                ScreenProvider::Webull => {
                    if !crate::research::webull_capability("screener") {
                        return Err(
                            "Webull is off; set ALPA_WEBULL to include screener".to_string()
                        );
                    }
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|error| error.to_string())?;
                    let rows = runtime.block_on(crate::screen_service::run_webull(&query))?;
                    // The rows go out before the histogram is requested, so the
                    // table fills in while the buckets are still in flight. The
                    // histogram is a second message, applied under the same
                    // generation and only after its rows.
                    tx.send_blocking(ScanMessage::Rows(Ok(ScanOutcome {
                        result: rows.result,
                        universe: None,
                        notice: Some(rows.notice),
                    })))
                    .ok();
                    let distribution = runtime.block_on(
                        crate::screen_service::webull_distribution(&query, distribution_filter),
                    );
                    tx.send_blocking(ScanMessage::Distribution(
                        distribution_generation,
                        distribution,
                    ))
                    .ok();
                    Ok(None)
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
                    let outcome = runtime
                        .block_on(crate::screen_service::run_local(
                            &client,
                            &query,
                            &base_symbols,
                            feed,
                            fundamentals_source,
                            &options,
                            &tap,
                        ))
                        .map_err(local_message)?;
                    Ok(Some(ScanOutcome {
                        result: outcome.result,
                        universe: Some(outcome.universe),
                        notice: (!outcome.notices.is_empty()).then(|| outcome.notices.join("; ")),
                    }))
                }
            });
        match outcome {
            Ok(Some(outcome)) => {
                tx.send_blocking(ScanMessage::Rows(Ok(outcome))).ok();
            }
            // A provider that already sent its rows and is following up with a
            // histogram of its own.
            Ok(None) => {}
            Err(error) => {
                tx.send_blocking(ScanMessage::Rows(Err(error))).ok();
            }
        }
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        while let Ok(message) = rx.recv().await {
            let applied = {
                let mut state = state.borrow_mut();
                match message {
                    ScanMessage::Rows(outcome) => {
                        complete_scan(&mut state.markets.screener, generation, outcome)
                    }
                    ScanMessage::Distribution(distribution_generation, view) => {
                        complete_distribution(
                            &mut state.markets.screener,
                            distribution_generation,
                            view,
                        )
                    }
                }
            };
            if applied {
                refresh_open();
            }
        }
        // The worker drops its sender when it finishes. A scan that stopped
        // without reporting must not leave the panel spinning forever.
        let mut state = state.borrow_mut();
        if state.markets.screener.loading && state.markets.screener.generation == generation {
            state.markets.screener.loading = false;
            state.markets.screener.error =
                Some("scan worker stopped before returning data".to_string());
            drop(state);
            refresh_open();
        }
    });
}

/// Refetch only the histogram for the query already on screen. Rows, notice,
/// and the scan generation are left alone, so a filter change costs one small
/// request instead of a whole scan.
pub fn run_distribution(
    state: &Rc<RefCell<AppState>>,
    query: ScreenQuery,
    filter: alpa_webull::ScreenerFilter,
) {
    if !crate::research::webull_capability("screener") {
        return;
    }
    let query = query.normalize();
    let generation = state.borrow_mut().markets.screener.begin_distribution();
    let (tx, rx) = async_channel::bounded::<ScanMessage>(1);
    std::thread::spawn(move || {
        let view =
            crate::runtime::block_on(crate::screen_service::webull_distribution(&query, filter));
        tx.send_blocking(ScanMessage::Distribution(generation, view))
            .ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let Ok(ScanMessage::Distribution(generation, view)) = rx.recv().await else {
            return;
        };
        if complete_distribution(&mut state.borrow_mut().markets.screener, generation, view) {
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

    fn view(
        total: u64,
        filter: alpa_webull::ScreenerFilter,
    ) -> crate::screen_service::DistributionView {
        crate::screen_service::DistributionView {
            filter,
            total,
            buckets: Vec::new(),
            error: None,
        }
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

    #[test]
    fn a_late_histogram_cannot_replace_a_newer_one() {
        let mut state = ScreenerState::default();
        let scan = state.begin_request();
        let scan_histogram = state.begin_distribution();
        assert!(complete_scan(&mut state, scan, outcome(5)));

        // Changing the picker supersedes the histogram the scan asked for, and
        // keeps the rows the scan reported.
        let picker = state.begin_distribution();
        assert!(!complete_distribution(
            &mut state,
            scan_histogram,
            view(9, alpa_webull::ScreenerFilter::Price)
        ));
        assert!(state.distribution.is_none());
        assert_eq!(state.result.as_ref().map(|result| result.total), Some(5));

        assert!(complete_distribution(
            &mut state,
            picker,
            view(4, alpa_webull::ScreenerFilter::Volume)
        ));
        let applied = state.distribution.expect("histogram");
        assert_eq!(applied.total, 4);
        assert_eq!(applied.filter, alpa_webull::ScreenerFilter::Volume);
        // A histogram never changes the rows or the loading state.
        assert_eq!(state.result.map(|result| result.total), Some(5));
        assert!(!state.loading);
    }
}
