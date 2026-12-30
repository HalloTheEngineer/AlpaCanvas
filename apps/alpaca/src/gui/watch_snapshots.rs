//! Optional Webull quote snapshots for the open watchlist.
//!
//! The view is display-only: a snapshot carries the provider trade time and
//! the request time, and nothing here feeds alerts, charts, or fair value.

use crate::gui::AppState;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Button, Label, MenuButton, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use chrono::{DateTime, Utc};
use std::collections::HashMap;

/// One watchlist row in the snapshot view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SnapshotRow {
    pub(crate) symbol: String,
    pub(crate) exchange: String,
    /// The exact listing this row was read for. Two venues can share a symbol,
    /// so the id is what a later check compares.
    pub(crate) ticker_id: Option<u64>,
    pub(crate) price: Option<f64>,
    pub(crate) change_ratio: Option<f64>,
    pub(crate) quote_at: Option<DateTime<Utc>>,
    /// Why a row has no price: no listing, ambiguous listing, or no snapshot.
    pub(crate) note: Option<String>,
}

impl SnapshotRow {
    pub(crate) fn price_text(&self) -> String {
        match self.price {
            Some(price) => format!("{price:.2}"),
            None => "—".to_string(),
        }
    }

    pub(crate) fn change_text(&self) -> String {
        self.change_ratio
            .map(|value| format!("{:+.2}%", value * 100.0))
            .unwrap_or_default()
    }

    pub(crate) fn age_text(&self, now: DateTime<Utc>) -> String {
        match self.quote_at {
            Some(at) => age_label(at, now),
            None => String::new(),
        }
    }

    pub(crate) fn tooltip(&self, fetched_at: Option<DateTime<Utc>>, source: &str) -> String {
        let mut lines = vec![format!("{} · {}", self.symbol, self.exchange)];
        match self.quote_at {
            Some(at) => lines.push(format!("Last trade {}", at.format("%Y-%m-%d %H:%M UTC"))),
            None => lines.push("Trade time not supplied".to_string()),
        }
        if let Some(at) = fetched_at {
            lines.push(format!("Fetched {}", at.format("%Y-%m-%d %H:%M UTC")));
        }
        lines.push(format!("Source: {source}"));
        if let Some(note) = self.note.as_ref() {
            lines.push(note.clone());
        }
        lines.join("\n")
    }
}

#[derive(Default)]
pub(crate) struct SnapshotsState {
    pub(crate) rows: Vec<SnapshotRow>,
    pub(crate) fetched_at: Option<DateTime<Utc>>,
    pub(crate) source: String,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    /// The list these rows belong to. Switching lists must not show the old
    /// list's rows while the new request runs.
    pub(crate) list_id: u64,
    /// Developer-injected rows: opening the popover must not replace them with
    /// a live request, so offline smokes stay deterministic.
    pub(crate) fixture: bool,
    /// Incremented per request so a late worker cannot replace newer rows.
    pub(crate) generation: u64,
}

impl SnapshotsState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.generation
    }

    fn apply(&mut self, generation: u64, outcome: Result<Snapshots, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match outcome {
            Ok(snapshots) => {
                self.rows = snapshots.rows;
                self.fetched_at = Some(snapshots.fetched_at);
                self.source = snapshots.source;
                self.error = None;
            }
            // The last good rows stay visible with their own timestamps.
            Err(error) => self.error = Some(error),
        }
        true
    }
}

/// Whether a snapshot row still describes what the popover is showing.
///
/// A request takes the list as it was when it started. A symbol removed, or
/// another venue of the same ticker selected, while it ran makes that row
/// history rather than this list's price. `listing` is the Webull ticker the app
/// now has for the symbol, when it knows one; a row is kept only when it was
/// read for that same listing. Exchange names are not identity, because one
/// venue can be renamed and two can report the same code.
pub(crate) fn still_current(row: &SnapshotRow, symbols: &[String], listing: Option<u64>) -> bool {
    if !symbols.iter().any(|symbol| symbol == &row.symbol) {
        return false;
    }
    match (row.ticker_id, listing) {
        (Some(row_id), Some(listing)) => row_id == listing,
        // A row with no listing of its own, such as one reporting that the
        // symbol has none, has nothing to contradict it.
        _ => true,
    }
}

