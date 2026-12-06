//! Static screener layout pieces: filters, headers, and result rows.

use super::tables::Cell;
use super::theme;
use alpa_domain::{
    format_amount, format_number, format_percent, format_price, parse_amount, ScreenField,
    ScreenRow,
};
use gtk4::prelude::*;
use gtk4::{Entry, Label, Orientation};

pub(crate) const LOCAL_NOTE: &str =
    "Covers the selected symbol, watchlists, positions, and Alpaca's most active stocks. Fundamentals are unavailable.";
pub(crate) const TRADINGVIEW_NOTE: &str = "Scans US stocks through TradingView's public scanner.";

pub(crate) const SECTORS: [&str; 21] = [
    "Any sector",
    "Commercial Services",
    "Communications",
    "Consumer Durables",
    "Consumer Non-Durables",
    "Consumer Services",
    "Distribution Services",
    "Electronic Technology",
    "Energy Minerals",
    "Finance",
    "Health Services",
    "Health Technology",
    "Industrial Services",
    "Miscellaneous",
    "Non-Energy Minerals",
    "Process Industries",
    "Producer Manufacturing",
    "Retail Trade",
    "Technology Services",
    "Transportation",
    "Utilities",
];

pub(crate) const SORT_FIELDS: [(ScreenField, &str); 8] = [
    (ScreenField::MarketCap, "Market cap"),
    (ScreenField::Price, "Price"),
    (ScreenField::Change, "Change %"),
    (ScreenField::Volume, "Volume"),
    (ScreenField::Pe, "P/E"),
    (ScreenField::Rsi, "RSI"),
    (ScreenField::DividendYield, "Dividend yield"),
    (ScreenField::Symbol, "Symbol"),
];

pub(crate) fn field(label: &str, entry: &Entry) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 5);
    let name = Label::new(Some(label));
    name.add_css_class("settings-row-detail");
    name.set_xalign(0.0);
    name.set_width_chars(10);
    entry.set_width_chars(7);
    entry.set_max_width_chars(9);
    row.append(&name);
    row.append(entry);
    row
}

pub(crate) fn parse_field(entry: &Entry, label: &str) -> Result<Option<f64>, String> {
    parse_amount(&entry.text()).map_err(|error| format!("{label}: {error}"))
}

pub(crate) fn header_cells() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 92, false),
        Cell::new("NAME", 180, false),
        Cell::new("PRICE", 76, true),
        Cell::new("CHG%", 70, true),
        Cell::new("VOLUME", 84, true),
        Cell::new("MKT CAP", 84, true),
        Cell::new("P/E", 56, true),
        Cell::new("RSI", 52, true),
        Cell::new("SECTOR", 148, false),
    ]
}

/// One result row, formatted and colored for the table.
pub(crate) fn row_cells(row: &ScreenRow) -> Vec<Cell> {
    let color = if row.change.unwrap_or(0.0) >= 0.0 {
        theme::up_hex()
    } else {
        theme::down_hex()
    };
    vec![
        Cell::symbol(row.plain_symbol(), 92),
        Cell::new(
            if row.name.is_empty() {
                "—".to_string()
            } else {
                row.name.clone()
            },
            180,
            false,
        ),
        Cell::new(format_price(row.price), 76, true),
        Cell::colored(format_percent(row.change), 70, true, color),
        Cell::new(format_amount(row.volume), 84, true),
        Cell::new(format_amount(row.market_cap), 84, true),
        Cell::new(format_number(row.pe), 56, true),
        Cell::new(format_number(row.rsi), 52, true),
        Cell::new(
            if row.sector.is_empty() {
                "—".to_string()
            } else {
                row.sector.clone()
            },
            148,
            false,
        ),
    ]
}

pub(crate) fn set_entry(entry: &Entry, text: String) {
    entry.set_text(&text);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_bounds(
    field: ScreenField,
    low: f64,
    high: f64,
    cap_min: &Entry,
    cap_max: &Entry,
    price_min: &Entry,
    price_max: &Entry,
    change_min: &Entry,
    change_max: &Entry,
    rsi_min: &Entry,
    rsi_max: &Entry,
) {
    let (min_entry, max_entry, is_amount) = match field {
        ScreenField::MarketCap => (cap_min, cap_max, true),
        ScreenField::Price => (price_min, price_max, false),
        ScreenField::Change => (change_min, change_max, false),
        ScreenField::Rsi => (rsi_min, rsi_max, false),
        _ => return,
    };
    if is_amount {
        set_entry(min_entry, format_amount(Some(low)));
        set_entry(max_entry, format_amount(Some(high)));
    } else {
        set_entry(min_entry, format!("{low}"));
        set_entry(max_entry, format!("{high}"));
    }
}
