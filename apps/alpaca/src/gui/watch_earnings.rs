//! Next scheduled earnings per watchlist symbol from Webull's guest calendar.
//!
//! The calendar is anonymous and undocumented, so a failure keeps the last
//! good dates visible and reports the problem separately. Nothing here feeds
//! the chart, alerts on price, or any research score.

use crate::gui::app::WatchRows;
use crate::gui::watch_sort_automatic;
use crate::gui::watchlist_rows::watchlist_union;
use crate::gui::{AppState, WatchListUi};
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use chrono::{DateTime, Days, NaiveDate, Utc};
use std::collections::HashMap;
use std::time::Duration;

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// A reminder needs a schedule fetched recently enough to trust. The regular
/// refresh is far inside this window; a failed refresh beyond it suppresses the
/// reminder instead of announcing a date that may have moved.
pub(crate) const REMINDER_MAX_AGE: Duration = Duration::from_secs(48 * 60 * 60);
const SYMBOL_CHECK_INTERVAL: Duration = Duration::from_secs(5 * 60);
const LOOKBACK_DAYS: u64 = 7;
const LOOKAHEAD_DAYS: u64 = 400;
const MAX_SYMBOLS: usize = 120;

/// The next scheduled report for one symbol.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EarningsInfo {
    /// The provider that supplied this date, named in the tooltip.
    pub(crate) source: &'static str,
    pub(crate) label: String,
    pub(crate) release_date: NaiveDate,
    pub(crate) release_at: Option<DateTime<Utc>>,
    pub(crate) eps_estimate: Option<f64>,
    pub(crate) revenue_estimate: Option<f64>,
    pub(crate) estimate_date: Option<NaiveDate>,
    pub(crate) fetched_at: DateTime<Utc>,
}

/// Whether an event is still ahead of the viewer, exchange-local.
///
/// The date is the fact this rests on. A provider also attaches figures to
/// quarters it has not reported (Finnhub fills `epsActual` with a placeholder),
/// so "has an actual" is only evidence for a report dated today. Treating it as
/// evidence for a future date deleted whole quarters and left the next report
/// looking months away.
pub(crate) fn is_upcoming(
    date: chrono::NaiveDate,
    released_at: Option<DateTime<Utc>>,
    reported: bool,
    now: DateTime<Utc>,
) -> bool {
    let today = alpa_chart::et_date(now);
    if date < today {
        return false;
    }
    if date > today {
        // A date still ahead is upcoming whatever figures came with it.
        return true;
    }
    match released_at {
        Some(at) => at > now,
        // Today with no stated time: the provider's figures decide, and
        // without them the day is still open.
        None => !reported,
    }
}

impl EarningsInfo {
    /// Compact column text. Only upcoming dates reach this column, so a month and
    /// day is unambiguous; the tooltip carries the year.
    pub(crate) fn short_date(&self) -> String {
        self.release_date.format("%b %-d").to_string()
    }

    pub(crate) fn tooltip(&self, symbol: &str) -> String {
        let mut lines = vec![
            format!("{symbol} · {} earnings", self.label),
            match self.release_at {
                Some(at) => format!(
                    "{} · release {}",
                    self.release_date.format("%a %d %b %Y"),
                    at.format("%H:%M UTC")
                ),
                None => format!(
                    "{} · release time not confirmed",
                    self.release_date.format("%a %d %b %Y")
                ),
            },
        ];
        let eps = self
            .eps_estimate
            .map(|value| format!("EPS {value:+.2}"))
            .unwrap_or_else(|| "EPS n/a".to_string());
        let revenue = self
            .revenue_estimate
            .map(|value| format!("revenue ${:.1}M", value / 1e6))
            .unwrap_or_else(|| "revenue n/a".to_string());
        lines.push(format!("Estimate {eps} · {revenue}"));
        if let Some(date) = self.estimate_date {
            lines.push(format!("Estimate updated {date}"));
        }
        lines.push(format!(
            "Source: {} · fetched {} ({})",
            self.source,
            self.fetched_at.format("%Y-%m-%d %H:%M UTC"),
            self.age_label()
        ));
        lines.join("\n")
    }

