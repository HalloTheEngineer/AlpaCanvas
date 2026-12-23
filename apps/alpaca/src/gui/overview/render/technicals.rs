use super::super::fetch::Core;
use super::{viz, widgets};
use alpa_domain::{format_amount, format_number, format_percent, format_price};
use gtk4::prelude::*;
use gtk4::Box as GtkBox;
use widgets::{card, card_grid, clear, detail_grid, metric_tiles, notice, text_label};

pub(crate) fn technicals(container: &GtkBox, core: &Core) {
    clear(container);
    let Some(row) = core.metrics.as_ref() else {
        container.append(&notice(
            "Technical history is unavailable for this symbol.",
            true,
        ));
        return;
    };
    container.append(&text_label(
        "Computed from up to 260 daily Alpaca bars",
        "overview-page-intro",
    ));

    let price_vs_sma = |sma: Option<f64>| match (row.price, sma) {
        (Some(price), Some(sma)) if sma > 0.0 => format_percent(Some((price / sma - 1.0) * 100.0)),
        _ => "—".to_string(),
    };
    let (trend_card, trend_body) = card("TREND", Some("Price versus its moving averages"));
    trend_body.append(&detail_grid(&[
        ("RSI (14)", format_number(row.rsi)),
        ("SMA 50", format_price(row.sma50)),
        ("SMA 200", format_price(row.sma200)),
        ("Price vs SMA 50", price_vs_sma(row.sma50)),
        ("Price vs SMA 200", price_vs_sma(row.sma200)),
        (
            "SMA 50 above SMA 200",
            widgets::yes_no(row.sma50_above_sma200()),
        ),
    ]));
    let (momentum_card, momentum_body) = card("MOMENTUM", Some("MACD and signal-line context"));
    momentum_body.append(&detail_grid(&[
        ("MACD", format_number(row.macd)),
        ("MACD histogram", format_number(row.macd_histogram)),
        ("MACD crossed up", widgets::yes_no(row.macd_cross_up)),
    ]));
    container.append(&card_grid(vec![trend_card, momentum_card], 2));

    let (range_card, range_body) = card(
        "52-WEEK RANGE",
        Some("Current price within the trailing high/low range"),
    );
    if let (Some(price), Some(low), Some(high)) = (row.price, row.week52_low, row.week52_high) {
        if let Some(bar) = viz::range_bar(price, low, high) {
            range_body.append(&bar);
        }
    }
    range_body.append(&metric_tiles(&[
        ("52-week high", format_price(row.week52_high)),
        ("52-week low", format_price(row.week52_low)),
        ("Off high", format_percent(row.off_high())),
        ("Above low", format_percent(row.above_low())),
    ]));

    let (volume_card, volume_body) =
        card("VOLUME", Some("Latest session versus the 10-day average"));
    volume_body.append(&metric_tiles(&[
        ("Average volume", format_amount(row.average_volume)),
        ("Relative volume", widgets::ratio(row.relative_volume)),
    ]));
    container.append(&card_grid(vec![range_card, volume_card], 2));

    let (returns_card, returns_body) = card(
        "TRAILING RETURNS",
        Some("Price returns over standard trading-session windows"),
    );
    returns_body.append(&viz::return_tiles(&[
        ("1 MONTH", row.return_1m),
        ("3 MONTHS", row.return_3m),
        ("6 MONTHS", row.return_6m),
        ("1 YEAR", row.return_1y),
    ]));
    container.append(&returns_card);
}
