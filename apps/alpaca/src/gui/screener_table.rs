//! The Screener's scrollable result table and shared column definitions.

use super::search::SearchActivation;
use super::symbol_filter::{self, SymbolQuery};
use super::{logos, scroll_motion, widgets};
use alpa_domain::{
    format_amount, format_number, format_percent, format_price, ScreenProvider, ScreenRow,
};
use gtk4::glib::BoxedAnyObject;
use gtk4::prelude::*;
use gtk4::{
    gio, pango, ColumnView, ColumnViewColumn, Entry, Label, ListItem, Orientation,
    SignalListItemFactory,
};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy)]
enum Availability {
    Always,
    Local,
    Fundamentals,
    /// Market cap comes from the provider itself for TradingView and Webull,
    /// while the local engine needs an opt-in fundamentals source.
    MarketCap,
}

impl Availability {
    fn visible(self, provider: ScreenProvider, fundamentals: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Local => provider == ScreenProvider::Local,
            Self::Fundamentals => {
                provider == ScreenProvider::TradingView
                    || (provider == ScreenProvider::Local && fundamentals)
            }
            Self::MarketCap => provider != ScreenProvider::Local || fundamentals,
        }
    }
}

#[derive(Clone, Copy)]
enum Format {
    Symbol,
    Text(fn(&ScreenRow) -> &str),
    Number(fn(&ScreenRow) -> Option<f64>, Numeric),
}

#[derive(Clone, Copy)]
enum Numeric {
    Price,
    Amount,
    Decimal,
    Percent,
    SignedPercent,
    SignedDecimal,
    Ratio,
}

impl Numeric {
    fn text(self, value: f64) -> String {
        match self {
            Self::Price => format_price(Some(value)),
            Self::Amount => format_amount(Some(value)),
            Self::Decimal | Self::SignedDecimal => format_number(Some(value)),
            Self::Percent | Self::SignedPercent => format_percent(Some(value)),
            Self::Ratio => format!("{value:.2}x"),
        }
    }