    /// Human age of the fetch, so a stale schedule is visible in the tooltip.
    pub(crate) fn age_label(&self) -> String {
        let age = Utc::now().signed_duration_since(self.fetched_at);
        let hours = age.num_hours();
        match hours {
            h if h < 1 => "just now".to_string(),
            h if h < 48 => format!("{h}h ago"),
            _ => format!("{}d ago", age.num_days()),
        }
    }

    /// Cached dates are kept as context, but the regular refresh is expected
    /// well inside the reminder window; older data is not announced.
    pub(crate) fn can_remind(&self, now: DateTime<Utc>) -> bool {
        now.signed_duration_since(self.fetched_at)
            .to_std()
            .is_ok_and(|age| age < REMINDER_MAX_AGE)
    }
}

/// Cached next-report dates keyed by uppercase symbol.
#[derive(Default)]
pub(crate) struct EarningsState {
    pub(crate) next: HashMap<String, EarningsInfo>,
    pub(crate) error: Option<String>,
    pub(crate) updated: Option<DateTime<Utc>>,
    pub(crate) loading: bool,
    /// Incremented per request so late workers cannot replace newer data.
    pub(crate) generation: u64,
}

impl EarningsState {
    pub(crate) fn info(&self, symbol: &str) -> Option<&EarningsInfo> {
        self.next.get(symbol)
    }

    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    fn apply(
        &mut self,
        generation: u64,
        result: Result<Vec<(String, EarningsInfo)>, String>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match result {
            Ok(entries) => {
                // A provider can answer with history. Only dates at or after the
                // exchange's today reach the column.
                let today = alpa_chart::et_date(Utc::now());
                self.next = entries
                    .into_iter()
                    .filter(|(_, info)| info.release_date >= today)
                    .collect();
                self.updated = Some(Utc::now());
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }

    pub(crate) fn is_fresh(&self, interval: Duration) -> bool {
        self.updated.is_some_and(|at| {
            Utc::now()
                .signed_duration_since(at)
                .to_std()
                .is_ok_and(|age| age < interval)
        })
    }
}

struct Pending {
    symbols: Vec<String>,
}

thread_local! {
    static LAST: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// Install the periodic refresh and an initial request for the open watchlists.
pub(crate) fn install(
    state: &Rc<RefCell<AppState>>,
    rows: &WatchRows,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
) {
    ROWS.with(|slot| *slot.borrow_mut() = Some(rows.clone()));
    REFRESH.with(|slot| {
        *slot.borrow_mut() = Some(Rc::new({
            let state = state.clone();
            let rows = rows.clone();
            let watches = watches.clone();
            move || request(&state, &rows, &watches, true)
        }));
    });
    DEV_INJECT.with(|slot| {
        *slot.borrow_mut() = Some(Rc::new({
            let state = state.clone();
            let rows = rows.clone();
            let watches = watches.clone();
            move || inject(&state, &rows, &watches)
        }));
    });
    {
        let state = state.clone();
        let rows = rows.clone();
        let watches = watches.clone();
        glib::timeout_add_local(SYMBOL_CHECK_INTERVAL, move || {
            request(&state, &rows, &watches, false);
            glib::ControlFlow::Continue
        });
    }
    request(state, rows, watches, true);
}

/// Fetch dates again, for example after a manual refresh.
pub(crate) fn refresh_soon() {
    REFRESH.with(|slot| {
        if let Some(callback) = slot.borrow().clone() {
            callback();
        }
    });
}

type RefreshCallback = Rc<dyn Fn()>;

thread_local! {
    static REFRESH: RefCell<Option<RefreshCallback>> = const { RefCell::new(None) };
    /// Views that mirror these dates, such as the Calendar tab. They repaint
    /// when a request starts and when it is applied, so they never poll.
    static LISTENERS: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Replace the set of views watching these dates.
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

/// Refresh when the strict set of symbols changed or the cache went stale.
pub(crate) fn request(
    state: &Rc<RefCell<AppState>>,
    rows: &WatchRows,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    force: bool,
) {
    let options = state.borrow().core.options.clone();
    let guest = crate::research::webull_capability("earnings");
    // Either provider can answer: the documented calendar works with the guest
    // capability off, so the dates are not a Webull-only feature.
    if !guest && !crate::gui::alt_sources::finnhub_configured(&options) {
        return;
    }
    let symbols = {
        let state = state.borrow();
        let mut symbols = watchlist_union(&state.watchlist.lists)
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
        {
            let mut st = state.borrow_mut();
            st.calendar.watch_earnings.next.clear();
            st.calendar.watch_earnings.error = None;
        }
        apply_rows(rows, state);
        return;
    }
    let unchanged = LAST.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|pending| pending.symbols == symbols)
    });
    let fresh = state
        .borrow()
        .calendar
        .watch_earnings
        .is_fresh(REFRESH_INTERVAL);
    if !force && unchanged && (fresh || state.borrow().calendar.watch_earnings.loading) {
        // Newly added rows still need the dates already in memory.
        apply_rows(rows, state);
        return;
    }
    LAST.with(|slot| {
        *slot.borrow_mut() = Some(Pending {
            symbols: symbols.clone(),
        })
    });

    let generation = state.borrow_mut().calendar.watch_earnings.begin_request();
    apply_rows(rows, state);
    notify();
    let (tx, rx) = async_channel::bounded(1);
    let worker = std::thread::Builder::new()
        .name("alpa-watch-earnings".into())
        .spawn(move || {
            let outcome = alpa_webull::runtime().block_on(fetch(&symbols, &options));
            let _ = tx.send_blocking(outcome);
        });
    if let Err(error) = worker {
        state.borrow_mut().calendar.watch_earnings.apply(
            generation,
            Err(format!("earnings worker unavailable: {error}")),
        );
        apply_rows(rows, state);
        notify();
        return;
    }
    let state = state.clone();
    let rows = rows.clone();
    let watches = watches.clone();
    glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("earnings worker stopped before returning data".to_string()));
        {
            let mut state = state.borrow_mut();
            if !state.calendar.watch_earnings.apply(generation, outcome) {
                return;
            }
        }
        apply_rows(&rows, &state);
        watch_sort_automatic::invalidate(&state, &watches);
        notify();
    });
}

