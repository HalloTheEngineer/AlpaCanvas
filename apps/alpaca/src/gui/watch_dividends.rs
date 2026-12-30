//! Next dividend ex-date per watchlist symbol from Webull's guest calendar.
//!
//! The calendar is anonymous and undocumented, so a failure keeps the last
//! good dates visible and is reported separately. Nothing here changes prices,
//! scores, or the watchlist columns; the data exists to schedule reminders.

use crate::gui::watchlist_rows;
use crate::gui::AppState;
use gtk4::glib;
use std::cell::RefCell;
use std::rc::Rc;

use alpa_webull::ActionKind;
use chrono::{DateTime, Days, NaiveDate, Utc};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// A reminder needs an ex-date fetched recently enough to trust; a moved date
/// beyond this window suppresses the reminder instead of announcing it.
pub(crate) const REMINDER_MAX_AGE: Duration = Duration::from_secs(48 * 60 * 60);
const SYMBOL_CHECK_INTERVAL: Duration = Duration::from_secs(5 * 60);
const LOOKAHEAD_DAYS: u64 = 90;
const LOOKBACK_DAYS: u64 = 1;
const MAX_SYMBOLS: usize = 120;

/// The next cash dividend for one symbol.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DividendInfo {
    pub(crate) symbol: String,
    /// The provider that supplied this date, named wherever it is shown.
    pub(crate) source: &'static str,
    pub(crate) ticker_id: u64,
    pub(crate) id: String,
    pub(crate) ex_date: NaiveDate,
    pub(crate) amount: Option<f64>,
    pub(crate) currency: Option<String>,
    pub(crate) fetched_at: DateTime<Utc>,
}

impl DividendInfo {
    /// Cached dates are kept as context, but only a recent fetch is
    /// trustworthy enough to announce.
    pub(crate) fn can_remind(&self, now: DateTime<Utc>) -> bool {
        now.signed_duration_since(self.fetched_at)
            .to_std()
            .is_ok_and(|age| age < REMINDER_MAX_AGE)
    }

    pub(crate) fn cash_label(&self) -> String {
        match (self.amount, self.currency.as_deref()) {
            (Some(amount), Some(currency)) => format!("{currency} {amount:.2}"),
            (Some(amount), None) => format!("{amount:.2}"),
            (None, _) => "amount n/a".to_string(),
        }
    }
}

/// Cached next dividend keyed by uppercase symbol.
/// A split announcement, kept for display only. Reminders never use it: a
/// revised date or ratio cannot yet be linked back to the same event.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SplitInfo {
    pub(crate) symbol: String,
    /// The provider that supplied this date, named wherever it is shown.
    pub(crate) source: &'static str,
    pub(crate) ticker_id: u64,
    pub(crate) id: String,
    pub(crate) effective_date: NaiveDate,
    pub(crate) ratio_new: Option<f64>,
    pub(crate) ratio_old: Option<f64>,
    pub(crate) fetched_at: DateTime<Utc>,
}

impl SplitInfo {
    /// The provider's ratio, or a plain statement that it did not supply one.
    pub(crate) fn ratio_label(&self) -> String {
        match (self.ratio_new, self.ratio_old) {
            (Some(new), Some(old)) if old != 0.0 => format!("{new}:{old}"),
            _ => "ratio n/a".to_string(),
        }
    }
}

/// One calendar refresh: dividends and splits from the same window.
#[derive(Default)]
pub(crate) struct CalendarFetch {
    pub(crate) dividends: Vec<(String, DividendInfo)>,
    pub(crate) splits: Vec<(String, SplitInfo)>,
    /// A split failure is reported without discarding dividends, because only
    /// the dividend pass feeds reminders.
    pub(crate) split_error: Option<String>,
}

#[derive(Default)]
pub(crate) struct DividendState {
    pub(crate) next: HashMap<String, DividendInfo>,
    /// Upcoming splits by symbol. Displayed, never reminded.
    pub(crate) splits: HashMap<String, SplitInfo>,
    /// Why the split pass failed, if it did. Dividends keep working.
    pub(crate) split_error: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) updated: Option<DateTime<Utc>>,
    pub(crate) loading: bool,
    /// Incremented per request so late workers cannot replace newer data.
    pub(crate) generation: u64,
}

