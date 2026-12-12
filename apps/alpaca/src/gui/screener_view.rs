//! Static screener layout pieces: filters, headers, and result rows.

use super::tables::Cell;
use super::theme;
use alpa_domain::{
    format_amount, format_number, format_percent, format_price, parse_amount, ScreenField,
    ScreenProvider, ScreenRow,
};
use gtk4::prelude::*;
use gtk4::{Entry, Label, Orientation};

pub(crate) const LOCAL_NOTE: &str =
    "Covers the selected symbol, watchlists, positions, movers, and Alpaca's most active stocks. Fundamentals are unavailable.";
pub(crate) const LOCAL_FUNDAMENTALS_NOTE: &str = "Covers the selected symbol, watchlists, positions, movers, and Alpaca's most active stocks. Fundamentals come from TradingView's public scanner and may be delayed.";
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

pub(crate) const TRENDS: [&str; 7] = [
    "Any trend",
    "Above SMA50",
    "Above SMA200",
    "Above both SMAs",
    "MACD hist > 0",
    "SMA50 above SMA200",
    "MACD crossed up",
];

pub(crate) const SORT_FIELDS: [(ScreenField, &str); 26] = [
    (ScreenField::MarketCap, "Market cap"),
    (ScreenField::Price, "Price"),
    (ScreenField::Change, "Change %"),
    (ScreenField::Return1M, "1M return"),
    (ScreenField::Return3M, "3M return"),
    (ScreenField::Return6M, "6M return"),
    (ScreenField::Return1Y, "1Y return"),
    (ScreenField::Excess1M, "1M vs SPY"),
    (ScreenField::Excess3M, "3M vs SPY"),
    (ScreenField::Excess6M, "6M vs SPY"),
    (ScreenField::Excess1Y, "1Y vs SPY"),
    (ScreenField::Volume, "Volume"),
    (ScreenField::Rsi, "RSI"),
    (ScreenField::Sma50, "SMA 50"),
    (ScreenField::Sma200, "SMA 200"),
    (ScreenField::Macd, "MACD"),
    (ScreenField::RelativeVolume, "Rel volume"),
    (ScreenField::Pe, "P/E"),
    (ScreenField::DividendYield, "Dividend yield"),
    (ScreenField::FromWeek52High, "Off 52-week high"),
    (ScreenField::FromWeek52Low, "Above 52-week low"),
    (ScreenField::MacdHistogram, "MACD histogram"),
    (ScreenField::PriceVsSma50, "Price vs SMA 50"),
    (ScreenField::Sma50VsSma200, "SMA50 vs SMA200"),
    (ScreenField::MacdCrossUp, "MACD crossed up"),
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

/// Header cells. `fundamentals` only affects Local: with an opt-in source it
/// adds market cap, P/E, and sector, which are otherwise blank.
pub(crate) fn header_cells(provider: ScreenProvider, fundamentals: bool) -> Vec<Cell> {
    match provider {
        ScreenProvider::TradingView => vec![
            Cell::new("SYMBOL", 92, false),
            Cell::new("NAME", 160, false),
            Cell::new("PRICE", 72, true),
            Cell::new("CHG%", 64, true),
            Cell::new("VOLUME", 76, true),
            Cell::new("MKT CAP", 80, true),
            Cell::new("P/E", 52, true),
            Cell::new("RSI", 44, true),
            Cell::new("RVOL", 56, true),
            Cell::new("OFF HI", 58, true),
            Cell::new("SECTOR", 130, false),
        ],
        ScreenProvider::Local => {
            let mut cells = vec![
                Cell::new("SYMBOL", 92, false),
                Cell::new("NAME", 160, false),
                Cell::new("PRICE", 72, true),
                Cell::new("CHG%", 64, true),
                Cell::new("VOLUME", 76, true),
            ];
            if fundamentals {
                cells.push(Cell::new("MKT CAP", 80, true));
                cells.push(Cell::new("P/E", 52, true));
            }
            cells.extend([
                Cell::new("RSI", 46, true),
                Cell::new("SMA50", 66, true),
                Cell::new("SMA200", 66, true),
                Cell::new("MACD", 56, true),
                Cell::new("RVOL", 56, true),
                Cell::new("OFF HI", 58, true),
                Cell::new("OFF LO", 58, true),
                Cell::new("1M%", 56, true),
                Cell::new("3M%", 56, true),
                Cell::new("6M%", 56, true),
                Cell::new("1Y%", 56, true),
                Cell::new("1Y/SPY", 64, true),
            ]);
            if fundamentals {
                cells.push(Cell::new("SECTOR", 130, false));
            }
            cells
        }
    }
}

/// One result row, formatted and colored for the table.
pub(crate) fn row_cells(
    row: &ScreenRow,
    provider: ScreenProvider,
    fundamentals: bool,
) -> Vec<Cell> {
    let color = if row.change.unwrap_or(0.0) >= 0.0 {
        theme::up_hex()
    } else {
        theme::down_hex()
    };
    let name = if row.name.is_empty() {
        "—".to_string()
    } else {
        row.name.clone()
    };
    let relative = format_ratio(row.relative_volume);
    let off_high = format_percent(row.off_high());
    let above_low = format_percent(row.above_low());
    let mut cells = vec![
        Cell::symbol(row.plain_symbol(), 92),
        Cell::new(name, 160, false),
        Cell::new(format_price(row.price), 72, true),
        Cell::colored(format_percent(row.change), 64, true, color),
        Cell::new(format_amount(row.volume), 76, true),
    ];
    match provider {
        ScreenProvider::TradingView => {
            cells.extend([
                Cell::new(format_amount(row.market_cap), 80, true),
                Cell::new(format_number(row.pe), 52, true),
                Cell::new(format_number(row.rsi), 44, true),
                Cell::new(relative, 56, true),
                Cell::new(off_high, 58, true),
                Cell::new(
                    if row.sector.is_empty() {
                        "—".to_string()
                    } else {
                        row.sector.clone()
                    },
                    130,
                    false,
                ),
            ]);
        }
        ScreenProvider::Local => {
            if fundamentals {
                cells.push(Cell::new(format_amount(row.market_cap), 80, true));
                cells.push(Cell::new(format_number(row.pe), 52, true));
            }
            let macd = match row.macd {
                Some(value) => Cell::colored(
                    format_number(Some(value)),
                    56,
                    true,
                    if value >= 0.0 {
                        theme::up_hex()
                    } else {
                        theme::down_hex()
                    },
                ),
                None => Cell::new("—", 56, true),
            };
            let performance = |value: Option<f64>| {
                let color = if value.unwrap_or(0.0) >= 0.0 {
                    theme::up_hex()
                } else {
                    theme::down_hex()
                };
                Cell::colored(format_percent(value), 56, true, color)
            };
            cells.extend([
                Cell::new(format_number(row.rsi), 46, true),
                Cell::new(format_price(row.sma50), 66, true),
                Cell::new(format_price(row.sma200), 66, true),
                macd,
                Cell::new(relative, 56, true),
                Cell::new(off_high, 58, true),
                Cell::new(above_low, 58, true),
                performance(row.return_1m),
                performance(row.return_3m),
                performance(row.return_6m),
                performance(row.return_1y),
                performance(row.excess_1y),
            ]);
            if fundamentals {
                cells.push(Cell::new(
                    if row.sector.is_empty() {
                        "—".to_string()
                    } else {
                        row.sector.clone()
                    },
                    130,
                    false,
                ));
            }
        }
    }
    cells
}

fn format_ratio(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) => format!("{value:.2}x"),
        None => "—".to_string(),
    }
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