#[derive(Clone)]
struct Snapshots {
    rows: Vec<SnapshotRow>,
    fetched_at: DateTime<Utc>,
    source: String,
}

pub(crate) struct SnapshotsUi {
    pub(crate) button: MenuButton,
    rows: gtk4::Box,
    status: Label,
    source: Label,
}

impl SnapshotsUi {
    fn render(&self, state: &Rc<RefCell<AppState>>) {
        let (rows, fetched_at, source, error, loading) = {
            let state = state.borrow();
            let snapshots = &state.watchlist.snapshots;
            (
                snapshots.rows.clone(),
                snapshots.fetched_at,
                snapshots.source.clone(),
                snapshots.error.clone(),
                snapshots.loading,
            )
        };
        while let Some(child) = self.rows.first_child() {
            self.rows.remove(&child);
        }
        let now = Utc::now();
        for row in &rows {
            self.rows
                .append(&snapshot_row(row, fetched_at, &source, now));
        }
        if rows.is_empty() {
            let empty = Label::new(Some("No watchlist symbols"));
            empty.add_css_class("ui-muted");
            empty.set_xalign(0.0);
            self.rows.append(&empty);
        }
        let message = match (&error, loading, fetched_at) {
            (Some(error), _, Some(at)) => format!(
                "Webull unavailable: {error} · showing the snapshot from {}",
                at.format("%H:%M UTC")
            ),
            (Some(error), _, None) => format!("Webull unavailable: {error}"),
            (None, true, _) => "Loading Webull snapshots…".to_string(),
            (None, false, Some(at)) => format!(
                "Fetched {} · {} rows",
                at.format("%Y-%m-%d %H:%M UTC"),
                rows.len()
            ),
            (None, false, None) => "No snapshot yet".to_string(),
        };
        self.status.set_text(&message);
        if error.is_some() {
            self.status
                .set_css_classes(&["watch-snapshot-status", "watch-snapshot-error"]);
        } else {
            self.status.set_css_classes(&["watch-snapshot-status"]);
        }
        self.source.set_text(if source.is_empty() {
            "Webull guest realtime snapshot"
        } else {
            source.as_str()
        });
    }
}

fn snapshot_row(
    row: &SnapshotRow,
    fetched_at: Option<DateTime<Utc>>,
    source: &str,
    now: DateTime<Utc>,
) -> gtk4::Box {
    let line = gtk4::Box::new(Orientation::Horizontal, 8);
    line.add_css_class("watch-snapshot-row");
    let symbol = Label::new(Some(&row.symbol));
    symbol.add_css_class("watch-snapshot-symbol");
    symbol.set_xalign(0.0);
    symbol.set_width_chars(7);
    line.append(&symbol);
    let price = Label::new(Some(&row.price_text()));
    price.add_css_class("watch-snapshot-price");
    price.add_css_class("ui-number");
    price.set_xalign(1.0);
    price.set_hexpand(true);
    line.append(&price);
    let change = Label::new(Some(&row.change_text()));
    change.add_css_class("watch-snapshot-change");
    change.add_css_class("ui-number");
    change.set_xalign(1.0);
    change.set_width_chars(8);
    line.append(&change);
    let age = Label::new(Some(&row.age_text(now)));
    age.add_css_class("watch-snapshot-age");
    age.set_xalign(1.0);
    age.set_width_chars(7);
    line.append(&age);
    line.set_tooltip_text(Some(&row.tooltip(fetched_at, source)));
    line
}