impl DividendState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    /// Apply a refresh. `watched` is the watchlist as it stands now: a symbol
    /// removed while the request ran is dropped instead of returning as a
    /// reminder for something the user no longer follows.
    fn apply(
        &mut self,
        generation: u64,
        result: Result<CalendarFetch, String>,
        watched: &HashSet<String>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match result {
            Ok(entries) => {
                self.next = entries
                    .dividends
                    .into_iter()
                    .filter(|(symbol, _)| watched.contains(symbol))
                    .collect();
                self.splits = entries
                    .splits
                    .into_iter()
                    .filter(|(symbol, _)| watched.contains(symbol))
                    .collect();
                self.split_error = entries.split_error;
                self.updated = Some(Utc::now());
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }

    /// Dividends a reminder may announce right now: recent enough to trust.
    pub(crate) fn reminder_candidates(
        &self,
        now: DateTime<Utc>,
    ) -> Vec<(String, u64, String, NaiveDate)> {
        self.next
            .values()
            .filter(|info| info.can_remind(now))
            .map(|info| {
                (
                    info.symbol.clone(),
                    info.ticker_id,
                    info.id.clone(),
                    info.ex_date,
                )
            })
            .collect()
    }

    fn is_fresh(&self, interval: Duration) -> bool {
        self.updated.is_some_and(|at| {
            Utc::now()
                .signed_duration_since(at)
                .to_std()
                .is_ok_and(|age| age < interval)
        })
    }
}

thread_local! {
    static LAST: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    /// Views that mirror the dates, such as the Calendar tab.
    static LISTENERS: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Replace the set of views watching the dates.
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

/// Install the periodic refresh. Webull must be opted into, and dividends
/// alone do not turn it on: the earnings capability enables this clock.
pub(crate) fn install(state: &Rc<RefCell<AppState>>) {
    if !available(state) {
        return;
    }
    request(state, true);
    let state = state.clone();
    glib::timeout_add_local(SYMBOL_CHECK_INTERVAL, move || {
        request(&state, false);
        glib::ControlFlow::Continue
    });
}

/// Refresh when the watchlist symbol set changed or the cache went stale.
pub(crate) fn request(state: &Rc<RefCell<AppState>>, force: bool) {
    if !available(state) {
        return;
    }
    let options = state.borrow().core.options.clone();
    let monitor = state.borrow().core.network.clone();
    let symbols = {
        let state = state.borrow();
        let mut symbols = watchlist_rows::watchlist_union(&state.watchlist.lists)
            .into_iter()
            .map(|symbol| symbol.trim().to_ascii_uppercase())
            .filter(|symbol| !symbol.is_empty())
            .collect::<Vec<_>>();
        symbols.sort();
        symbols.dedup();
        symbols.truncate(MAX_SYMBOLS);
        symbols
    };
    if symbols.is_empty() {
        let mut st = state.borrow_mut();
        st.calendar.watch_dividends.next.clear();
        st.calendar.watch_dividends.error = None;
        return;
    }
    let unchanged = LAST.with(|slot| slot.borrow().as_deref() == Some(symbols.as_slice()));
    let (fresh, loading) = {
        let st = state.borrow();
        (
            st.calendar.watch_dividends.is_fresh(REFRESH_INTERVAL),
            st.calendar.watch_dividends.loading,
        )
    };
    if !force && unchanged && (fresh || loading) {
        return;
    }
    LAST.with(|slot| *slot.borrow_mut() = Some(symbols.clone()));
    let generation = state.borrow_mut().calendar.watch_dividends.begin_request();
    notify();
    let (tx, rx) = async_channel::bounded(1);
    let worker = std::thread::Builder::new()
        .name("alpa-watch-dividends".into())
        .spawn(move || {
            let outcome = alpa_webull::runtime().block_on(fetch(&symbols, &options, &monitor));
            let _ = tx.send_blocking(outcome);
        });
    if worker.is_err() {
        let watched = watched_symbols(state);
        state.borrow_mut().calendar.watch_dividends.apply(
            generation,
            Err("dividend worker unavailable".to_string()),
            &watched,
        );
        notify();
        return;
    }
    let state = state.clone();
    glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("dividend worker stopped before returning data".to_string()));
        // The watchlist may have changed while the request ran, so the answer is
        // filtered against the symbols followed now, not the ones asked about.
        let watched = watched_symbols(&state);
        state
            .borrow_mut()
            .calendar
            .watch_dividends
            .apply(generation, outcome, &watched);
        notify();
    });
}

