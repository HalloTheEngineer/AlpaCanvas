//! The U.S.-wide dividend calendar for one exchange-local ex-date.
//!
//! A single day is a large stream, so this view reads one date with its own page
//! budget and reports how far it got. Display-only: no reminder reads these rows.

use crate::gui::AppState;
use std::cell::RefCell;
use std::rc::Rc;

use super::calendar_rows::{DividendRow, DividendRows};
use chrono::{DateTime, Days, NaiveDate, Utc};
use std::time::Duration;

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Days offered from today. A dividend calendar is read one date at a time, and
/// near-term dates are the ones a viewer asks about.
pub(crate) const DAY_CHOICES: [u32; 7] = [0, 1, 2, 3, 4, 5, 6];

/// The dividend window the panel holds.
#[derive(Debug)]
pub(crate) struct DividendsState {
    pub(crate) rows: Vec<DividendRow>,
    /// Days after today, exchange-local.
    pub(crate) offset: u32,
    /// The date the rows actually belong to, which is not `offset` after
    /// midnight and is never guessed from the clock in the renderer.
    pub(crate) date: Option<NaiveDate>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) fetched_at: Option<DateTime<Utc>>,
    pub(crate) pages: usize,
    pub(crate) complete: bool,
    pub(crate) stop: Option<String>,
    pub(crate) skipped: usize,
    pub(crate) generation: u64,
}

impl Default for DividendsState {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            offset: DAY_CHOICES[0],
            date: None,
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

impl DividendsState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    /// Point the view at another day. Rows of the old date are dropped at once,
    /// because they cannot stand in for the date that was asked for.
    pub(crate) fn set_offset(&mut self, offset: u32) {
        if self.offset == offset {
            return;
        }
        self.offset = offset;
        self.rows.clear();
        self.date = None;
        self.fetched_at = None;
        self.pages = 0;
        self.complete = true;
        self.stop = None;
        self.skipped = 0;
    }