fn age_label(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let seconds = now.signed_duration_since(at).num_seconds().max(0);
    match seconds {
        s if s < 60 => "now".to_string(),
        s if s < 3600 => format!("{}m ago", s / 60),
        s if s < 86_400 => format!("{}h ago", s / 3600),
        s => format!("{}d ago", s / 86_400),
    }
}
/// Build the header button and popover. The view is only offered when Webull
/// quotes are opted into, so the default watchlist is unchanged.
pub(crate) fn build(state: &Rc<RefCell<AppState>>, selected: &Rc<StdCell<u64>>) -> Rc<SnapshotsUi> {
    let button = MenuButton::new();
    button.set_icon_name("view-grid-symbolic");
    button.set_always_show_arrow(false);
    button.add_css_class("flat");
    button.add_css_class("watch-header-button");
    button.set_valign(gtk4::Align::Center);
    button.set_tooltip_text(Some("Webull snapshots for this watchlist"));
    button.set_visible(crate::research::webull_capability("quotes"));

    let popover = gtk4::Popover::new();
    popover.add_css_class("watch-snapshots-popover");
    let content = gtk4::Box::new(Orientation::Vertical, 6);
    content.add_css_class("watch-snapshots");
    let heading = gtk4::Box::new(Orientation::Horizontal, 6);
    let title = Label::new(Some("Webull snapshots"));
    title.add_css_class("watch-snapshot-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let refresh = Button::from_icon_name("view-refresh-symbolic");
    refresh.add_css_class("flat");
    refresh.set_tooltip_text(Some("Fetch a new snapshot"));
    heading.append(&title);
    heading.append(&refresh);
    let rows = gtk4::Box::new(Orientation::Vertical, 2);
    let scroller = gtk4::ScrolledWindow::new();
    scroller.set_child(Some(&rows));
    scroller.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroller.set_min_content_height(48);
    scroller.set_max_content_height(320);
    scroller.set_propagate_natural_height(true);
    let status = Label::new(None);
    status.add_css_class("watch-snapshot-status");
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_max_width_chars(48);
    let source = Label::new(None);
    source.add_css_class("ui-muted");
    source.set_xalign(0.0);
    content.append(&heading);
    content.append(&scroller);
    content.append(&status);
    content.append(&source);
    popover.set_child(Some(&content));
    button.set_popover(Some(&popover));

    let ui = Rc::new(SnapshotsUi {
        button: button.clone(),
        rows,
        status,
        source,
    });
    DEV.with(|slot| {
        *slot.borrow_mut() = Some((ui.clone(), state.clone(), selected.clone()));
    });
    {
        let state = state.clone();
        let selected = selected.clone();
        let ui = ui.clone();
        popover.connect_show(move |_| request(&state, selected.get(), &ui));
    }
    {
        let state = state.clone();
        let selected = selected.clone();
        let ui = ui.clone();
        refresh.connect_clicked(move |_| request(&state, selected.get(), &ui));
    }
    ui
}

/// Record the list these rows belong to and report whether it changed.
fn reset_for_list(snapshots: &mut SnapshotsState, list_id: u64) -> bool {
    let changed = snapshots.list_id != list_id;
    snapshots.list_id = list_id;
    changed
}

fn request(state: &Rc<RefCell<AppState>>, list_id: u64, ui: &Rc<SnapshotsUi>) {
    if state.borrow().watchlist.snapshots.fixture {
        return;
    }
    let symbols = {
        let state = state.borrow();
        state
            .watchlist
            .lists
            .iter()
            .find(|list| list.id == list_id)
            .map(|list| list.symbols.clone())
            .unwrap_or_default()
    };
    if symbols.is_empty() {
        {
            let mut state = state.borrow_mut();
            let snapshots = &mut state.watchlist.snapshots;
            snapshots.rows.clear();
            snapshots.error = None;
            snapshots.fetched_at = None;
            snapshots.loading = false;
            snapshots.generation = snapshots.generation.wrapping_add(1);
        }
        ui.render(state);
        return;
    }
    let generation = {
        let mut state = state.borrow_mut();
        if reset_for_list(&mut state.watchlist.snapshots, list_id) {
            // Rows from another list are history, not this list's data.
            let snapshots = &mut state.watchlist.snapshots;
            snapshots.rows.clear();
            snapshots.fetched_at = None;
            snapshots.source.clear();
            snapshots.error = None;
        }
        state.watchlist.snapshots.begin_request()
    };
    ui.render(state);
    let (tx, rx) = async_channel::bounded(1);
    let worker = std::thread::Builder::new()
        .name("alpa-watch-snapshots".into())
        .spawn(move || {
            let outcome = alpa_webull::runtime().block_on(fetch(&symbols));
            let _ = tx.send_blocking(outcome);
        });
    if let Err(error) = worker {
        state.borrow_mut().watchlist.snapshots.apply(
            generation,
            Err(format!("snapshot worker unavailable: {error}")),
        );
        ui.render(state);
        return;
    }
    let state = state.clone();
    let ui = ui.clone();
    glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("snapshot worker stopped before returning data".to_string()));
        {
            let mut state = state.borrow_mut();
            if !state.watchlist.snapshots.apply(generation, outcome) {
                return;
            }
            // The list or a listing may have changed while the request ran.
            // Keeping those rows would put a removed symbol, or the other
            // venue's price, in the popover that is showing now.
            let list_id = state.watchlist.snapshots.list_id;
            let symbols = state
                .watchlist
                .lists
                .iter()
                .find(|list| list.id == list_id)
                .map(|list| list.symbols.clone())
                .unwrap_or_default();
            state.watchlist.snapshots.rows.retain(|row| {
                let listing = crate::gui::search_webull::listing_for(&row.symbol)
                    .map(|listing| listing.ticker_id);
                still_current(row, &symbols, listing)
            });
        }
        ui.render(&state);
    });
}