/// Write the next earnings date into every visible row.
pub(crate) fn apply_rows(rows: &WatchRows, state: &Rc<RefCell<AppState>>) {
    let (next, error, loading) = {
        let state = state.borrow();
        (
            state.calendar.watch_earnings.next.clone(),
            state.calendar.watch_earnings.error.clone(),
            state.calendar.watch_earnings.loading,
        )
    };
    for entry in rows.borrow().values() {
        match next.get(&entry.symbol) {
            Some(info) => {
                entry.earnings.set_text(&info.short_date());
                let mut tooltip = info.tooltip(&entry.symbol);
                if let Some(error) = error.as_ref() {
                    tooltip.push_str(&format!("\nLast refresh failed: {error}"));
                }
                entry.earnings.set_tooltip_text(Some(&tooltip));
            }
            None => {
                entry.earnings.set_text("—");
                let tooltip = match (&error, loading) {
                    (Some(error), _) => Some(format!("Earnings calendar unavailable: {error}")),
                    (None, true) => Some("Loading the earnings calendar…".to_string()),
                    (None, false) => Some("No report scheduled yet".to_string()),
                };
                entry.earnings.set_tooltip_text(tooltip.as_deref());
            }
        }
    }
}

async fn fetch(
    symbols: &[String],
    options: &alpa_client::ResolveOptions,
) -> Result<Vec<(String, EarningsInfo)>, String> {
    if crate::research::webull_capability("earnings") {
        webull(symbols).await
    } else {
        finnhub(symbols, options).await
    }
}

