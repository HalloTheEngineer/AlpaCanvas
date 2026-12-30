//! Earnings, dividend, and split markers on the price chart.
//!
//! The data is the anonymous Webull guest calendar, so every marker is
//! display-only: it never changes scores, signals, or fair value. A marker is
//! drawn only on the bar that carries its exchange-local date, so a scheduled
//! event is never attached to the latest candle.

use crate::gui::AppState;
use alpa_domain::Timeframe;
use chrono::Datelike;
use gtk4::glib;
use std::cell::RefCell;
use std::rc::Rc;

use alpa_webull::{ActionKind, CorporateAction, EarningsEvent};
use chrono::{DateTime, NaiveDate, Utc};
use std::collections::HashMap;
use std::time::Duration;

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// Announced actions and quarters are queried just beyond the charted range.
const LOOKAHEAD_DAYS: i64 = 400;

/// What a marker is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkerKind {
    Earnings,
    Dividend,
    Split,
}

impl MarkerKind {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Earnings => "earnings",
            Self::Dividend => "dividend",
            Self::Split => "split",
        }
    }
}

/// The figures behind a marker. Only the matching kind is present, so a split
/// can never be shown with an EPS or a dividend with a ratio.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MarkerBody {
    Earnings {
        fiscal_year: i32,
        fiscal_quarter: i32,
        reported: bool,
        actual_eps: Option<f64>,
    },
    Dividend {
        amount: Option<f64>,
        currency: Option<String>,
        pay_date: Option<NaiveDate>,
        plan: Option<String>,
    },
    Split {
        ratio: Option<String>,
        announced: Option<NaiveDate>,
    },
}

/// One event placed on a session date.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartMarker {
    pub(crate) id: String,
    pub(crate) date: NaiveDate,
    pub(crate) body: MarkerBody,
}

impl ChartMarker {
    pub(crate) fn kind(&self) -> MarkerKind {
        match self.body {
            MarkerBody::Earnings { .. } => MarkerKind::Earnings,
            MarkerBody::Dividend { .. } => MarkerKind::Dividend,
            MarkerBody::Split { .. } => MarkerKind::Split,
        }
    }

    /// True when the event has already happened and carries a result.
    pub(crate) fn reported(&self) -> bool {
        matches!(self.body, MarkerBody::Earnings { reported: true, .. })
    }

    /// Compact label drawn above the bar: Q3, D, or a split ratio.
    pub(crate) fn short_label(&self) -> String {
        match &self.body {
            MarkerBody::Earnings {
                fiscal_quarter: quarter,
                ..
            } => format!("Q{quarter}"),
            MarkerBody::Dividend { .. } => "D".to_string(),
            MarkerBody::Split {
                ratio: Some(ratio), ..
            } => ratio.clone(),
            MarkerBody::Split { ratio: None, .. } => "S".to_string(),
        }
    }

    /// Full label for hover text and status output.
    pub(crate) fn label(&self) -> String {
        match &self.body {
            MarkerBody::Earnings {
                fiscal_year,
                fiscal_quarter,
                ..
            } => format!("FY{fiscal_year} Q{fiscal_quarter}"),
            MarkerBody::Dividend { .. } => "Dividend".to_string(),
            MarkerBody::Split {
                ratio: Some(ratio), ..
            } => format!("Split {ratio}"),
            MarkerBody::Split { ratio: None, .. } => "Split".to_string(),
        }
    }

    /// Hover text: what happened, when, and how old the calendar is.
    pub(crate) fn detail(&self, fetched_at: DateTime<Utc>) -> String {
        let date = self.date.format("%a %d %b %Y");
        let fetch = fetched_at.format("%Y-%m-%d %H:%M UTC");
        match &self.body {
            MarkerBody::Earnings {
                reported,
                actual_eps,
                ..
            } => {
                let state = match (reported, actual_eps) {
                    (true, Some(eps)) => format!("reported · EPS {eps:+.2}"),
                    (true, None) => "reported".to_string(),
                    (false, _) => "scheduled".to_string(),
                };
                format!("{} · {state} · {date} · fetched {fetch}", self.label())
            }
            MarkerBody::Dividend {
                amount,
                currency,
                pay_date,
                ..
            } => {
                let cash = match (amount, currency.as_deref()) {
                    (Some(amount), Some(currency)) => format!("{currency} {amount:.2}/share"),
                    (Some(amount), None) => format!("{amount:.2}/share"),
                    (None, _) => "amount n/a".to_string(),
                };
                let pay = match pay_date {
                    Some(pay) => format!(" · pay {pay}"),
                    None => String::new(),
                };
                format!("{} {cash} · ex {date}{pay} · fetched {fetch}", self.label())
            }
            MarkerBody::Split { announced, .. } => {
                let announced = announced
                    .map(|date| format!(" · announced {date}"))
                    .unwrap_or_default();
                format!("{} · ex {date}{announced} · fetched {fetch}", self.label())
            }
        }
    }
}