async fn fetch(symbols: &[String]) -> Result<Snapshots, String> {
    let client = alpa_webull::shared();
    let mut instruments = Vec::new();
    let mut notes: HashMap<String, String> = HashMap::new();
    for symbol in symbols {
        // A listing chosen or seen in search is authoritative for this session.
        if let Some(instrument) = crate::gui::search_webull::listing_for(symbol) {
            instruments.push((symbol.clone(), instrument));
            continue;
        }
        let resolution = client
            .resolution(symbol)
            .await
            .map_err(|error| format!("listing lookup failed: {error}"))?;
        match resolution.instrument {
            Some(instrument) => instruments.push((symbol.clone(), instrument)),
            None if resolution.is_ambiguous() => {
                notes.insert(
                    symbol.clone(),
                    "Ambiguous listing; no snapshot was requested".to_string(),
                );
            }
            None => {
                notes.insert(symbol.clone(), "No Webull listing".to_string());
            }
        }
    }
    let batch = client
        .quotes(
            &instruments
                .iter()
                .map(|(_, instrument)| instrument.clone())
                .collect::<Vec<_>>(),
        )
        .await
        .map_err(|error| format!("snapshot request failed: {error}"))?;
    let by_id = batch
        .quotes
        .iter()
        .map(|quote| (quote.ticker_id, quote))
        .collect::<HashMap<_, _>>();
    let mut rows = Vec::new();
    for symbol in symbols {
        if let Some(note) = notes.remove(symbol) {
            rows.push(SnapshotRow {
                symbol: symbol.clone(),
                exchange: String::new(),
                ticker_id: None,
                price: None,
                change_ratio: None,
                quote_at: None,
                note: Some(note),
            });
            continue;
        }
        let Some((_, instrument)) = instruments.iter().find(|(name, _)| name == symbol) else {
            continue;
        };
        match by_id.get(&instrument.ticker_id) {
            Some(quote) => rows.push(SnapshotRow {
                symbol: symbol.clone(),
                exchange: quote.exchange.clone(),
                ticker_id: Some(quote.ticker_id),
                price: quote.price,
                change_ratio: quote.change_ratio,
                quote_at: quote.quote_at,
                note: None,
            }),
            None => rows.push(SnapshotRow {
                symbol: symbol.clone(),
                exchange: instrument.exchange.clone(),
                ticker_id: Some(instrument.ticker_id),
                price: None,
                change_ratio: None,
                quote_at: None,
                note: Some("No snapshot returned for this listing".to_string()),
            }),
        }
    }
    Ok(Snapshots {
        rows,
        fetched_at: batch.fetched_at,
        source: batch.source,
    })
}

/// The panel, its state, and the selected-list handle the popover reads on
/// show, so a developer action can take the same path.
type DevUi = (
    Rc<SnapshotsUi>,
    Rc<RefCell<AppState>>,
    Rc<std::cell::Cell<u64>>,
);

thread_local! {
    static DEV: RefCell<Option<DevUi>> = const { RefCell::new(None) };
}

