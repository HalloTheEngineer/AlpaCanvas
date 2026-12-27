//! Movers: the anonymous Webull daily gainers and losers ranking.
//!
//! The view is display-only. Its rows never feed quotes, alerts, scores, or
//! valuation, and activating one opens the exact listing the provider ranked
//! rather than resolving the symbol again.

use super::AppState;
use alpa_webull::{Instrument, MoverRow, MoversPage, MoversSide, WebullClient};
use chrono::{DateTime, Utc};
use std::cell::RefCell;
use std::rc::Rc;

/// The ranking moves with the session, so it is refetched on open, on a side
/// change, and when this long has passed.
pub(crate) const REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
pub(crate) const ROWS: usize = 50;

thread_local! {
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub struct MoversState {
    /// The side the picker is asking for.
    pub side: MoversSide,
    /// The side the rows below actually came from. A failed switch leaves this
    /// naming the side still on screen, so old rows never read as the new one.
    pub rows_side: Option<MoversSide>,
    pub rows: Vec<MoverRow>,
    /// The provider's own "as of" stamp for the ranking.
    pub updated_at: Option<DateTime<Utc>>,
    pub fetched_at: Option<DateTime<Utc>>,
    pub loading: bool,
    pub error: Option<String>,
    pub generation: u64,
}

impl MoversState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    /// Point the view at a side. Rows from the other side are dropped at once:
    /// they cannot stand in for the ranking that was asked for.
    fn select(&mut self, side: MoversSide) {
        self.side = side;
        if self.rows_side != Some(side) {
            self.rows.clear();
            self.rows_side = None;
            self.updated_at = None;
            self.fetched_at = None;
        }
    }
}

/// Re-render the open Movers tab after a background fetch.
pub(crate) fn refresh_open() {
    let refresh = REFRESH.with(|slot| slot.borrow().clone());
    if let Some(refresh) = refresh {
        refresh();
    }
}

pub(crate) fn set_refresh(refresh: Option<Rc<dyn Fn()>>) {
    REFRESH.with(|slot| *slot.borrow_mut() = refresh);
}

/// The listing a ranked row names, so a click selects that exact listing.
pub(crate) fn instrument(row: &MoverRow) -> Instrument {
    Instrument {
        ticker_id: row.ticker_id,
        symbol: row.symbol.replace(' ', "."),
        name: row.name.clone(),
        exchange: row.exchange.clone(),
        region: "US".to_string(),
        currency: "USD".to_string(),
        security_type: None,
    }
}

/// Apply a ranking answer. A late answer for another side, or from a request
/// that has been superseded, is dropped.
fn apply(state: &mut MoversState, generation: u64, page: MoversPage) -> bool {
    if generation != state.generation {
        return false;
    }
    state.side = page.side;
    state.rows_side = Some(page.side);
    state.rows = page.rows;
    state.updated_at = page.updated_at;
    state.fetched_at = Some(page.fetched_at);
    state.loading = false;
    state.error = None;
    true
}

fn apply_error(state: &mut MoversState, generation: u64, error: String) -> bool {
    if generation != state.generation {
        return false;
    }
    state.loading = false;
    state.error = Some(error);
    true
}

