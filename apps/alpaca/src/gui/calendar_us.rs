//! The U.S.-wide earnings calendar: every listing reporting in a date window.
//!
//! This is the only panel that asks Webull about listings the user does not
//! follow, so it is opt-in and display-only. Nothing here filters a scan, feeds a
//! score, moves an alert, or reaches valuation. Coverage is reported as the
//! provider answered it: a window that paging could not finish says so.

use super::*;
use alpa_webull::{CalendarEvent, CalendarWindow, WebullClient};
use chrono::{DateTime, Days, Utc};
use std::time::Duration;

/// The windows offered, in days. A month of U.S. earnings is about eleven pages;
/// a quarter would be a hundred, which is why the widest choice is a month.
pub(crate) const RANGE_CHOICES: [u32; 3] = [7, 14, 30];
const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Which list the Calendar tab is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CalendarView {
    #[default]
    Watchlist,
    UnitedStates,
    Splits,
    Dividends,
}

impl CalendarView {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Watchlist => "Watchlist",
            Self::UnitedStates => "U.S. earnings",
            Self::Splits => "U.S. splits",
            Self::Dividends => "U.S. dividends",
        }
    }

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Watchlist => "watchlist",
            Self::UnitedStates => "us",
            Self::Splits => "splits",
            Self::Dividends => "dividends",
        }
    }

    /// True for the views that read a U.S. window, which share the range picker.
    pub(crate) const fn is_window(self) -> bool {
        matches!(self, Self::UnitedStates | Self::Splits)
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "watchlist" | "watch" => Some(Self::Watchlist),
            "us" | "united-states" | "unitedstates" | "u.s." => Some(Self::UnitedStates),
            "splits" | "split" | "us-splits" => Some(Self::Splits),
            "dividends" | "dividend" | "us-dividends" => Some(Self::Dividends),
            _ => None,
        }
    }
}

/// The opt-in U.S. earnings window.
#[derive(Debug)]
pub(crate) struct CalendarUsState {
    pub(crate) view: CalendarView,
    pub(crate) range_days: u32,
    pub(crate) events: Vec<CalendarEvent>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    /// The oldest observation behind the rows, so a cache hit is not called a
    /// fresh read.
    pub(crate) fetched_at: Option<DateTime<Utc>>,
    pub(crate) pages: usize,
    /// True only when paging reached a raw empty page.
    pub(crate) complete: bool,
    /// Why the window is short, when it is. A repeated page, a failed later
    /// page, the page cap, and unreadable rows are all different facts.
    pub(crate) stop: Option<String>,
    /// Rows the provider sent that could not be attributed to a listing.
    pub(crate) skipped: usize,
    /// Symbol or company text typed into the filter. It narrows what is
    /// shown, never which rows the provider was asked for.
    pub(crate) filter: String,
    /// Incremented per request so a late answer cannot replace a newer window.
    pub(crate) generation: u64,
}

impl Default for CalendarUsState {
    fn default() -> Self {
        Self {
            view: CalendarView::Watchlist,
            range_days: RANGE_CHOICES[0],
            events: Vec::new(),
            loading: false,
            error: None,
            fetched_at: None,
            pages: 0,
            filter: String::new(),
            complete: true,
            stop: None,
            skipped: 0,
            generation: 0,
        }
    }
}

impl CalendarUsState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    /// Show a view. Rows already held for it stay; nothing is fetched here so a
    /// picker change cannot start a request by itself.
    pub(crate) fn select(&mut self, view: CalendarView) {
        self.view = view;
    }

    /// Change the window. Rows of the old range are dropped at once, because
    /// they cannot stand in for a window that was asked for.
    pub(crate) fn set_range(&mut self, days: u32) {
        if self.range_days == days {
            return;
        }
        self.range_days = days;
        self.events.clear();
        self.fetched_at = None;
        self.pages = 0;
        self.complete = true;
        self.stop = None;
        self.skipped = 0;
    }

    fn apply(&mut self, generation: u64, outcome: Result<CalendarWindow, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match outcome {
            Ok(window) => {
                self.complete = window.complete();
                // Only an incomplete window carries a reason; a complete one
                // must not read as if something had been cut off.
                self.stop = (!self.complete).then(|| window.stopped.label());
                self.events = window.events;
                self.fetched_at = Some(window.fetched_at);
                self.pages = window.pages;
                self.skipped = window.skipped;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }

    /// Whether asking again would repeat a window that is still current.
    fn fresh(&self, now: DateTime<Utc>) -> bool {
        let Some(fetched_at) = self.fetched_at else {
            return false;
        };
        now.signed_duration_since(fetched_at)
            .to_std()
            .is_ok_and(|age| age < REFRESH_INTERVAL)
    }
}

/// Replace the set of views mirroring the U.S. window.
pub(crate) fn set_listener(listener: Option<Rc<dyn Fn()>>) {
    LISTENERS.with(|slot| {
        let mut listeners = slot.borrow_mut();
        listeners.clear();
        if let Some(listener) = listener {
            listeners.push(listener);
        }
    });
}

pub(crate) fn notify() {
    let listeners = LISTENERS.with(|slot| slot.borrow().clone());
    for listener in listeners {
        listener();
    }
}

thread_local! {
    static LISTENERS: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Read the window the panel is pointed at. Guest data is opt-in, so a build
/// without the capability reports that instead of requesting.
pub(crate) fn request(state: &Rc<RefCell<AppState>>, force: bool) {
    if !crate::research::webull_enabled() {
        let mut st = state.borrow_mut();
        st.calendar_us.loading = false;
        st.calendar_us.error =
            Some("Webull is off; set ALPA_WEBULL to include the calendar".to_string());
        drop(st);
        notify();
        return;
    }
    let now = Utc::now();
    let (generation, days) = {
        let mut st = state.borrow_mut();
        let us = &mut st.calendar_us;
        // A forced read supersedes one still in flight: the generation bump
        // drops the older answer instead of letting it replace this window.
        if !force && (us.loading || us.fresh(now)) {
            return;
        }
        let days = us.range_days;
        (us.begin_request(), days)
    };
    notify();
    let start = alpa_chart::et_date(now);
    let end = start
        .checked_add_days(Days::new(u64::from(days)))
        .unwrap_or(start);
    let (tx, rx) = async_channel::bounded::<Result<CalendarWindow, String>>(1);
    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime
                .block_on(WebullClient::discover().earnings_calendar(start, end))
                .map_err(|error| format!("U.S. earnings calendar failed: {error}")),
            Err(error) => Err(format!("calendar worker unavailable: {error}")),
        };
        tx.send_blocking(outcome).ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("calendar worker stopped before returning data".to_string()));
        let applied = state.borrow_mut().calendar_us.apply(generation, outcome);
        if applied {
            notify();
        }
    });
}

