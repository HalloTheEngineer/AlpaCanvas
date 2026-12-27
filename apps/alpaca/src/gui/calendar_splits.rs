//! The U.S.-wide split calendar: every announced split in a date window.
//!
//! Splits are sparse — a week is a couple of pages — so this reads with the same
//! paging rules as the U.S. earnings window and reports the same facts about how
//! far a read got. Display-only: no reminder reads these rows.

use super::*;
use alpa_webull::{SplitEvent, SplitWindow, WebullClient};
use chrono::{DateTime, Days, Utc};
use std::time::Duration;

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// The split window the panel holds.
#[derive(Debug)]
pub(crate) struct SplitsState {
    pub(crate) rows: Vec<SplitEvent>,
    pub(crate) range_days: u32,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) fetched_at: Option<DateTime<Utc>>,
    pub(crate) pages: usize,
    pub(crate) complete: bool,
    pub(crate) stop: Option<String>,
    pub(crate) skipped: usize,
    /// Incremented per request so a late answer cannot replace a newer window.
    pub(crate) generation: u64,
}

impl Default for SplitsState {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            range_days: super::calendar_us::RANGE_CHOICES[0],
            loading: false,
            error: None,
            fetched_at: None,
            pages: 0,
            complete: true,
            stop: None,
            skipped: 0,
            generation: 0,
        }
    }
}

impl SplitsState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    /// Change the window. Rows of the old range are dropped at once.
    pub(crate) fn set_range(&mut self, days: u32) {
        if self.range_days == days {
            return;
        }
        self.range_days = days;
        self.rows.clear();
        self.fetched_at = None;
        self.pages = 0;
        self.complete = true;
        self.stop = None;
        self.skipped = 0;
    }

    fn apply(&mut self, generation: u64, outcome: Result<SplitWindow, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match outcome {
            Ok(window) => {
                self.complete = window.complete();
                self.stop = (!self.complete).then(|| window.stopped.label());
                self.rows = window.splits;
                self.fetched_at = Some(window.fetched_at);
                self.pages = window.pages;
                self.skipped = window.skipped;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }

    fn fresh(&self, now: DateTime<Utc>) -> bool {
        let Some(fetched_at) = self.fetched_at else {
            return false;
        };
        now.signed_duration_since(fetched_at)
            .to_std()
            .is_ok_and(|age| age < REFRESH_INTERVAL)
    }
}

/// Read the split window the panel is pointed at.
pub(crate) fn request(state: &Rc<RefCell<AppState>>, force: bool) {
    if !crate::research::webull_enabled() {
        let mut st = state.borrow_mut();
        st.calendar_splits.loading = false;
        st.calendar_splits.error =
            Some("Webull is off; set ALPA_WEBULL to include the calendar".to_string());
        drop(st);
        super::calendar_us::notify();
        return;
    }
    let now = Utc::now();
    let (generation, days) = {
        let mut st = state.borrow_mut();
        let splits = &mut st.calendar_splits;
        // A forced read supersedes one still in flight.
        if !force && (splits.loading || splits.fresh(now)) {
            return;
        }
        let days = splits.range_days;
        (splits.begin_request(), days)
    };
    super::calendar_us::notify();
    let start = alpa_chart::et_date(now);
    let end = start
        .checked_add_days(Days::new(u64::from(days)))
        .unwrap_or(start);
    let (tx, rx) = async_channel::bounded::<Result<SplitWindow, String>>(1);
    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime
                .block_on(WebullClient::discover().split_calendar(start, end))
                .map_err(|error| format!("U.S. split calendar failed: {error}")),
            Err(error) => Err(format!("calendar worker unavailable: {error}")),
        };
        tx.send_blocking(outcome).ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("split worker stopped before returning data".to_string()));
        let applied = state
            .borrow_mut()
            .calendar_splits
            .apply(generation, outcome);
        if applied {
            super::calendar_us::notify();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_webull::CalendarStop;

    fn split(symbol: &str, date: &str, plan: &str) -> SplitEvent {
        SplitEvent {
            ticker_id: 951_017_880,
            symbol: symbol.to_string(),
            name: "Fixture Inc".to_string(),
            exchange: "NASDAQ".to_string(),
            effective_date: date.parse().unwrap(),
            ratio_new: Some(1.0),
            ratio_old: Some(100.0),
            plan: Some(plan.to_string()),
        }
    }

    fn window(rows: Vec<SplitEvent>, stopped: CalendarStop) -> SplitWindow {
        SplitWindow {
            splits: rows,
            fetched_at: Utc::now(),
            pages: 2,
            stopped,
            skipped: 0,
        }
    }

    #[test]
    fn a_split_window_replaces_the_previous_one() {
        let mut state = SplitsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![split("ADBT", "2026-12-28", "1 for 100")],
                CalendarStop::EmptyPage
            ))
        ));
        assert_eq!(state.rows.len(), 1);
        assert!(state.complete);
        assert!(state.stop.is_none());
        assert_eq!(state.pages, 2);
    }

    #[test]
    fn a_late_answer_cannot_replace_a_newer_window() {
        let mut state = SplitsState::default();
        let old = state.begin_request();
        state.set_range(30);
        let new = state.begin_request();
        assert!(!state.apply(
            old,
            Ok(window(
                vec![split("ADBT", "2026-12-28", "1 for 100")],
                CalendarStop::EmptyPage
            ))
        ));
        assert!(state.rows.is_empty());
        assert!(state.loading);
        assert!(state.apply(new, Ok(window(Vec::new(), CalendarStop::EmptyPage))));
        assert!(!state.loading);
    }

    #[test]
    fn a_short_window_keeps_its_reason_and_rows() {
        let mut state = SplitsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![split("ADBT", "2026-12-28", "1 for 100")],
                CalendarStop::PageError("HTTP 500".to_string())
            ))
        ));
        assert_eq!(state.rows.len(), 1);
        assert!(!state.complete);
        assert!(state.stop.as_deref().unwrap_or("").contains("HTTP 500"));
    }

    #[test]
    fn a_new_range_drops_rows_of_the_old_one() {
        let mut state = SplitsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![split("ADBT", "2026-12-28", "1 for 100")],
                CalendarStop::EmptyPage
            ))
        ));
        state.set_range(30);
        assert!(state.rows.is_empty());
        assert!(state.fetched_at.is_none());
        assert_eq!(state.range_days, 30);
    }
}
