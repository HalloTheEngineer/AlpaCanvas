//! Screener state, background scans, and saved screens.

use super::AppState;
use alpa_client::{NetworkSource, NetworkTap};
use alpa_domain::{SavedScreen, ScreenQuery, ScreenResult, MAX_SAVED_SCREENS};
use chrono::{DateTime, Utc};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

thread_local! {
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

#[derive(Debug, Default)]
pub struct ScreenerState {
    pub query: ScreenQuery,
    pub result: Option<ScreenResult>,
    pub loading: bool,
    pub error: Option<String>,
    pub updated: Option<DateTime<Utc>>,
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
        return Ok(());
    }
    if screens.len() >= MAX_SAVED_SCREENS {
        return Err(format!("At most {MAX_SAVED_SCREENS} screens can be saved."));
    }
    screens.push(SavedScreen {
        name,
        query: query.normalize(),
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

/// Start a scan on a worker thread and apply the result on the main thread.
pub fn run(state: &Rc<RefCell<AppState>>, query: ScreenQuery) {
    let query = query.normalize();
    {
        let mut state = state.borrow_mut();
        state.screener.query = query.clone();
        state.screener.loading = true;
        state.screener.error = None;
    }
    refresh_open();
    let tap = NetworkTap::new(&state.borrow().network);
    let (tx, rx) = async_channel::bounded::<Result<alpa_tradingview::ScanResponse, String>>(1);
    std::thread::spawn(move || {
        let started = Instant::now();
        tap.http_request(
            NetworkSource::TradingViewHttp,
            "POST",
            alpa_tradingview::SCANNER_URL,
            1,
        );
        let scan = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| {
                runtime
                    .block_on(alpa_tradingview::scan(&query))
                    .map_err(|error| error.to_string())
            });
        let duration = started.elapsed().as_millis() as u64;
        match scan {
            Ok(response) => {
                tap.http_response_meta(
                    NetworkSource::TradingViewHttp,
                    "POST",
                    &response.url,
                    response.status,
                    response.elapsed_ms.max(duration),
                    response.bytes,
                    1,
                    Some(format!(
                        "{} rows of {}",
                        response.result.rows.len(),
                        response.result.total
                    )),
                    false,
                );
                let _ = tx.send_blocking(Ok(response));
            }
            Err(error) => {
                tap.http_error(
                    NetworkSource::TradingViewHttp,
                    "POST",
                    alpa_tradingview::SCANNER_URL,
                    1,
                    duration,
                    &error,
                );
                let _ = tx.send_blocking(Err(error));
            }
        }
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let Ok(result) = rx.recv().await else {
            return;
        };
        {
            let mut state = state.borrow_mut();
            state.screener.loading = false;
            match result {
                Ok(response) => {
                    state.screener.result = Some(response.result);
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