/// The documented calendar: one market-wide request, filtered to the
/// watchlist. Estimates are Finnhub's adjusted basis, which is stated in the
/// tooltip rather than mixed with SEC GAAP actuals.
async fn finnhub(
    symbols: &[String],
    options: &alpa_client::ResolveOptions,
) -> Result<Vec<(String, EarningsInfo)>, String> {
    let service = crate::gui::alt_sources::finnhub(options)?;
    let now = Utc::now();
    let today = alpa_chart::et_date(now);
    let (start, end) = crate::gui::alt_sources::window(today, LOOKBACK_DAYS, LOOKAHEAD_DAYS);
    let rows = service
        .earnings_calendar_range(&start.to_string(), &end.to_string())
        .await
        .map_err(|error| format!("Finnhub calendar failed: {error}"))?;
    let fetched_at = now;
    let wanted = symbols
        .iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .collect::<std::collections::HashSet<_>>();
    let mut earliest: std::collections::BTreeMap<String, EarningsInfo> = Default::default();
    for row in rows {
        let symbol = row.symbol.trim().to_ascii_uppercase();
        if !wanted.contains(&symbol) {
            continue;
        }
        let Ok(date) = chrono::NaiveDate::parse_from_str(row.date.trim(), "%Y-%m-%d") else {
            continue;
        };
        // A reported row is history. A slot only decides anything for today:
        // a weekday morning slot on a future date has not happened yet.
        let today_row = date == today;
        if !is_upcoming(
            date,
            None,
            row.eps_actual.is_some()
                || (today_row && crate::gui::alt_sources::slot_passed(&row.hour, now)),
            now,
        ) {
            continue;
        }
        let period = match (row.year, row.quarter) {
            (Some(year), Some(quarter)) if quarter > 0 => format!("FY{year} Q{quarter}"),
            _ => "scheduled".to_string(),
        };
        let label = match crate::gui::alt_sources::slot_label(&row.hour) {
            Some(slot) => format!("{period} · {slot}"),
            None => period,
        };
        let candidate = EarningsInfo {
            source: "Finnhub earnings calendar (adjusted estimates)",
            label,
            release_date: date,
            release_at: None,
            eps_estimate: row.eps_estimate,
            revenue_estimate: row.revenue_estimate,
            estimate_date: None,
            fetched_at,
        };
        earliest
            .entry(symbol)
            .and_modify(|held| {
                if candidate.release_date < held.release_date {
                    *held = candidate.clone();
                }
            })
            .or_insert(candidate);
    }
    Ok(earliest.into_iter().collect())
}

/// The opt-in guest calendar.
async fn webull(symbols: &[String]) -> Result<Vec<(String, EarningsInfo)>, String> {
    let client = alpa_webull::shared();
    let mut instruments = Vec::new();
    for symbol in symbols {
        match client.resolution(symbol).await {
            Ok(resolution) => match resolution.instrument {
                Some(instrument) => instruments.push(instrument),
                // Two equally preferred listings cannot be told apart, so no
                // earnings date is shown rather than one for the wrong listing.
                None if resolution.is_ambiguous() => {
                    tracing::warn!(%symbol, "ambiguous Webull listing; earnings skipped");
                }
                None => {}
            },
            Err(error) => return Err(format!("symbol lookup failed: {error}")),
        }
    }
    if instruments.is_empty() {
        return Ok(Vec::new());
    }
    let today = Utc::now().date_naive();
    let start = today
        .checked_sub_days(Days::new(LOOKBACK_DAYS))
        .unwrap_or(today);
    let end = today
        .checked_add_days(Days::new(LOOKAHEAD_DAYS))
        .unwrap_or(today);
    let (grouped, fetched_at) = client
        .earnings_many(&instruments, start, end)
        .await
        .map_err(|error| format!("calendar request failed: {error}"))?;
    let mut entries = Vec::new();
    for instrument in instruments {
        let Some(events) = grouped.get(&instrument.ticker_id) else {
            continue;
        };
        let now = Utc::now();
        let next = events
            .iter()
            .filter(|event| is_upcoming(event.release_date, event.release_at, !event.upcoming, now))
            .min_by_key(|event| event.release_date);
        let Some(next) = next else {
            continue;
        };
        entries.push((
            instrument.symbol.to_ascii_uppercase(),
            EarningsInfo {
                source: "Webull guest calendar",
                label: next.period_label(),
                release_date: next.release_date,
                release_at: next.release_at,
                eps_estimate: next.estimated_eps,
                revenue_estimate: next.estimated_revenue,
                estimate_date: next.estimate_date,
                fetched_at,
            },
        ));
    }
    Ok(entries)
}