/// Inject deterministic snapshots so offline smokes can render the view.
pub(crate) fn dev_inject() -> bool {
    let Some((ui, state, _)) = DEV.with(|slot| slot.borrow().clone()) else {
        return false;
    };
    let now = Utc::now();
    let closed = now - chrono::Duration::days(2);
    {
        let mut state = state.borrow_mut();
        let snapshots = &mut state.watchlist.snapshots;
        snapshots.rows = vec![
            SnapshotRow {
                symbol: "AAPL".to_string(),
                exchange: "NASDAQ".to_string(),
                ticker_id: Some(913_256_135),
                price: Some(345.67),
                change_ratio: Some(0.0095),
                quote_at: Some(closed),
                note: None,
            },
            SnapshotRow {
                symbol: "AAOI".to_string(),
                exchange: "NASDAQ".to_string(),
                ticker_id: Some(913_255_767),
                price: Some(32.19),
                change_ratio: Some(-0.0046),
                quote_at: Some(closed),
                note: None,
            },
            SnapshotRow {
                symbol: "SPY".to_string(),
                exchange: "NYSE ARCA".to_string(),
                ticker_id: Some(913_243_079),
                price: None,
                change_ratio: None,
                quote_at: None,
                note: Some("No snapshot returned for this listing".to_string()),
            },
        ];
        snapshots.fetched_at = Some(now);
        snapshots.source = "Webull guest realtime snapshot (fixture)".to_string();
        snapshots.error = None;
        snapshots.loading = false;
        snapshots.fixture = true;
        snapshots.generation = snapshots.generation.wrapping_add(1);
    }
    ui.button.set_visible(true);
    ui.button.popup();
    ui.render(&state);
    true
}

/// Simulate a provider failure while the last snapshot stays visible.
pub(crate) fn dev_error() -> bool {
    let Some((ui, state, _)) = DEV.with(|slot| slot.borrow().clone()) else {
        return false;
    };
    state.borrow_mut().watchlist.snapshots.error =
        Some("provider unavailable (fixture)".to_string());
    ui.render(&state);
    true
}

/// Read the current list again without touching injected fixtures, so a check
/// can start a request and then change the list while it is in flight.
pub(crate) fn dev_refresh() -> bool {
    let Some((ui, state, selected)) = DEV.with(|slot| slot.borrow().clone()) else {
        return false;
    };
    // The selected list, exactly as showing the popover would read it.
    ui.button.set_visible(true);
    request(&state, selected.get(), &ui);
    true
}

/// Open the popover without injecting rows, for manual checks.
pub(crate) fn dev_open() -> bool {
    let Some((ui, _, _)) = DEV.with(|slot| slot.borrow().clone()) else {
        return false;
    };
    ui.button.set_visible(true);
    ui.button.popup();
    true
}