/// The window as a viewer reads it: what was asked for, and how much of it the
/// provider answered.
pub(crate) fn range_label(days: u32) -> String {
    format!("next {days} days")
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_webull::{CalendarStop, EarningsEvent};

    fn event(symbol: &str, date: &str) -> CalendarEvent {
        CalendarEvent {
            ticker_id: 913_256_135,
            symbol: symbol.to_string(),
            name: "Fixture Inc".to_string(),
            exchange: "NASDAQ".to_string(),
            report_end: date.parse().ok(),
            event: EarningsEvent {
                symbol: symbol.to_string(),
                fiscal_year: 2027,
                fiscal_quarter: 1,
                release_date: date.parse().unwrap(),
                release_at: None,
                actual_eps: None,
                estimated_eps: None,
                actual_revenue: None,
                estimated_revenue: None,
                estimate_date: None,
                upcoming: true,
                time_period: None,
            },
        }
    }

    fn window(events: Vec<CalendarEvent>, stopped: CalendarStop) -> CalendarWindow {
        CalendarWindow {
            events,
            fetched_at: Utc::now(),
            pages: 2,
            stopped,
            skipped: 0,
        }
    }

    #[test]
    fn a_window_replaces_the_previous_one_and_records_coverage() {
        let mut state = CalendarUsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![event("AAPL", "2027-01-27")],
                CalendarStop::PageCap(60)
            ))
        ));
        assert_eq!(state.events.len(), 1);
        assert!(!state.complete);
        // The reason a window is short is carried, not just the flag.
        assert!(state.stop.as_deref().unwrap_or("").contains("cap"));
        assert_eq!(state.pages, 2);
        assert!(!state.loading);

        // A complete window clears the reason instead of leaving the old one.
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![event("AAPL", "2027-01-27")],
                CalendarStop::EmptyPage
            ))
        ));
        assert!(state.complete);
        assert!(state.stop.is_none());
    }

    #[test]
    fn a_late_answer_cannot_replace_a_newer_window() {
        let mut state = CalendarUsState::default();
        let old = state.begin_request();
        state.set_range(30);
        let new = state.begin_request();
        assert!(!state.apply(
            old,
            Ok(window(
                vec![event("AAPL", "2027-01-27")],
                CalendarStop::EmptyPage
            ))
        ));
        assert!(state.events.is_empty());
        assert!(state.loading);
        assert!(state.apply(new, Ok(window(Vec::new(), CalendarStop::EmptyPage))));
        assert!(!state.loading);
    }

    #[test]
    fn a_new_range_drops_rows_of_the_old_one() {
        let mut state = CalendarUsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![event("AAPL", "2027-01-27")],
                CalendarStop::EmptyPage
            ))
        ));
        state.set_range(30);
        assert!(state.events.is_empty());
        assert!(state.fetched_at.is_none());
        assert_eq!(state.range_days, 30);
        // Both ranges are offered and the panel opens on the narrowest.
        assert_eq!(RANGE_CHOICES, [7, 14, 30]);
    }

    #[test]
    fn a_failed_read_keeps_the_previous_window_and_reports_it() {
        let mut state = CalendarUsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(
                vec![event("AAPL", "2027-01-27")],
                CalendarStop::EmptyPage
            ))
        ));
        let generation = state.begin_request();
        assert!(state.apply(generation, Err("HTTP 500".to_string())));
        assert_eq!(state.events.len(), 1);
        assert_eq!(state.error.as_deref(), Some("HTTP 500"));
    }
}