    fn tone(self, value: f64) -> Option<&'static str> {
        match self {
            Self::SignedPercent | Self::SignedDecimal if value > 0.0 => Some("screener-up"),
            Self::SignedPercent | Self::SignedDecimal if value < 0.0 => Some("screener-down"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Column {
    title: &'static str,
    width_chars: i32,
    format: Format,
    availability: Availability,
}

impl Column {
    const fn new(
        title: &'static str,
        width_chars: i32,
        format: Format,
        availability: Availability,
    ) -> Self {
        Self {
            title,
            width_chars,
            format,
            availability,
        }
    }

    const fn number(
        title: &'static str,
        format: Numeric,
        value: fn(&ScreenRow) -> Option<f64>,
        availability: Availability,
    ) -> Self {
        Self::new(title, 8, Format::Number(value, format), availability)
    }
}

use Availability::{Always, Fundamentals, Local, MarketCap};
use Numeric::{Amount, Decimal, Percent, Price, Ratio, SignedDecimal, SignedPercent};

const COLUMNS: &[Column] = &[
    Column::new("Symbol", 8, Format::Symbol, Always),
    Column::new("Name", 19, Format::Text(|row| &row.name), Always),
    Column::number("Price", Price, |row| row.price, Always),
    Column::number("Chg %", SignedPercent, |row| row.change, Always),
    Column::number("Volume", Amount, |row| row.volume, Always),
    Column::number("Mkt cap", Amount, |row| row.market_cap, MarketCap),
    Column::number("P/E", Decimal, |row| row.pe, Fundamentals),
    Column::number("RSI", Decimal, |row| row.rsi, Always),
    Column::number("SMA50", Price, |row| row.sma50, Local),
    Column::number("SMA200", Price, |row| row.sma200, Local),
    Column::number("MACD", SignedDecimal, |row| row.macd, Local),
    Column::number("RVOL", Ratio, |row| row.relative_volume, Always),
    Column::number("Off hi", Percent, ScreenRow::off_high, Always),
    Column::number("Off lo", Percent, ScreenRow::above_low, Local),
    Column::number("1M %", SignedPercent, |row| row.return_1m, Local),
    Column::number("3M %", SignedPercent, |row| row.return_3m, Local),
    Column::number("6M %", SignedPercent, |row| row.return_6m, Local),
    Column::number("1Y %", SignedPercent, |row| row.return_1y, Local),
    Column::number("1Y/SPY", SignedPercent, |row| row.excess_1y, Local),
    Column::new("Sector", 15, Format::Text(|row| &row.sector), Fundamentals),
];

#[derive(Clone)]
pub(super) struct ScreenerTable {
    root: gtk4::Box,
    scroll: gtk4::ScrolledWindow,
    columns: Vec<ColumnViewColumn>,
    rows: gio::ListStore,
    empty: Label,
    /// The rows the last scan loaded, before the symbol filter.
    all: Rc<RefCell<Vec<ScreenRow>>>,
    filter: Entry,
    count: Label,
    empty_message: Rc<RefCell<String>>,
}

/// Remember the exact listing a row names, so the chart opens that listing
/// instead of resolving the symbol again. The listing travels with the row, so
/// it stays selectable however many scans have run since. Only a row the user
/// activated is remembered; appearing in a result list is not a selection.
fn remember_listing(row: &ScreenRow) {
    if let Some(listing) = crate::screen_service::instrument_for(row) {
        crate::gui::search_webull::remember(&listing);
    }
}

/// Open the chart for a result row: the exact listing first, then the symbol.
fn activate_row(row: &ScreenRow, activation: &SearchActivation) {
    if !row.chartable() {
        return;
    }
    remember_listing(row);
    activation.activate(row.plain_symbol());
}

/// Activate a result by position, for a check that cannot rely on where a
/// row happens to be drawn.
#[cfg(feature = "gui")]
pub(crate) fn activate_index(
    state: &std::rc::Rc<std::cell::RefCell<crate::gui::AppState>>,
    activation: &SearchActivation,
    index: usize,
) {
    let row = state
        .borrow()
        .markets
        .screener
        .result
        .as_ref()
        .and_then(|result| result.rows.get(index).cloned());
    if let Some(row) = row {
        activate_row(&row, activation);
    }
}

thread_local! {
    /// The live table, so a developer action can type into the same filter a
    /// user would.
    static TABLE: RefCell<Option<ScreenerTable>> = const { RefCell::new(None) };
}

/// Rows on screen and rows loaded, so a check can prove the filter narrowed
/// the table without losing what the scan returned.
pub(crate) fn dev_counts() -> Option<(usize, usize)> {
    TABLE.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|table| (table.rows.n_items() as usize, table.all.borrow().len()))
    })
}

/// Type into the table's symbol filter, as a user would.
pub(crate) fn dev_filter(text: &str) -> bool {
    TABLE.with(|slot| match slot.borrow().as_ref() {
        Some(table) => {
            table.filter.set_text(text);
            true
        }
        None => false,
    })
}