/// The watchlist symbols as they stand now, uppercased.
fn watched_symbols(state: &Rc<RefCell<AppState>>) -> HashSet<String> {
    let state = state.borrow();
    watchlist_rows::watchlist_union(&state.watchlist.lists)
        .into_iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
        .collect()
}

/// Whether any provider can answer: the guest calendar by opt-in, or Alpaca
/// with resolved credentials.
fn available(state: &Rc<RefCell<AppState>>) -> bool {
    if crate::research::webull_capability("earnings") {
        return true;
    }
    alpa_client::Auth::resolve(&state.borrow().core.options).is_ok()
}

async fn fetch(
    symbols: &[String],
    options: &alpa_client::ResolveOptions,
    monitor: &std::sync::Arc<alpa_client::NetworkMonitor>,
) -> Result<CalendarFetch, String> {
    if crate::research::webull_capability("earnings") {
        webull(symbols).await
    } else {
        alpaca(symbols, options, monitor).await
    }
}

/// The documented corporate-action feed, filtered to the watchlist.
async fn alpaca(
    symbols: &[String],
    options: &alpa_client::ResolveOptions,
    monitor: &std::sync::Arc<alpa_client::NetworkMonitor>,
) -> Result<CalendarFetch, String> {
    let client = crate::gui::alt_sources::alpaca(options, monitor)?;
    // Ex-dates are exchange-local, so the window uses the market date.
    let today = alpa_chart::et_date(Utc::now());
    let (start, end) = crate::gui::alt_sources::window(today, LOOKBACK_DAYS, LOOKAHEAD_DAYS);
    let dividends = client
        .corporate_actions_window(Some(symbols), alpa_client::ActionKind::Dividend, start, end)
        .await
        .map_err(|error| format!("Alpaca dividend calendar failed: {error}"))?;
    let (splits, split_error) = match client
        .corporate_actions_window(Some(symbols), alpa_client::ActionKind::Split, start, end)
        .await
    {
        Ok(page) => (page, None),
        Err(error) => (
            alpa_client::CorporateActionsPage {
                actions: Vec::new(),
                skipped: 0,
                next_page_token: None,
            },
            Some(format!("Alpaca split calendar failed: {error}")),
        ),
    };
    let fetched_at = Utc::now();
    let mut fetch = CalendarFetch {
        split_error,
        ..CalendarFetch::default()
    };
    let source = "Alpaca corporate actions";
    let mut next_dividend: std::collections::BTreeMap<String, &alpa_client::CorporateAction> =
        Default::default();
    for action in &dividends.actions {
        if action.ex_date < today {
            continue;
        }
        next_dividend
            .entry(action.symbol.clone())
            .and_modify(|held| {
                if action.ex_date < held.ex_date {
                    *held = action;
                }
            })
            .or_insert(action);
    }
    for (symbol, action) in next_dividend {
        fetch.dividends.push((
            symbol.clone(),
            DividendInfo {
                symbol,
                source,
                // Alpaca names no listing id; the action id is the identity.
                ticker_id: 0,
                id: action.id.clone(),
                ex_date: action.ex_date,
                amount: action.rate,
                currency: Some("USD".to_string()),
                fetched_at,
            },
        ));
    }
    let mut next_split: std::collections::BTreeMap<String, &alpa_client::CorporateAction> =
        Default::default();
    for action in &splits.actions {
        if action.ex_date < today {
            continue;
        }
        next_split
            .entry(action.symbol.clone())
            .and_modify(|held| {
                if action.ex_date < held.ex_date {
                    *held = action;
                }
            })
            .or_insert(action);
    }
    for (symbol, action) in next_split {
        fetch.splits.push((
            symbol.clone(),
            SplitInfo {
                symbol,
                source,
                ticker_id: 0,
                id: action.id.clone(),
                effective_date: action.ex_date,
                ratio_new: action.new_rate,
                ratio_old: action.old_rate,
                fetched_at,
            },
        ));
    }
    Ok(fetch)
}