/// Markers for one symbol, with the listing they describe and the fetch time
/// so the UI can age them.
#[derive(Clone, Debug)]
pub(crate) struct MarkerSet {
    pub(crate) markers: Vec<ChartMarker>,
    /// Webull listing the calendar was fetched for. A cached set is only
    /// reused while the chart still resolves to the same listing.
    pub(crate) ticker_id: u64,
    pub(crate) exchange: String,
    pub(crate) fetched_at: DateTime<Utc>,
    pub(crate) source: String,
}

impl MarkerSet {
    /// True when this set describes the listing the chart is showing.
    pub(crate) fn matches(&self, selected: Option<u64>) -> bool {
        selected.is_none_or(|ticker_id| self.ticker_id == ticker_id)
    }

    pub(crate) fn marker_on(&self, date: NaiveDate) -> Option<&ChartMarker> {
        self.markers.iter().find(|marker| marker.date == date)
    }

    /// The marker drawn on a bar with this exchange-local date. Daily bars
    /// need the exact session; weekly bars share the event's week.
    pub(crate) fn marker_for_bar(
        &self,
        timeframe: Timeframe,
        bar_date: NaiveDate,
    ) -> Option<&ChartMarker> {
        match timeframe {
            Timeframe::Day1 => self.marker_on(bar_date),
            Timeframe::Week1 => {
                let week = week_start(bar_date);
                self.markers
                    .iter()
                    .find(|marker| week_start(marker.date) == week)
            }
            _ => None,
        }
    }

    /// Developer-status view of the markers, used by the UI smokes.
    pub(crate) fn status_json(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.markers
                .iter()
                .map(|marker| {
                    let mut row = serde_json::Map::new();
                    row.insert("date".into(), marker.date.to_string().into());
                    row.insert("kind".into(), marker.kind().id().into());
                    row.insert("label".into(), marker.label().into());
                    row.insert("reported".into(), marker.reported().into());
                    let (eps, amount, ratio) = match &marker.body {
                        MarkerBody::Earnings { actual_eps, .. } => (*actual_eps, None, None),
                        MarkerBody::Dividend { amount, .. } => (None, *amount, None),
                        MarkerBody::Split { ratio, .. } => (None, None, ratio.clone()),
                    };
                    row.insert("actual_eps".into(), serde_json::json!(eps));
                    row.insert("amount".into(), serde_json::json!(amount));
                    row.insert("ratio".into(), serde_json::json!(ratio));
                    serde_json::Value::Object(row)
                })
                .collect(),
        )
    }
}

/// Cached chart markers keyed by uppercase symbol.
#[derive(Default)]
pub(crate) struct ChartEvents {
    sets: HashMap<String, MarkerSet>,
    /// Pending marker reads are invalidated when the chart leaves a listing.
    loading: HashMap<String, u64>,
    failed: HashMap<String, (String, DateTime<Utc>)>,
    /// Monotonic request counter. It is per symbol in effect, because a
    /// response is only accepted while its own entry is still the latest.
    requests: u64,
}

impl ChartEvents {
    pub(crate) fn cancel_pending(&mut self, symbol: &str) {
        self.loading.remove(symbol);
    }

    pub(crate) fn clear_failure(&mut self, symbol: &str) {
        self.failed.remove(symbol);
    }

    pub(crate) fn events(&self, symbol: &str) -> Option<&MarkerSet> {
        self.sets.get(&symbol.trim().to_ascii_uppercase())
    }

    /// Events only when they still belong to the listing the chart shows.
    pub(crate) fn events_for(&self, symbol: &str, listing: Option<u64>) -> Option<&MarkerSet> {
        let set = self.events(symbol)?;
        set.matches(listing).then_some(set)
    }

    /// Events for the listing the chart would use right now.
    pub(crate) fn current(&self, symbol: &str) -> Option<&MarkerSet> {
        let listing = crate::gui::search_webull::listing_for(symbol).map(|set| set.ticker_id);
        self.events_for(symbol, listing)
    }