/// Snapshot for the developer status action.
pub(crate) fn status_json(state: &Rc<RefCell<AppState>>) -> serde_json::Value {
    let state = state.borrow();
    let now = Utc::now();
    let mut next = serde_json::Map::new();
    for (symbol, info) in &state.calendar.watch_earnings.next {
        next.insert(
            symbol.clone(),
            serde_json::json!({
                "label": info.label,
                "release_date": info.release_date.to_string(),
                "release_at": info.release_at,
                "eps_estimate": info.eps_estimate,
                "revenue_estimate": info.revenue_estimate,
                "estimate_date": info.estimate_date.map(|date| date.to_string()),
                "age_seconds": now.signed_duration_since(info.fetched_at).num_seconds(),
                "can_remind": info.can_remind(now),
            }),
        );
    }
    let labels = ROWS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|rows| {
                rows.borrow()
                    .values()
                    .map(|entry| (entry.symbol.clone(), entry.earnings.text().to_string()))
                    .collect::<std::collections::BTreeMap<_, _>>()
            })
            .unwrap_or_default()
    });
    let fired = state
        .alerts
        .reminders
        .iter()
        .take(3)
        .map(|event| {
            serde_json::json!({
                "symbol": event.symbol,
                "release_date": event.release_date.to_string(),
                "lead_days": event.lead_days,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "enabled": crate::research::webull_enabled(),
        "visible": crate::research::webull_earnings_visible(),
        "loading": state.calendar.watch_earnings.loading,
        "updated": state.calendar.watch_earnings.updated,
        "stale": !state.calendar.watch_earnings.is_fresh(REFRESH_INTERVAL),
        "error": state.calendar.watch_earnings.error,
        "next": next,
        "labels": labels,
        "reminders": {
            "enabled": state.alerts.earnings_reminders.enabled,
            "lead": state.alerts.earnings_reminders.lead,
            "fired": fired,
            "total": state.alerts.reminders.len(),
        },
    })
}

type DevInject = Rc<dyn Fn()>;

thread_local! {
    /// Rows are installed once so the developer status can report the rendered
    /// column text without threading them through every device hook.
    static ROWS: RefCell<Option<WatchRows>> = const { RefCell::new(None) };
}

thread_local! {
    static DEV_INJECT: RefCell<Option<DevInject>> = const { RefCell::new(None) };
}

/// Inject deterministic dates so offline smokes can exercise the column.
pub(crate) fn dev_inject() -> bool {
    let inject = DEV_INJECT.with(|slot| slot.borrow().clone());
    match inject {
        Some(inject) => {
            inject();
            true
        }
        None => false,
    }
}

fn inject(
    state: &Rc<RefCell<AppState>>,
    rows: &WatchRows,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
) {
    let today = Utc::now().date_naive();
    let symbols = {
        let state = state.borrow();
        watchlist_union(&state.watchlist.lists)
    };
    let mut entries = HashMap::new();
    for (index, symbol) in symbols.into_iter().enumerate() {
        // The first symbol is due today so an offline reminder check fires.
        let offset = (index as i64 * 13) % 60;
        let Some(release_date) = today.checked_add_days(Days::new(offset as u64)) else {
            continue;
        };
        entries.insert(
            symbol,
            EarningsInfo {
                source: "Webull guest calendar",
                label: "FY2026 Q4".to_string(),
                release_date,
                release_at: None,
                eps_estimate: Some(0.39),
                revenue_estimate: Some(399_880_670.0),
                estimate_date: Some(today),
                fetched_at: Utc::now(),
            },
        );
    }
    {
        let mut st = state.borrow_mut();
        st.calendar.watch_earnings.next = entries;
        st.calendar.watch_earnings.loading = false;
        st.calendar.watch_earnings.error = None;
        st.calendar.watch_earnings.updated = Some(Utc::now());
    }
    apply_rows(rows, state);
    watch_sort_automatic::invalidate(state, watches);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(release: &str) -> EarningsInfo {
        EarningsInfo {
            source: "Webull guest calendar",
            label: "FY2026 Q4".to_string(),
            release_date: NaiveDate::parse_from_str(release, "%Y-%m-%d").unwrap(),
            release_at: None,
            eps_estimate: Some(0.39),
            revenue_estimate: Some(399_880_670.0),
            estimate_date: Some(NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()),
            fetched_at: Utc::now(),
        }
    }

    #[test]
    fn only_a_report_still_ahead_counts_as_next() {
        let now = chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 12, 27, 15, 0, 0).unwrap();
        let day = |month: u32, day: u32| NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        // Yesterday is history even with no reported figures.
        assert!(!is_upcoming(day(12, 26), None, false, now));
        // Today without a time is still ahead; today with a past time is not.
        assert!(is_upcoming(day(12, 27), None, false, now));
        assert!(!is_upcoming(
            day(12, 27),
            Some(now - chrono::Duration::hours(1)),
            false,
            now
        ));
        // A future date is upcoming even when the provider stamped figures on
        // it: Finnhub does that for quarters it has not reported, and treating
        // it as history deleted the next two quarters.
        assert!(is_upcoming(day(12, 30), None, true, now));
        assert!(is_upcoming(day(12, 30), None, false, now));
        // Today is decided by what is known about the day itself.
        assert!(!is_upcoming(day(12, 27), None, true, now));
        assert!(is_upcoming(day(12, 27), None, false, now));
    }

    #[test]
    fn a_past_date_never_reaches_the_column() {
        let mut state = EarningsState::default();
        let generation = state.begin_request();
        let today = alpa_chart::et_date(Utc::now());
        let past = today - chrono::Duration::days(9);
        let future = today + chrono::Duration::days(9);
        let mut stale = info(&past.to_string());
        stale.release_date = past;
        assert!(state.apply(
            generation,
            Ok(vec![
                ("AAA".to_string(), stale),
                ("BBB".to_string(), info(&future.to_string())),
            ])
        ));
        assert!(!state.next.contains_key("AAA"), "a past date was shown");
        assert!(state.next.contains_key("BBB"));
    }

    #[test]
    fn short_dates_stay_compact_for_the_column() {
        assert_eq!(info("2027-02-24").short_date(), "Feb 24");
        assert_eq!(info("2026-12-30").short_date(), "Dec 30");
        // The year is in the tooltip, not the cell, so the column never clips.
        assert!(info("2027-02-24").tooltip("AAPL").contains("24 Feb 2027"));
    }

    #[test]
    fn tooltip_names_the_estimate_source_and_update_date() {
        let text = info("2027-02-24").tooltip("AAOI");
        assert!(text.contains("AAOI · FY2026 Q4 earnings"));
        assert!(text.contains("release time not confirmed"));
        assert!(text.contains("EPS +0.39"));
        assert!(text.contains("$399.9M"));
        assert!(text.contains("Estimate updated 2026-12-11"));
        assert!(text.contains("Webull guest calendar"));
    }

    #[test]
    fn a_cached_date_stops_driving_reminders_after_two_days() {
        let mut stale = info("2027-02-24");
        stale.fetched_at = Utc::now() - chrono::Duration::hours(49);
        assert!(!stale.can_remind(Utc::now()));
        assert_eq!(stale.age_label(), "2d ago");
        let fresh = info("2027-02-24");
        assert!(fresh.can_remind(Utc::now()));
        assert_eq!(fresh.age_label(), "just now");
    }

    #[test]
    fn the_tooltip_states_the_age_of_the_fetch() {
        let mut cached = info("2027-02-24");
        cached.fetched_at = Utc::now() - chrono::Duration::hours(5);
        let text = cached.tooltip("AAOI");
        assert!(text.contains("(5h ago)"), "{text}");
    }

    #[test]
    fn late_worker_cannot_replace_newer_data() {
        let mut state = EarningsState::default();
        let generation = state.begin_request();
        assert!(state.loading);
        let newer = state.begin_request();
        let result = Ok(vec![("AAOI".to_string(), info("2027-02-24"))]);
        assert!(!state.apply(generation, result.clone()));
        assert!(state.apply(newer, result));
        assert!(state.info("AAOI").is_some());
        assert!(!state.loading);
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_dates() {
        let mut state = EarningsState::default();
        let generation = state.begin_request();
        state.apply(
            generation,
            Ok(vec![("AAOI".to_string(), info("2027-02-24"))]),
        );
        let generation = state.begin_request();
        state.apply(generation, Err("offline".to_string()));
        assert!(state.info("AAOI").is_some());
        assert_eq!(state.error.as_deref(), Some("offline"));
    }
}