/// The opt-in guest calendar.
async fn webull(symbols: &[String]) -> Result<CalendarFetch, String> {
    let client = alpa_webull::shared();
    let mut instruments = Vec::new();
    for symbol in symbols {
        match client.resolution(symbol).await {
            Ok(resolution) => {
                if let Some(instrument) = resolution.instrument {
                    instruments.push(instrument);
                } else if resolution.is_ambiguous() {
                    tracing::warn!(%symbol, "ambiguous Webull listing; dividend skipped");
                }
            }
            Err(error) => return Err(format!("symbol lookup failed: {error}")),
        }
    }
    if instruments.is_empty() {
        return Ok(CalendarFetch::default());
    }
    // Ex-dates are exchange-local, so the query window uses the market date.
    let today = alpa_chart::et_date(Utc::now());
    let start = today
        .checked_sub_days(Days::new(LOOKBACK_DAYS))
        .unwrap_or(today);
    let end = today
        .checked_add_days(Days::new(LOOKAHEAD_DAYS))
        .unwrap_or(today);
    // The two kinds are separate requests on purpose: only dividends feed the
    // reminder path, so a split failure must not cost the dividend dates.
    let (grouped, fetched_at) = client
        .corporate_actions_many(&instruments, start, end, &[ActionKind::Dividend])
        .await
        .map_err(|error| format!("dividend calendar failed: {error}"))?;
    let (split_grouped, split_fetched_at, split_error) = match client
        .corporate_actions_many(&instruments, start, end, &[ActionKind::Split])
        .await
    {
        Ok((grouped, fetched_at)) => (grouped, fetched_at, None),
        Err(error) => (
            Default::default(),
            fetched_at,
            Some(format!("split calendar failed: {error}")),
        ),
    };
    let mut fetch = CalendarFetch {
        split_error,
        ..CalendarFetch::default()
    };
    for instrument in instruments {
        let symbol = instrument.symbol.to_ascii_uppercase();
        // Dividends and splits are looked up independently: a listing with a
        // split and no dividend still gets its split date.
        let next = grouped
            .get(&instrument.ticker_id)
            .into_iter()
            .flatten()
            .filter(|action| action.kind == ActionKind::Dividend && action.ex_date >= start)
            .min_by_key(|action| action.ex_date);
        if let Some(next) = next {
            fetch.dividends.push((
                symbol.clone(),
                DividendInfo {
                    symbol: symbol.clone(),
                    source: "Webull guest calendar",
                    ticker_id: instrument.ticker_id,
                    id: next.id.clone(),
                    ex_date: next.ex_date,
                    amount: next.amount,
                    currency: next.currency.clone(),
                    fetched_at,
                },
            ));
        }
        let split = split_grouped
            .get(&instrument.ticker_id)
            .into_iter()
            .flatten()
            .filter(|action| action.kind == ActionKind::Split && action.ex_date >= start)
            .min_by_key(|action| action.ex_date);
        if let Some(split) = split {
            fetch.splits.push((
                symbol.clone(),
                SplitInfo {
                    symbol,
                    source: "Webull guest calendar",
                    ticker_id: instrument.ticker_id,
                    id: split.id.clone(),
                    effective_date: split.ex_date,
                    ratio_new: split.ratio_new,
                    ratio_old: split.ratio_old,
                    fetched_at: split_fetched_at,
                },
            ));
        }
    }
    Ok(fetch)
}