pub(crate) fn status_json(state: &Rc<RefCell<AppState>>) -> serde_json::Value {
    let state = state.borrow();
    let snapshots = &state.watchlist.snapshots;
    let now = Utc::now();
    let rows = snapshots
        .rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "symbol": row.symbol,
                "exchange": row.exchange,
                "ticker_id": row.ticker_id,
                "price": row.price,
                "change_ratio": row.change_ratio,
                "quote_at": row.quote_at,
                "age": row.age_text(now),
                "note": row.note,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "visible": crate::research::webull_capability("quotes"),
        "open": DEV.with(|slot| {
            slot.borrow().as_ref().is_some_and(|(ui, _, _)| {
                ui.button
                    .popover()
                    .is_some_and(|popover| popover.is_visible())
            })
        }),
        "loading": snapshots.loading,
        "fixture": snapshots.fixture,
        "error": snapshots.error,
        "source": snapshots.source,
        "fetched_at": snapshots.fetched_at,
        "rows": rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn row(price: Option<f64>) -> SnapshotRow {
        SnapshotRow {
            symbol: "AAOI".to_string(),
            exchange: "NASDAQ".to_string(),
            ticker_id: Some(913_255_767),
            price,
            change_ratio: Some(-0.0046),
            quote_at: Some(Utc.with_ymd_and_hms(2026, 12, 24, 21, 59, 51).unwrap()),
            note: None,
        }
    }

    #[test]
    fn a_snapshot_states_price_change_and_age() {
        let now = Utc.with_ymd_and_hms(2026, 12, 26, 15, 0, 0).unwrap();
        let quote = row(Some(32.19));
        assert_eq!(quote.price_text(), "32.19");
        assert_eq!(quote.change_text(), "-0.46%");
        assert_eq!(quote.age_text(now), "1d ago");
        let tooltip = quote.tooltip(Some(now), "Webull guest realtime snapshot");
        assert!(tooltip.contains("Last trade 2026-12-24 21:59 UTC"));
        assert!(tooltip.contains("Fetched 2026-12-26 15:00 UTC"));
    }

    #[test]
    fn a_missing_price_is_not_zero_and_says_why() {
        let mut missing = row(None);
        missing.quote_at = None;
        missing.note = Some("No snapshot returned for this listing".to_string());
        assert_eq!(missing.price_text(), "—");
        assert_eq!(missing.age_text(Utc::now()), "");
        assert!(missing
            .tooltip(None, "Webull guest realtime snapshot")
            .contains("No snapshot returned"));
    }

    #[test]
    fn late_workers_cannot_replace_newer_rows() {
        let mut state = SnapshotsState::default();
        let stale = state.begin_request();
        let current = state.begin_request();
        let payload = Snapshots {
            rows: vec![row(Some(1.0))],
            fetched_at: Utc::now(),
            source: "fixture".to_string(),
        };
        assert!(!state.apply(stale, Ok(payload.clone())));
        assert!(state.apply(current, Ok(payload)));
        assert_eq!(state.rows.len(), 1);
        assert!(!state.loading);
    }

    fn symbols(list: &[&str]) -> Vec<String> {
        list.iter().map(|symbol| (*symbol).to_string()).collect()
    }

    #[test]
    fn a_removed_symbol_is_not_part_of_the_current_list() {
        let kept = row(Some(32.19));
        assert!(still_current(&kept, &symbols(&["AAOI"]), None));
        assert!(still_current(&kept, &symbols(&["AAOI", "MSFT"]), None));
        assert!(!still_current(&kept, &symbols(&["MSFT"]), None));
        assert!(!still_current(&kept, &[], None));
    }

    #[test]
    fn a_row_from_another_listing_does_not_stand_in_for_it() {
        let kept = row(Some(32.19));
        assert_eq!(kept.ticker_id, Some(913_255_767));
        assert!(still_current(&kept, &symbols(&["AAOI"]), Some(913_255_767)));
        assert!(!still_current(
            &kept,
            &symbols(&["AAOI"]),
            Some(916_040_668)
        ));
    }

    #[test]
    fn two_venues_with_the_same_exchange_name_are_still_different() {
        // Identity is the ticker id, not the exchange label: the same label
        // can describe two listings, and a venue can be renamed.
        let mut first = row(Some(32.19));
        let mut second = row(Some(32.19));
        second.ticker_id = Some(913_255_768);
        first.exchange = "NASDAQ".to_string();
        second.exchange = "NASDAQ".to_string();
        assert!(!still_current(
            &first,
            &symbols(&["AAOI"]),
            second.ticker_id
        ));
    }

    #[test]
    fn a_row_without_a_listing_is_kept_while_its_symbol_is() {
        let mut note = row(None);
        note.ticker_id = None;
        assert!(still_current(&note, &symbols(&["AAOI"]), Some(913_255_767)));
        assert!(!still_current(
            &note,
            &symbols(&["MSFT"]),
            Some(913_255_767)
        ));
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_snapshot() {
        let mut state = SnapshotsState::default();
        let generation = state.begin_request();
        let payload = Snapshots {
            rows: vec![row(Some(1.0))],
            fetched_at: Utc::now(),
            source: "fixture".to_string(),
        };
        state.apply(generation, Ok(payload));
        let generation = state.begin_request();
        state.apply(generation, Err("offline".to_string()));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.error.as_deref(), Some("offline"));
    }

    #[test]
    fn switching_lists_is_detected_so_rows_can_be_cleared() {
        let mut state = SnapshotsState::default();
        assert!(reset_for_list(&mut state, 1));
        assert!(!reset_for_list(&mut state, 1));
        assert!(reset_for_list(&mut state, 2));
        assert_eq!(state.list_id, 2);
    }
}