    /// Detail text for the marker on a hovered bar, if it has one. The same
    /// placement rule as the drawing is used, so a midweek event shown on a
    /// Friday-stamped weekly bar also explains itself on hover.
    pub(crate) fn event_for_bar(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        bar: &alpa_domain::Bar,
    ) -> Option<String> {
        let set = self.current(symbol)?;
        let marker = set.marker_for_bar(timeframe, alpa_chart::et_date(bar.time))?;
        Some(marker.detail(set.fetched_at))
    }

    /// Install fixtures and suppress network requests for a test.
    pub(crate) fn inject(
        &mut self,
        symbol: &str,
        markers: Vec<ChartMarker>,
        fetched_at: DateTime<Utc>,
    ) {
        self.inject_for(symbol, 0, "fixture", markers, fetched_at);
    }

    /// Fixture with an explicit listing identity.
    pub(crate) fn inject_for(
        &mut self,
        symbol: &str,
        ticker_id: u64,
        exchange: &str,
        markers: Vec<ChartMarker>,
        fetched_at: DateTime<Utc>,
    ) {
        let symbol = symbol.trim().to_ascii_uppercase();
        self.loading.remove(&symbol);
        self.failed.remove(&symbol);
        self.sets.insert(
            symbol,
            MarkerSet {
                markers,
                ticker_id,
                exchange: exchange.to_string(),
                fetched_at,
                source: "fixture".to_string(),
            },
        );
    }

    /// A cached set is fresh only while it still describes the chosen listing.
    fn is_fresh(&self, symbol: &str, selected: Option<u64>) -> bool {
        self.sets.get(symbol).is_some_and(|set| {
            set.matches(selected)
                && Utc::now()
                    .signed_duration_since(set.fetched_at)
                    .to_std()
                    .is_ok_and(|age| age < REFRESH_INTERVAL)
        })
    }

    /// True when a request for this exact listing is already running.
    fn is_loading(&self, symbol: &str) -> bool {
        self.loading.contains_key(symbol)
    }

    fn recently_failed(&self, symbol: &str) -> bool {
        self.failed.get(symbol).is_some_and(|(_, at)| {
            Utc::now()
                .signed_duration_since(*at)
                .to_std()
                .is_ok_and(|age| age < RETRY_INTERVAL)
        })
    }