/// Inject one near-term dividend for the developer smoke checks.
pub(crate) fn dev_inject(state: &Rc<RefCell<AppState>>) -> bool {
    let mut st = state.borrow_mut();
    let Some(symbol) = watchlist_rows::watchlist_union(&st.watchlist.lists)
        .first()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
    else {
        return false;
    };
    let ex_date = alpa_chart::et_date(Utc::now()) + chrono::Duration::days(2);
    st.calendar.watch_dividends.next.insert(
        symbol.clone(),
        DividendInfo {
            symbol,
            source: "Webull guest calendar",
            ticker_id: 1,
            id: "dev-dividend".to_string(),
            ex_date,
            amount: Some(0.27),
            currency: Some("USD".to_string()),
            fetched_at: Utc::now(),
        },
    );
    true
}

/// Snapshot for the developer status action.
pub(crate) fn status_json(state: &Rc<RefCell<AppState>>) -> serde_json::Value {
    let state = state.borrow();
    let mut next = serde_json::Map::new();
    for (symbol, info) in &state.calendar.watch_dividends.next {
        next.insert(
            symbol.clone(),
            serde_json::json!({
                "id": info.id,
                "ticker_id": info.ticker_id,
                "ex_date": info.ex_date.to_string(),
                "amount": info.amount,
                "currency": info.currency,
            }),
        );
    }
    serde_json::json!({
        "enabled": state.alerts.dividend_reminders.enabled,
        "lead": state.alerts.dividend_reminders.lead.label(),
        "lead_days": state.alerts.dividend_reminders.lead.days(),
        "total": state.alerts.reminders.len(),
        "next": next,
        "error": state.calendar.watch_dividends.error,
        "loading": state.calendar.watch_dividends.loading,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(fetched_at: DateTime<Utc>) -> DividendInfo {
        DividendInfo {
            symbol: "AAPL".to_string(),
            source: "Webull guest calendar",
            ticker_id: 913_256_135,
            id: "42153566".to_string(),
            ex_date: "2026-11-12".parse().unwrap(),
            amount: Some(0.27),
            currency: Some("USD".to_string()),
            fetched_at,
        }
    }

    #[test]
    fn a_stale_fetch_cannot_drive_a_reminder() {
        let now = Utc::now();
        assert!(info(now).can_remind(now));
        let stale = info(now - chrono::Duration::hours(49));
        assert!(!stale.can_remind(now));
        assert_eq!(info(now).cash_label(), "USD 0.27");
    }

    #[test]
    fn candidates_skip_stale_dates() {
        let now = Utc::now();
        let mut state = DividendState::default();
        state
            .next
            .insert("AAPL".to_string(), info(now - chrono::Duration::hours(60)));
        let mut fresh = info(now);
        fresh.symbol = "NVDA".to_string();
        state.next.insert("NVDA".to_string(), fresh);
        let candidates = state.reminder_candidates(now);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].0, "NVDA");
        assert_eq!(candidates[0].1, 913_256_135);
        assert_eq!(candidates[0].2, "42153566");
        assert_eq!(candidates[0].3.to_string(), "2026-11-12");
    }

    fn watched(symbols: &[&str]) -> HashSet<String> {
        symbols.iter().map(|symbol| symbol.to_string()).collect()
    }

    fn dividends(entries: Vec<(String, DividendInfo)>) -> CalendarFetch {
        CalendarFetch {
            dividends: entries,
            splits: Vec::new(),
            split_error: None,
        }
    }

    #[test]
    fn a_split_only_listing_still_gets_its_split_date() {
        let now = Utc::now();
        let mut state = DividendState::default();
        let generation = state.begin_request();
        let fetch = CalendarFetch {
            dividends: Vec::new(),
            splits: vec![(
                "NVDA".to_string(),
                SplitInfo {
                    source: "Webull guest calendar",
                    symbol: "NVDA".to_string(),
                    ticker_id: 913_257_561,
                    id: "split-2027-01-05-10-1".to_string(),
                    effective_date: "2027-01-05".parse().unwrap(),
                    ratio_new: Some(10.0),
                    ratio_old: Some(1.0),
                    fetched_at: now,
                },
            )],
            split_error: None,
        };
        assert!(state.apply(generation, Ok(fetch), &watched(&["NVDA"])));
        assert!(state.next.is_empty());
        assert_eq!(state.splits.len(), 1);
        assert_eq!(state.splits["NVDA"].ratio_label(), "10:1");
    }

    #[test]
    fn a_split_error_keeps_dividends_and_their_reminders() {
        let now = Utc::now();
        let mut state = DividendState::default();
        let generation = state.begin_request();
        let mut fetch = dividends(vec![("AAPL".to_string(), info(now))]);
        fetch.split_error = Some("split calendar failed: HTTP 500".to_string());
        assert!(state.apply(generation, Ok(fetch), &watched(&["AAPL"])));
        assert_eq!(state.next.len(), 1);
        assert_eq!(state.reminder_candidates(now).len(), 1);
        assert_eq!(
            state.split_error.as_deref(),
            Some("split calendar failed: HTTP 500")
        );
        // A later success clears the split error without touching dividends.
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(dividends(vec![("AAPL".to_string(), info(now))])),
            &watched(&["AAPL"]),
        ));
        assert!(state.split_error.is_none());
    }

    #[test]
    fn a_fresh_response_replaces_dates_and_drops_removed_symbols() {
        let now = Utc::now();
        let mut state = DividendState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(dividends(vec![
                ("AAPL".to_string(), info(now)),
                (
                    "MSFT".to_string(),
                    DividendInfo {
                        symbol: "MSFT".to_string(),
                        ticker_id: 913_256_137,
                        id: "99000001".to_string(),
                        ..info(now)
                    }
                ),
            ])),
            &watched(&["AAPL", "MSFT"]),
        ));
        assert_eq!(state.reminder_candidates(now).len(), 2);

        // A later response moves AAPL's ex-date and no longer lists MSFT.
        let mut moved = info(now);
        moved.ex_date = "2026-11-19".parse().unwrap();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(dividends(vec![("AAPL".to_string(), moved)])),
            &watched(&["AAPL"]),
        ));
        let candidates = state.reminder_candidates(now);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].0, "AAPL");
        assert_eq!(candidates[0].3.to_string(), "2026-11-19");
        assert!(!state.next.contains_key("MSFT"));
    }

    #[test]
    fn a_symbol_removed_while_the_refresh_ran_gets_no_reminder() {
        let now = Utc::now();
        let mut state = DividendState::default();
        let generation = state.begin_request();
        // The request asked about AAPL and MSFT; MSFT was removed meanwhile.
        assert!(state.apply(
            generation,
            Ok(dividends(vec![
                ("AAPL".to_string(), info(now)),
                (
                    "MSFT".to_string(),
                    DividendInfo {
                        symbol: "MSFT".to_string(),
                        ..info(now)
                    }
                ),
            ])),
            &watched(&["AAPL"]),
        ));
        assert_eq!(state.next.keys().cloned().collect::<Vec<_>>(), vec!["AAPL"]);
        assert_eq!(state.reminder_candidates(now).len(), 1);
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_dates_and_reports_it() {
        let mut state = DividendState::default();
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Ok(dividends(vec![("AAPL".to_string(), info(Utc::now()))])),
            &watched(&["AAPL"]),
        ));
        assert!(state.error.is_none());
        let generation = state.begin_request();
        assert!(state.apply(
            generation,
            Err("calendar failed".to_string()),
            &watched(&["AAPL"]),
        ));
        // The dates stay available as context; the failure is separate.
        assert_eq!(state.next.len(), 1);
        assert_eq!(state.error.as_deref(), Some("calendar failed"));
        assert!(!state.loading);
    }

    #[test]
    fn a_late_worker_cannot_replace_newer_data() {
        let mut state = DividendState::default();
        let old = state.begin_request();
        let new = state.begin_request();
        assert!(!state.apply(
            old,
            Ok(dividends(vec![("AAPL".to_string(), info(Utc::now()))])),
            &watched(&["AAPL"]),
        ));
        assert!(state.next.is_empty());
        assert!(state.apply(new, Ok(CalendarFetch::default()), &watched(&["AAPL"])));
    }
}
