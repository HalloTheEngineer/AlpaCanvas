//! Screener filter controls and provider-specific copy.

use alpa_domain::{format_amount, parse_amount, ScreenField};
use gtk4::prelude::*;
use gtk4::{Entry, Label, Orientation};

pub(crate) const LOCAL_NOTE: &str =
    "Covers the selected symbol, watchlists, positions, movers, and Alpaca's most active stocks. Fundamentals are unavailable.";
pub(crate) const LOCAL_FUNDAMENTALS_NOTE: &str = "Covers the selected symbol, watchlists, positions, movers, and Alpaca's most active stocks. Fundamentals come from TradingView's public scanner and may be delayed.";
pub(crate) const FINNHUB_NOTE: &str = "Covers the selected symbol, watchlists, positions, movers, and Alpaca's most active stocks. Fundamentals come from Finnhub's free API with your key; the first scan is slower, then cached.";
pub(crate) const TRADINGVIEW_NOTE: &str = "Scans US stocks through TradingView's public scanner.";
// The note is also the credit: a surface that shows guest data names Webull.
pub(crate) const WEBULL_NOTE: &str = "Anonymous Webull guest screener: price, market-cap, and volume ranges over US listings, sorted by market cap. It returns the top rows, not paged results.";

/// The histogram picker and its one-line result. The scope is stated in the
/// line itself, so the buckets are never read as the loaded rows.
pub(crate) fn distribution_controls(
    selected: alpa_webull::ScreenerFilter,
) -> (gtk4::Box, gtk4::DropDown, Label) {
    let label = Label::new(Some("Distribution"));
    label.add_css_class("settings-row-detail");
    let dropdown = crate::gui::widgets::custom_drop_down(&[
        alpa_webull::ScreenerFilter::Price.label(),
        alpa_webull::ScreenerFilter::MarketValue.label(),
        alpa_webull::ScreenerFilter::Volume.label(),
    ]);
    dropdown.set_widget_name("screener-distribution");
    dropdown.set_selected(match selected {
        alpa_webull::ScreenerFilter::Price => 0,
        alpa_webull::ScreenerFilter::Volume => 2,
        alpa_webull::ScreenerFilter::MarketValue => 1,
    });
    let row = gtk4::Box::new(Orientation::Horizontal, 8);
    row.append(&label);
    row.append(&dropdown);
    let text = Label::new(None);
    text.add_css_class("settings-row-detail");
    text.set_xalign(0.0);
    text.set_wrap(true);
    let panel = gtk4::Box::new(Orientation::Vertical, 6);
    panel.append(&row);
    panel.append(&text);
    (panel, dropdown, text)
}

/// The Webull histogram as one wrapped line. The scope names the filter that
/// was left out, so the counts are never mistaken for the loaded rows.
pub(crate) fn distribution_text(view: &crate::screen_service::DistributionView) -> String {
    let filter = view.filter.label();
    if let Some(error) = view.error.as_ref() {
        return format!("{filter} distribution unavailable: {error}");
    }
    // The route answers dozens of buckets; show the low end and say how many
    // are hidden rather than pushing the result rows off the panel.
    const SHOWN: usize = 12;
    let buckets = view
        .buckets
        .iter()
        .filter(|bucket| bucket.count > 0)
        .collect::<Vec<_>>();
    let listed = buckets
        .iter()
        .take(SHOWN)
        .map(|bucket| format!("{} {}", format_amount(Some(bucket.from)), bucket.count))
        .collect::<Vec<_>>()
        .join(" · ");
    let hidden = buckets.len().saturating_sub(SHOWN);
    let more = if hidden > 0 {
        format!(" · … {hidden} more buckets")
    } else {
        String::new()
    };
    format!(
        "{filter} distribution · {} listings in the buckets, {filter} filter excluded · {listed}{more}",
        view.total
    )
}

pub(crate) use alpa_domain::SECTORS;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_note_credits_its_source() {
        assert!(WEBULL_NOTE.contains("Webull"));
        assert!(FINNHUB_NOTE.contains("Finnhub"));
        assert!(TRADINGVIEW_NOTE.contains("TradingView"));
    }
}