impl ScreenerTable {
    pub(super) fn new(activation: &SearchActivation) -> Self {
        let rows = gio::ListStore::new::<BoxedAnyObject>();
        let selection = gtk4::SingleSelection::new(Some(rows.clone()));
        selection.set_autoselect(false);
        let view = ColumnView::new(Some(selection));
        view.add_css_class("screener-results");
        view.set_show_row_separators(true);
        view.set_single_click_activate(true);
        view.set_reorderable(false);
        view.connect_activate({
            let rows = rows.clone();
            let activation = activation.clone();
            move |_, position| {
                if let Some(item) = rows.item(position).and_downcast::<BoxedAnyObject>() {
                    let row = item.borrow::<ScreenRow>();
                    activate_row(&row, &activation);
                }
            }
        });
        let columns = COLUMNS
            .iter()
            .map(|&spec| {
                let column =
                    ColumnViewColumn::new(Some(spec.title), Some(factory(spec, activation)));
                column.set_expand(spec.title == "Name");
                view.append_column(&column);
                column
            })
            .collect();

        let scroll = scroll_motion::scrolled_window();
        scroll_motion::probe(&scroll, "screener-results");
        scroll.set_min_content_width(0);
        scroll.set_min_content_height(0);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&view));

        let empty = Label::new(None);
        empty.set_halign(gtk4::Align::Start);
        empty.add_css_class("screener-empty");
        empty.add_css_class("empty-row");
        let overlay = gtk4::Overlay::new();
        // Keep the empty message in the viewport when the table scrolls sideways.
        empty.set_valign(gtk4::Align::Start);
        empty.set_can_target(false);
        overlay.set_child(Some(&scroll));
        overlay.add_overlay(&empty);

        // The symbol filter sits with the table it narrows, so the same bar
        // can serve the calendar without either one owning the matching rules.
        let all: Rc<RefCell<Vec<ScreenRow>>> = Rc::new(RefCell::new(Vec::new()));
        let empty_message = Rc::new(RefCell::new(String::new()));
        let count = Label::new(None);
        count.add_css_class("symbol-filter-count");
        count.add_css_class("ui-muted");
        count.set_hexpand(true);
        count.set_xalign(1.0);
        let bar = symbol_filter::bar("Filter symbols", {
            let all = all.clone();
            let store = rows.clone();
            let empty = empty.clone();
            let count = count.clone();
            let message = empty_message.clone();
            Rc::new(move |text: String| {
                apply_filter(
                    &all.borrow(),
                    &store,
                    &empty,
                    &count,
                    &message.borrow(),
                    &SymbolQuery::parse(&text),
                );
            })
        });
        let root = gtk4::Box::new(Orientation::Vertical, 0);
        root.add_css_class("screener-table");
        let filter_row = gtk4::Box::new(Orientation::Horizontal, 8);
        filter_row.add_css_class("symbol-filter-row");
        filter_row.append(&bar.widget);
        filter_row.append(&count);
        root.append(&filter_row);
        root.append(&overlay);
        let table = Self {
            root,
            scroll,
            columns,
            rows,
            empty,
            all,
            filter: bar.entry,
            count,
            empty_message,
        };
        TABLE.with(|slot| *slot.borrow_mut() = Some(table.clone()));
        table
    }

    pub(super) fn widget(&self) -> &gtk4::Box {
        &self.root
    }

    pub(super) fn set_results(
        &self,
        provider: ScreenProvider,
        fundamentals: bool,
        rows: Vec<ScreenRow>,
        empty: &str,
    ) {
        for (spec, column) in COLUMNS.iter().zip(&self.columns) {
            column.set_visible(spec.availability.visible(provider, fundamentals));
        }
        *self.empty_message.borrow_mut() = empty.to_string();
        *self.all.borrow_mut() = rows;
        let query = SymbolQuery::parse(&self.filter.text());
        apply_filter(
            &self.all.borrow(),
            &self.rows,
            &self.empty,
            &self.count,
            &self.empty_message.borrow(),
            &query,
        );
        self.scroll.vadjustment().set_value(0.0);
    }
}

/// Fill the table from the loaded rows, narrowed by the typed filter.
fn apply_filter(
    rows: &[ScreenRow],
    store: &gio::ListStore,
    empty: &Label,
    count: &Label,
    message: &str,
    query: &SymbolQuery,
) {
    let shown = rows
        .iter()
        .filter(|row| query.matches(&row.symbol, &row.name))
        .cloned()
        .collect::<Vec<_>>();
    empty.set_text(message);
    empty.set_visible(shown.is_empty());
    // An empty table has nothing to count; a filter with no matches does.
    count.set_text(&if query.is_empty() || rows.is_empty() {
        String::new()
    } else {
        format!("showing {} of {} loaded", shown.len(), rows.len())
    });
    let items: Vec<_> = shown.into_iter().map(BoxedAnyObject::new).collect();
    store.splice(0, store.n_items(), &items);
}

