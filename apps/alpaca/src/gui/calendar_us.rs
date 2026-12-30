//! The U.S.-wide earnings calendar: every listing reporting in a date window.
//!
//! This is the only panel that asks Webull about listings the user does not
//! follow, so it is opt-in and display-only. Nothing here filters a scan, feeds a
//! score, moves an alert, or reaches valuation. Coverage is reported as the
//! provider answered it: a window that paging could not finish says so.

use crate::gui::AppState;
use std::cell::RefCell;
use std::rc::Rc;

use super::calendar_rows::{UsRow, UsWindow};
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
    pub(crate) events: Vec<UsRow>,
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

    fn apply(&mut self, generation: u64, outcome: Result<UsWindow, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match outcome {
            Ok(window) => {
                self.complete = window.complete;
                // Only an incomplete window carries a reason; a complete one
                // must not read as if something had been cut off.
                self.stop = window.stop;
                self.events = window.rows;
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
    let options = state.borrow().core.options.clone();
    let guest = crate::research::webull_capability("earnings");
    if !guest && !crate::gui::alt_sources::finnhub_configured(&options) {
        let mut st = state.borrow_mut();
        st.calendar.us.loading = false;
        st.calendar.us.error = Some(
            "The U.S. earnings calendar needs a Finnhub API key (Settings → Screener fundamentals) or ALPA_WEBULL=earnings"
                .to_string(),
        );
        drop(st);
        notify();
        return;
    }
    let now = Utc::now();
    let (generation, days) = {
        let mut st = state.borrow_mut();
        let us = &mut st.calendar.us;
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
    let (tx, rx) = async_channel::bounded::<Result<UsWindow, String>>(1);
    std::thread::spawn(move || {
        let outcome = alpa_webull::runtime().block_on(fetch(guest, &options, start, end));
        tx.send_blocking(outcome).ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("calendar worker stopped before returning data".to_string()));
        let applied = state.borrow_mut().calendar.us.apply(generation, outcome);
        if applied {
            notify();
        }
    });
}

/// Read a window from the first provider that can answer it.
async fn fetch(
    guest: bool,
    options: &alpa_client::ResolveOptions,
    start: chrono::NaiveDate,
    end: chrono::NaiveDate,
) -> Result<UsWindow, String> {
    if guest {
        let window = alpa_webull::shared()
            .earnings_calendar(start, end)
            .await
            .map_err(|error| format!("U.S. earnings calendar failed: {error}"))?;
        return Ok(UsWindow::from_webull(window));
    }
    finnhub(options, start, end).await
}

/// The documented calendar. One request covers every listing the plan allows,
/// so the window is the endpoint's answer rather than a page count.
async fn finnhub(
    options: &alpa_client::ResolveOptions,
    start: chrono::NaiveDate,
    end: chrono::NaiveDate,
) -> Result<UsWindow, String> {
    let service = crate::gui::alt_sources::finnhub(options)?;
    let now = Utc::now();
    let rows = service
        .earnings_calendar_range(&start.to_string(), &end.to_string())
        .await
        .map_err(|error| format!("Finnhub earnings calendar failed: {error}"))?;
    let mut skipped = 0;
    let mut events = Vec::new();
    for row in rows {
        let Ok(date) = chrono::NaiveDate::parse_from_str(row.date.trim(), "%Y-%m-%d") else {
            skipped += 1;
            continue;
        };
        // The window is the next N days: a report that already happened, or one
        // whose slot today has passed, is not in it.
        let today = alpa_chart::et_date(now);
        if date < start
            || !crate::gui::watch_earnings::is_upcoming(
                date,
                None,
                row.eps_actual.is_some()
                    || (date == today && crate::gui::alt_sources::slot_passed(&row.hour, now)),
                now,
            )
        {
            continue;
        }
        events.push(UsRow {
            symbol: row.symbol.trim().to_ascii_uppercase(),
            name: String::new(),
            exchange: String::new(),
            listing: None,
            release_date: date,
            release_end: None,
            quarter: match (row.year, row.quarter) {
                (Some(year), Some(quarter)) if quarter > 0 => format!("FY{year} Q{quarter}"),
                _ => "scheduled".to_string(),
            },
            eps_estimate: row.eps_estimate,
            source: "Finnhub earnings calendar",
        });
    }
    events.sort_by(|left, right| {
        left.release_date
            .cmp(&right.release_date)
            .then_with(|| left.symbol.cmp(&right.symbol))
    });
    Ok(UsWindow {
        rows: events,
        fetched_at: Utc::now(),
        pages: 1,
        // The endpoint answered the whole window in one response; there is no
        // page budget to run out of.
        complete: true,
        stop: None,
        skipped,
        source: "Finnhub earnings calendar",
    })
}

/// The window as a viewer reads it: what was asked for, and how much of it the
/// provider answered.
pub(crate) fn range_label(days: u32) -> String {
    format!("next {days} days")
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_webull::CalendarStop;

    fn event(symbol: &str, date: &str) -> UsRow {
        UsRow {
            symbol: symbol.to_string(),
            name: "Fixture Inc".to_string(),
            exchange: "NASDAQ".to_string(),
            listing: Some(913_256_135),
            release_date: date.parse().unwrap(),
            release_end: None,
            quarter: "FY2027 Q1".to_string(),
            eps_estimate: None,
            source: "Webull guest calendar",
        }
    }

    fn window(events: Vec<UsRow>, stopped: CalendarStop) -> UsWindow {
        UsWindow {
            rows: events,
            fetched_at: Utc::now(),
            pages: 2,
            complete: stopped == CalendarStop::EmptyPage,
            stop: (stopped != CalendarStop::EmptyPage).then(|| stopped.label()),
            skipped: 0,
            source: "Webull guest calendar",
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