    /// Developer-status view: markers plus the identity they were fetched for.
    pub(crate) fn status_json(&self, symbol: &str) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        match self.current(symbol) {
            Some(set) => {
                map.insert("markers".into(), set.status_json());
                map.insert("source".into(), set.source.clone().into());
                map.insert("listing".into(), set.exchange.clone().into());
                map.insert("ticker_id".into(), set.ticker_id.into());
            }
            None => {
                map.insert("markers".into(), serde_json::Value::Array(Vec::new()));
            }
        }
        serde_json::Value::Object(map)
    }

    pub(crate) fn error(&self, symbol: &str) -> Option<&str> {
        self.failed
            .get(&symbol.trim().to_ascii_uppercase())
            .map(|(message, _)| message.as_str())
    }
}
/// Fetch markers for the selected symbol when the chart shows bars but no
/// recent calendar is cached. Failures back off instead of retrying per repaint.
pub(crate) fn ensure(state: &Rc<RefCell<AppState>>, symbol: &str) {
    let (options, monitor) = {
        let st = state.borrow();
        (st.core.options.clone(), st.core.network.clone())
    };
    let guest = crate::research::webull_capability("earnings");
    // Markers come from the documented calendars too: a chart with the guest
    // capability off still shows its earnings, dividends, and splits.
    if !guest
        && !crate::gui::alt_sources::finnhub_configured(&options)
        && crate::gui::alt_sources::alpaca(&options, &monitor).is_err()
    {
        return;
    }
    let symbol = symbol.trim().to_ascii_uppercase();
    if symbol.is_empty() {
        return;
    }
    // The listing the user selected is the identity the request must match.
    let instrument = crate::gui::search_webull::listing_for(&symbol);
    let selected = instrument.as_ref().map(|listing| listing.ticker_id);
    let (window, request, mut changes) = {
        let mut state = state.borrow_mut();
        if state.chart_events.is_fresh(&symbol, selected)
            || state.chart_events.is_loading(&symbol)
            || state.chart_events.recently_failed(&symbol)
        {
            return;
        }
        let timeframe = state.selection.timeframe;
        let Some(bars) = state.series.bars.get(&(symbol.clone(), timeframe)) else {
            return;
        };
        let (Some(first), Some(last)) = (bars.first(), bars.last()) else {
            return;
        };
        let start = alpa_chart::et_date(first.time) - chrono::Duration::days(2);
        let end = alpa_chart::et_date(last.time) + chrono::Duration::days(LOOKAHEAD_DAYS);
        let chart_events = &mut state.chart_events;
        chart_events.requests = chart_events.requests.wrapping_add(1);
        let request = chart_events.requests;
        chart_events.loading.insert(symbol.clone(), request);
        (
            (start, end),
            request,
            state.selection.generation.subscribe(),
        )
    };
    let (tx, rx) = async_channel::bounded(1);
    let worker_symbol = symbol.clone();
    let worker = std::thread::Builder::new()
        .name("alpa-chart-events".into())
        .spawn(move || {
            let outcome = alpa_webull::runtime().block_on(async {
                tokio::select! {
                    biased;
                    _ = changes.changed() => Err("chart selection changed".to_string()),
                    result = fetch(&worker_symbol, window, instrument, guest, &options, &monitor) => result,
                }
            });
            let _ = tx.send_blocking(outcome);
        });
    if worker.is_err() {
        let mut state = state.borrow_mut();
        let chart_events = &mut state.chart_events;
        // Only this request's entry is cleared; a newer one keeps its state.
        if chart_events.loading.get(&symbol).copied() == Some(request) {
            chart_events.loading.remove(&symbol);
        }
        chart_events
            .failed
            .insert(symbol, ("event worker unavailable".to_string(), Utc::now()));
        return;
    }
    let state = state.clone();
    glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("event worker stopped before returning data".to_string()));
        let accepted = {
            let mut state = state.borrow_mut();
            let pending = state.chart_events.loading.get(&symbol).copied();
            if pending != Some(request) {
                // A newer request for this symbol owns the slot now. Leaving
                // its bookkeeping alone is what keeps that request alive.
                false
            } else {
                state.chart_events.loading.remove(&symbol);
                match outcome {
                    Ok(set) if set.matches(selected) => {
                        state.chart_events.failed.remove(&symbol);
                        state.chart_events.sets.insert(symbol.clone(), set);
                        true
                    }
                    Ok(_) => false,
                    Err(error) => {
                        state
                            .chart_events
                            .failed
                            .insert(symbol.clone(), (error, Utc::now()));
                        false
                    }
                }
            }
        };
        if accepted {
            crate::gui::chart_widget::request_frames();
        }
    });
}

async fn fetch(
    symbol: &str,
    (start, end): (NaiveDate, NaiveDate),
    instrument: Option<alpa_webull::Instrument>,
    guest: bool,
    options: &alpa_client::ResolveOptions,
    monitor: &std::sync::Arc<alpa_client::NetworkMonitor>,
) -> Result<MarkerSet, String> {
    if !guest {
        return super::chart_doc::documented(symbol, start, end, options, monitor).await;
    }
    let client = alpa_webull::shared();
    let instrument = match instrument {
        Some(instrument) => instrument,
        None => client
            .resolution(symbol)
            .await
            .map_err(|error| error.to_string())?
            .instrument
            .ok_or_else(|| format!("{symbol} has no unambiguous U.S. listing"))?,
    };
    // Earnings and corporate actions are separate guest routes. One failing
    // route still leaves the other markers on screen.
    let earnings = client.earnings_with_fetch(&instrument, start, end).await;
    let actions = client
        .corporate_actions_with_fetch(&instrument, start, end)
        .await;
    let (earnings, earnings_at) = match earnings {
        Ok(value) => (value.0, Some(value.1)),
        Err(_) => (Vec::new(), None),
    };
    let (actions, actions_at) = match actions {
        Ok(value) => (value.0, Some(value.1)),
        Err(_) => (Vec::new(), None),
    };
    let fetched_at = match (earnings_at, actions_at) {
        (Some(left), Some(right)) => left.min(right),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => return Err(format!("{symbol}: both guest calendars failed")),
    };
    let mut markers = earnings_markers(earnings);
    markers.extend(action_markers(actions));
    markers.sort_by_key(|marker| marker.date);
    Ok(MarkerSet {
        markers,
        ticker_id: instrument.ticker_id,
        exchange: instrument.exchange.clone(),
        fetched_at,
        source: format!("Webull guest calendar · {}", instrument.exchange),
    })
}