fn factory(spec: Column, activation: &SearchActivation) -> SignalListItemFactory {
    let factory = SignalListItemFactory::new();
    let activation = activation.clone();
    factory.connect_setup(move |_, item| {
        let label = Label::new(None);
        label.set_width_chars(spec.width_chars);
        label.set_hexpand(true);
        if matches!(spec.format, Format::Number(..)) {
            label.set_xalign(1.0);
            label.add_css_class("monospace");
            label.add_css_class("screener-number");
        } else {
            label.set_xalign(0.0);
            label.set_max_width_chars(spec.width_chars);
            label.set_ellipsize(pango::EllipsizeMode::End);
            label.set_has_tooltip(true);
            label.connect_query_tooltip(|label, _, _, _, tooltip| {
                if label.layout().is_ellipsized() {
                    tooltip.set_text(Some(&label.text()));
                    true
                } else {
                    false
                }
            });
        }
        let cell = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        cell.add_css_class("screener-cell");
        if matches!(spec.format, Format::Symbol) {
            cell.add_css_class("screener-symbol");
        }
        cell.append(&label);
        let item_ref = item.downgrade();
        let activation = activation.clone();
        widgets::on_middle_click(&cell, move |_, _| {
            if let Some(data) = item_ref.upgrade().as_ref().and_then(row_data) {
                let row = data.borrow::<ScreenRow>();
                if row.chartable() {
                    remember_listing(&row);
                    activation.activate_new_tab(row.plain_symbol());
                }
            }
        });
        item.set_child(Some(&cell));
    });
    factory.connect_bind(move |_, item| {
        let data = row_data(item).expect("screener row");
        let row = data.borrow::<ScreenRow>();
        item.set_activatable(row.chartable());
        let cell = item
            .child()
            .and_downcast::<gtk4::Box>()
            .expect("screener cell");
        let label = cell
            .last_child()
            .and_downcast::<Label>()
            .expect("screener cell label");
        let (text, tone) = match spec.format {
            Format::Symbol => {
                let logo = logos::widget(row.plain_symbol(), 18);
                cell.prepend(&logo);
                (row.plain_symbol().to_string(), None)
            }
            Format::Text(value) => (value(&row).trim().to_string(), None),
            Format::Number(value, format) => {
                value(&row).filter(|value| value.is_finite()).map_or_else(
                    || (String::new(), None),
                    |value| (format.text(value), format.tone(value)),
                )
            }
        };
        label.set_text(if text.is_empty() { "—" } else { &text });
        label.remove_css_class("screener-up");
        label.remove_css_class("screener-down");
        label.remove_css_class("screener-missing");
        if let Some(tone) = tone {
            label.add_css_class(tone);
        } else if text.is_empty() {
            label.add_css_class("screener-missing");
        }
    });
    if matches!(spec.format, Format::Symbol) {
        factory.connect_unbind(|_, item| {
            let cell = item
                .child()
                .and_downcast::<gtk4::Box>()
                .expect("screener symbol cell");
            if let Some(logo) = cell.first_child().and_downcast::<gtk4::Stack>() {
                cell.remove(&logo);
            }
        });
    }
    factory
}

fn row_data(item: &ListItem) -> Option<BoxedAnyObject> {
    item.item().and_downcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screener_columns_follow_provider_and_fundamentals() {
        let visible = |provider, fundamentals| {
            COLUMNS
                .iter()
                .filter(|spec| spec.availability.visible(provider, fundamentals))
                .map(|spec| spec.title)
                .collect::<Vec<_>>()
        };
        let tradingview = visible(ScreenProvider::TradingView, false);
        assert_eq!(
            tradingview,
            [
                "Symbol", "Name", "Price", "Chg %", "Volume", "Mkt cap", "P/E", "RSI", "RVOL",
                "Off hi", "Sector"
            ]
        );
        assert_eq!(tradingview, visible(ScreenProvider::TradingView, true));
        // Webull supplies market cap itself, but no P/E or sector.
        let webull = visible(ScreenProvider::Webull, false);
        assert!(webull.contains(&"Mkt cap"), "{webull:?}");
        assert!(!webull.contains(&"P/E"), "{webull:?}");
        assert!(!webull.contains(&"Sector"), "{webull:?}");
        assert_eq!(webull, visible(ScreenProvider::Webull, true));
        let local = visible(ScreenProvider::Local, true);
        assert_eq!(
            local,
            [
                "Symbol", "Name", "Price", "Chg %", "Volume", "Mkt cap", "P/E", "RSI", "SMA50",
                "SMA200", "MACD", "RVOL", "Off hi", "Off lo", "1M %", "3M %", "6M %", "1Y %",
                "1Y/SPY", "Sector"
            ]
        );
        assert_eq!(
            visible(ScreenProvider::Local, false),
            local
                .into_iter()
                .filter(|title| !matches!(*title, "Mkt cap" | "P/E" | "Sector"))
                .collect::<Vec<_>>()
        );
    }
}
