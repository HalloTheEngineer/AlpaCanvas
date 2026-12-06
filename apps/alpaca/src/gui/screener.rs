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

/// Start a scan on a worker thread and apply the result on the main thread.
pub fn run(state: &Rc<RefCell<AppState>>, options: &ResolveOptions, query: ScreenQuery) {
    let query = query.normalize();
    let (provider, feed) = {
        let state = state.borrow();
        (state.screener.provider, state.feed)
    };
    if let Err(error) = query.validate_for(provider) {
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
                    match runtime.block_on(alpa_screener::scan(
                        &client,
                        &query,
                        &base_symbols,
                        feed,
                    )) {
                        Ok(scan) => Ok(ScanOutcome {
                            result: scan.result,
                            universe: Some(scan.universe),
                            notice: scan.most_active_error,
                        }),
                        Err(alpa_screener::LocalError::Client(error)) => {
                            let mut message = error.to_string();
                            if let Some(hint) = error.hint() {
                                message.push_str(" — ");
                                message.push_str(hint);
                            }
                            Err(message)
                        }
                        Err(error) => Err(error.to_string()),
                    }
                }
            });
        let _ = tx.send_blocking(outcome);
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let Ok(outcome) = rx.recv().await else {
            return;
        };
        {
            let mut state = state.borrow_mut();
            state.screener.loading = false;
            match outcome {
                Ok(outcome) => {
                    state.screener.result = Some(outcome.result);
                    state.screener.universe = outcome.universe;
                    state.screener.notice = outcome.notice;
                    state.screener.error = None;
                }
                Err(error) => {
                    state.screener.error = Some(error);
                }
            }
            state.screener.updated = Some(Utc::now());
        }
        refresh_open();
    });
}