/// Fetch one side of the ranking in the background. Guest data is opt-in, so
/// a build without the capability reports that instead of requesting.
pub(crate) fn run(state: &Rc<RefCell<AppState>>, side: MoversSide) {
    if !crate::research::webull_capability("movers") {
        let mut st = state.borrow_mut();
        st.movers.select(side);
        st.movers.loading = false;
        st.movers.error = Some("Webull is off; set ALPA_WEBULL to include movers".to_string());
        drop(st);
        refresh_open();
        return;
    }
    let generation = {
        let mut st = state.borrow_mut();
        st.movers.select(side);
        st.movers.begin_request()
    };
    refresh_open();
    let (tx, rx) = async_channel::bounded::<Result<MoversPage, String>>(1);
    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime
                .block_on(WebullClient::discover().movers(side, ROWS))
                .map_err(|error| format!("Webull movers failed: {error}")),
            Err(error) => Err(format!("movers worker unavailable: {error}")),
        };
        tx.send_blocking(outcome).ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("movers worker stopped before returning data".to_string()));
        let applied = {
            let mut st = state.borrow_mut();
            let movers = &mut st.movers;
            match outcome {
                Ok(page) => apply(movers, generation, page),
                Err(error) => apply_error(movers, generation, error),
            }
        };
        if applied {
            refresh_open();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(symbol: &str, change_ratio: f64) -> MoverRow {
        MoverRow {
            ticker_id: 913_256_135,
            symbol: symbol.to_string(),
            name: "Fixture".to_string(),
            exchange: "NASDAQ".to_string(),
            price: Some(10.0),
            change_ratio: Some(change_ratio),
            pre_close: None,
            volume: None,
            market_value: None,
            trade_time: None,
        }
    }

    fn page(side: MoversSide, rows: Vec<MoverRow>) -> MoversPage {
        MoversPage {
            side,
            updated_at: None,
            fetched_at: Utc::now(),
            rows,
        }
    }

    #[test]
    fn a_ranking_replaces_the_previous_one() {
        let mut state = MoversState::default();
        let first = state.begin_request();
        assert!(apply(
            &mut state,
            first,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.rows_side, Some(MoversSide::Rise));
        assert!(!state.loading);

        state.select(MoversSide::Fall);
        // Rows of the other side never stand in for the new selection.
        assert!(state.rows.is_empty());
        assert_eq!(state.rows_side, None);

        let second = state.begin_request();
        assert!(apply(
            &mut state,
            second,
            page(MoversSide::Fall, vec![row("BBB", -1.0)])
        ));
        assert_eq!(state.side, MoversSide::Fall);
        assert_eq!(state.rows[0].symbol, "BBB");
        assert_eq!(state.rows_side, Some(MoversSide::Fall));
    }

    #[test]
    fn a_failed_switch_shows_no_rows_of_the_previous_side() {
        let mut state = MoversState::default();
        let generation = state.begin_request();
        assert!(apply(
            &mut state,
            generation,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));

        state.select(MoversSide::Fall);
        let generation = state.begin_request();
        assert!(apply_error(&mut state, generation, "HTTP 500".to_string()));
        assert!(state.rows.is_empty());
        assert_eq!(state.rows_side, None);
        assert_eq!(state.side, MoversSide::Fall);
        assert_eq!(state.error.as_deref(), Some("HTTP 500"));
    }

    #[test]
    fn a_failed_refresh_keeps_the_rows_of_the_same_side() {
        let mut state = MoversState::default();
        let generation = state.begin_request();
        assert!(apply(
            &mut state,
            generation,
            page(MoversSide::Fall, vec![row("BBB", -1.0)])
        ));

        state.select(MoversSide::Fall);
        let generation = state.begin_request();
        assert!(apply_error(&mut state, generation, "HTTP 500".to_string()));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.rows_side, Some(MoversSide::Fall));
    }

    #[test]
    fn a_late_answer_cannot_replace_a_newer_request() {
        let mut state = MoversState::default();
        let old = state.begin_request();
        let new = state.begin_request();
        assert!(!apply(
            &mut state,
            old,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));
        assert!(state.rows.is_empty());
        assert!(state.loading);
        assert!(apply(&mut state, new, page(MoversSide::Rise, Vec::new())));
        assert!(!state.loading);
    }

    #[test]
    fn a_failed_answer_keeps_the_rows_and_reports_the_failure() {
        let mut state = MoversState::default();
        let generation = state.begin_request();
        assert!(apply(
            &mut state,
            generation,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));
        let generation = state.begin_request();
        assert!(apply_error(&mut state, generation, "HTTP 500".to_string()));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.error.as_deref(), Some("HTTP 500"));
        assert!(!state.loading);
    }

    #[test]
    fn a_share_class_is_chartable() {
        let listing = instrument(&row("BRK B", 1.0));
        assert_eq!(listing.symbol, "BRK.B");
        assert_eq!(listing.ticker_id, 913_256_135);
        assert_eq!(listing.exchange, "NASDAQ");
    }
}