    fn apply(&mut self, generation: u64, outcome: Result<DividendRows, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match outcome {
            Ok(window) => {
                self.complete = window.complete;
                self.stop = window.stop;
                self.rows = window.rows;
                self.date = Some(window.date);
                self.fetched_at = Some(window.fetched_at);
                self.pages = window.pages;
                self.skipped = window.skipped;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }

    /// Whether asking again would repeat the same date, read recently enough.
    fn fresh(&self, wanted: NaiveDate, now: DateTime<Utc>) -> bool {
        if self.date != Some(wanted) {
            return false;
        }
        let Some(fetched_at) = self.fetched_at else {
            return false;
        };
        now.signed_duration_since(fetched_at)
            .to_std()
            .is_ok_and(|age| age < REFRESH_INTERVAL)
    }
}

/// The date an offset names on the exchange's calendar.
pub(crate) fn date_for(offset: u32, now: DateTime<Utc>) -> NaiveDate {
    let today = alpa_chart::et_date(now);
    today
        .checked_add_days(Days::new(u64::from(offset)))
        .unwrap_or(today)
}

/// Read the ex-date the panel is pointed at.
pub(crate) fn request(state: &Rc<RefCell<AppState>>, force: bool) {
    let options = state.borrow().core.options.clone();
    let monitor = state.borrow().core.network.clone();
    let guest = crate::research::webull_capability("earnings");
    if !guest && crate::gui::alt_sources::alpaca(&options, &monitor).is_err() {
        let mut st = state.borrow_mut();
        st.calendar.dividends.loading = false;
        st.calendar.dividends.error = Some(
            "The U.S. dividend calendar needs Alpaca credentials or ALPA_WEBULL=earnings"
                .to_string(),
        );
        drop(st);
        super::calendar_us::notify();
        return;
    }
    let now = Utc::now();
    let (generation, date) = {
        let mut st = state.borrow_mut();
        let dividends = &mut st.calendar.dividends;
        let date = date_for(dividends.offset, now);
        // A forced read supersedes one still in flight.
        if !force && (dividends.loading || dividends.fresh(date, now)) {
            return;
        }
        (dividends.begin_request(), date)
    };
    super::calendar_us::notify();
    let (tx, rx) = async_channel::bounded::<Result<DividendRows, String>>(1);
    std::thread::spawn(move || {
        let outcome = alpa_webull::runtime().block_on(fetch(guest, &options, &monitor, date));
        tx.send_blocking(outcome).ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("dividend worker stopped before returning data".to_string()));
        let applied = state
            .borrow_mut()
            .calendar
            .dividends
            .apply(generation, outcome);
        if applied {
            super::calendar_us::notify();
        }
    });
}

/// Read one ex-date from the first provider that can answer.
async fn fetch(
    guest: bool,
    options: &alpa_client::ResolveOptions,
    monitor: &std::sync::Arc<alpa_client::NetworkMonitor>,
    date: NaiveDate,
) -> Result<DividendRows, String> {
    if guest {
        let window = alpa_webull::shared()
            .dividend_calendar(date)
            .await
            .map_err(|error| format!("U.S. dividend calendar failed: {error}"))?;
        return Ok(DividendRows::from_webull(window));
    }
    alpaca(options, monitor, date).await
}

/// The documented feed for one ex-date. Alpaca filters on the process date, so
/// the read is padded and the ex-date decides what belongs on the day.
async fn alpaca(
    options: &alpa_client::ResolveOptions,
    monitor: &std::sync::Arc<alpa_client::NetworkMonitor>,
    date: NaiveDate,
) -> Result<DividendRows, String> {
    let client = crate::gui::alt_sources::alpaca(options, monitor)?;
    let (from, to) = crate::gui::alt_sources::window(date, 45, 45);
    let page = client
        .corporate_actions_window(None, alpa_client::ActionKind::Dividend, from, to)
        .await
        .map_err(|error| format!("Alpaca dividend calendar failed: {error}"))?;
    let mut rows = page
        .actions
        .iter()
        .filter(|action| action.ex_date == date)
        .map(|action| DividendRow {
            symbol: action.symbol.clone(),
            name: String::new(),
            exchange: String::new(),
            listing: None,
            id: action.id.clone(),
            ex_date: action.ex_date,
            pay_date: action.pay_date,
            amount: action.rate,
            currency: Some("USD".to_string()),
            source: "Alpaca corporate actions",
        })
        .collect::<Vec<_>>();
    // The provider's id is the identity of a distribution, so a duplicated
    // page cannot show the same one twice.
    rows.sort_by(|left, right| {
        left.symbol
            .cmp(&right.symbol)
            .then_with(|| left.id.cmp(&right.id))
    });
    rows.dedup_by(|left, right| left.id == right.id);
    let complete = page.next_page_token.is_none();
    Ok(DividendRows {
        rows,
        date,
        fetched_at: Utc::now(),
        pages: 1,
        complete,
        stop: (!complete).then(|| "the provider had more pages than were read".to_string()),
        skipped: page.skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_webull::CalendarStop;

    fn dividend(symbol: &str, id: &str) -> DividendRow {
        DividendRow {
            symbol: symbol.to_string(),
            name: "Fixture Inc".to_string(),
            exchange: "NASDAQ".to_string(),
            listing: Some(913_256_135),
            id: id.to_string(),
            ex_date: "2026-12-28".parse().unwrap(),
            pay_date: Some("2027-01-13".parse().unwrap()),
            amount: Some(0.15),
            currency: Some("USD".to_string()),
            source: "Webull guest calendar",
        }
    }

    fn window(rows: Vec<DividendRow>, stopped: CalendarStop) -> DividendRows {
        DividendRows {
            rows,
            date: "2026-12-28".parse().unwrap(),
            fetched_at: Utc::now(),
            pages: 2,
            complete: stopped == CalendarStop::EmptyPage,
            stop: (stopped != CalendarStop::EmptyPage).then(|| stopped.label()),
            skipped: 0,
        }
    }

    #[test]
    fn a_day_replaces_the_previous_one_and_records_the_date() {
        let mut state = DividendsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(vec![dividend("MU", "1")], CalendarStop::EmptyPage))
        ));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.date, Some("2026-12-28".parse().unwrap()));
        assert!(state.complete);
        assert!(state.stop.is_none());
    }

    #[test]
    fn an_older_date_cannot_replace_a_newer_one() {
        let mut state = DividendsState::default();
        let old = state.begin_request();
        state.set_offset(1);
        let new = state.begin_request();
        assert!(!state.apply(
            old,
            Ok(window(vec![dividend("MU", "1")], CalendarStop::EmptyPage))
        ));
        assert!(state.rows.is_empty());
        assert!(state.loading);
        assert!(state.apply(new, Ok(window(Vec::new(), CalendarStop::EmptyPage))));
        assert!(!state.loading);
    }

    #[test]
    fn a_new_day_drops_rows_of_the_old_one() {
        let mut state = DividendsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(vec![dividend("MU", "1")], CalendarStop::EmptyPage))
        ));
        state.set_offset(2);
        assert!(state.rows.is_empty());
        assert!(state.date.is_none());
        assert_eq!(state.offset, 2);
        assert_eq!(DAY_CHOICES, [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_capped_day_keeps_its_rows_and_names_the_budget() {
        let mut state = DividendsState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(window(vec![dividend("MU", "1")], CalendarStop::PageCap(12)))
        ));
        assert_eq!(state.rows.len(), 1);
        assert!(!state.complete);
        assert!(state.stop.as_deref().unwrap_or("").contains("12-page cap"));
    }
}