fn earnings_markers(events: Vec<EarningsEvent>) -> Vec<ChartMarker> {
    let mut markers: Vec<ChartMarker> = events
        .into_iter()
        .map(|event| ChartMarker {
            id: format!(
                "earnings-{}-{}-{}",
                event.symbol, event.fiscal_year, event.fiscal_quarter
            ),
            date: event.release_date,
            body: MarkerBody::Earnings {
                fiscal_year: event.fiscal_year,
                fiscal_quarter: event.fiscal_quarter,
                reported: !event.upcoming,
                actual_eps: event.actual_eps,
            },
        })
        .collect();
    markers.sort_by_key(|marker| marker.date);
    dedupe_quarters(&mut markers);
    markers
}

/// One quarter is one marker. A reschedule arrives as a second row for the
/// same fiscal quarter; the reported record wins because it carries the actual
/// result, otherwise the later date is the announced one.
fn dedupe_quarters(markers: &mut Vec<ChartMarker>) {
    let mut kept: Vec<ChartMarker> = Vec::with_capacity(markers.len());
    for marker in markers.drain(..) {
        let MarkerBody::Earnings {
            fiscal_year,
            fiscal_quarter,
            reported,
            actual_eps,
        } = marker.body
        else {
            continue;
        };
        let existing = kept.iter_mut().find(|kept| {
            matches!(
                kept.body,
                MarkerBody::Earnings { fiscal_year: year, fiscal_quarter: quarter, .. }
                    if year == fiscal_year && quarter == fiscal_quarter
            )
        });
        match existing {
            Some(existing) => {
                let MarkerBody::Earnings {
                    reported: kept_reported,
                    actual_eps: kept_eps,
                    ..
                } = &mut existing.body
                else {
                    continue;
                };
                let replace = match (*kept_reported, reported) {
                    (false, true) => true,
                    (true, false) => false,
                    _ => marker.date > existing.date,
                };
                if replace {
                    existing.date = marker.date;
                    existing.id = marker.id;
                    *kept_reported = reported;
                }
                *kept_eps = kept_eps.or(actual_eps);
            }
            None => kept.push(marker),
        }
    }
    kept.sort_by_key(|marker| marker.date);
    *markers = kept;
}

fn action_markers(actions: Vec<CorporateAction>) -> Vec<ChartMarker> {
    let mut markers: Vec<ChartMarker> = actions
        .into_iter()
        .map(|action| {
            let body = match action.kind {
                ActionKind::Dividend => MarkerBody::Dividend {
                    amount: action.amount,
                    currency: action.currency,
                    pay_date: action.pay_date,
                    plan: action.plan,
                },
                ActionKind::Split => MarkerBody::Split {
                    ratio: action.ratio_label(),
                    announced: action.publish_date,
                },
            };
            ChartMarker {
                id: action.id,
                date: action.ex_date,
                body,
            }
        })
        .collect();
    markers.sort_by_key(|marker| marker.date);
    markers.dedup_by(|later, earlier| later.id == earlier.id);
    markers
}

/// Index of the bar a marker belongs to. Daily bars carry the session date;
/// weekly bars are matched to the closest week so a Monday or Friday timestamp
/// from either provider still lands on the event's week.
pub(crate) fn marker_bar(
    bars: &[alpa_domain::Bar],
    timeframe: Timeframe,
    date: NaiveDate,
) -> Option<usize> {
    match timeframe {
        Timeframe::Day1 => bars
            .iter()
            .position(|bar| alpa_chart::et_date(bar.time) == date),
        // Providers stamp weekly bars at either end of the week, so compare
        // the exchange-local week itself instead of a fixed distance. A week
        // with no bar gets no marker rather than borrowing a neighbour.
        Timeframe::Week1 => {
            let week = week_start(date);
            bars.iter()
                .position(|bar| week_start(alpa_chart::et_date(bar.time)) == week)
        }
        _ => None,
    }
}

/// Monday of the exchange-local week containing `date`.
fn week_start(date: NaiveDate) -> NaiveDate {
    date - chrono::Duration::days(date.weekday().num_days_from_monday() as i64)
}

/// Label positions that get text: a label is skipped when it would collide
/// with the previous one, so a dense month does not turn into a smudge.
pub(crate) fn labelled(xs: &[f64], gap: f64) -> Vec<usize> {
    let mut chosen = Vec::new();
    let mut last_right = f64::NEG_INFINITY;
    for (index, x) in xs.iter().copied().enumerate() {
        if x - gap >= last_right {
            chosen.push(index);
            last_right = x + gap;
        }
    }
    chosen
}

#[cfg(test)]
mod tests;
