//! Page rendering for the stock overview window.

use super::fetch::{CompanyData, Core, EarningsData};
use super::Ctx;
use crate::gui::logos;
use alpa_domain::{format_amount, format_number, format_percent, format_price};
use alpa_finnhub::{EarningsCalendar, InsiderTransaction, NewsItem, Recommendation, Snapshot};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation};
use rust_decimal::prelude::ToPrimitive;

pub(super) fn clear(container: &GtkBox) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

pub(super) fn loading(container: &GtkBox, text: &str) {
    clear(container);
    note(container, text, false);
}

pub(super) fn error(container: &GtkBox, text: &str) {
    clear(container);
    note(container, text, true);
}

pub(super) fn note(container: &GtkBox, text: &str, error: bool) {
    let label = Label::new(Some(text));
    label.add_css_class("settings-row-detail");
    if error {
        label.add_css_class("error-text");
    }
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_max_width_chars(96);
    container.append(&label);
}

fn section(container: &GtkBox, title: &str) {
    let label = Label::new(Some(title));
    label.add_css_class("settings-section");
    label.set_xalign(0.0);
    label.set_margin_top(6);
    container.append(&label);
}

/// Two-column label/value grid.
fn grid(rows: &[(&str, String)]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(18);
    grid.set_row_spacing(5);
    grid.set_margin_top(4);
    for (index, (name, value)) in rows.iter().enumerate() {
        let key = Label::new(Some(*name));
        key.add_css_class("settings-row-detail");
        key.set_xalign(0.0);
        let value = Label::new(Some(value));
        value.set_xalign(0.0);
        value.set_selectable(true);
        grid.attach(&key, 0, index as i32, 1, 1);
        grid.attach(&value, 1, index as i32, 1, 1);
    }
    grid
}

pub(super) fn overview(container: &GtkBox, core: &Core) {
    clear(container);
    if core.bars.is_empty() {
        note(
            container,
            "No daily history is available for this symbol.",
            true,
        );
    } else {
        let chart = super::sparkline::widget(&core.bars, 440, 110);
        container.append(&chart);
        let closes = core
            .bars
            .iter()
            .rev()
            .take(60)
            .filter_map(|bar| bar.close.to_f64())
            .collect::<Vec<_>>();
        if let (Some(high), Some(low)) = (
            closes.iter().copied().reduce(f64::max),
            closes.iter().copied().reduce(f64::min),
        ) {
            note(
                container,
                &format!(
                    "{} sessions · {} to {}",
                    closes.len(),
                    format_price(Some(low)),
                    format_price(Some(high))
                ),
                false,
            );
        }
    }

    if let Some(row) = core.metrics.as_ref() {
        let mut stats = vec![
            ("Price", format_price(row.price)),
            ("Change", format_percent(row.change)),
            ("Volume", format_amount(row.volume)),
            ("Average volume", format_amount(row.average_volume)),
            ("Relative volume", ratio(row.relative_volume)),
            ("RSI (14)", format_number(row.rsi)),
            ("Return 1M", format_percent(row.return_1m)),
            ("Return 1Y", format_percent(row.return_1y)),
        ];
        if let Some(snapshot) = core.snapshot.as_ref() {
            let fundamentals = snapshot.fundamentals();
            stats.splice(
                0..0,
                [
                    ("Market cap", format_amount(fundamentals.market_cap)),
                    ("P/E (TTM)", format_number(fundamentals.pe)),
                    (
                        "Dividend yield",
                        format_percent(fundamentals.dividend_yield),
                    ),
                ],
            );
            if let Some(sector) = fundamentals.sector {
                stats.push(("Sector", sector));
            }
        }
        section(container, "SNAPSHOT");
        container.append(&grid(&stats));
    }

    if let Some(recommendation) = core.recommendation.as_ref() {
        section(container, "ANALYSTS");
        container.append(&grid(&[
            ("Consensus", consensus(recommendation)),
            (
                "Ratings",
                format!(
                    "{} strong buy · {} buy · {} hold · {} sell · {} strong sell",
                    recommendation.strong_buy,
                    recommendation.buy,
                    recommendation.hold,
                    recommendation.sell,
                    recommendation.strong_sell
                ),
            ),
        ]));
    }

    if let Some(earnings) = core.next_earnings.as_ref() {
        section(container, "NEXT EARNINGS");
        container.append(&grid(&[
            ("Date", earnings.date.clone()),
            ("EPS estimate", format_number(earnings.eps_estimate)),
            ("Revenue estimate", format_amount(earnings.revenue_estimate)),
        ]));
    }

    if let Some(error) = core.fundamentals_error.as_deref() {
        note(container, error, false);
    }
    for notice in &core.notices {
        note(container, notice, true);
    }
}

pub(super) fn fundamentals(container: &GtkBox, core: &Core) {
    clear(container);
    let Some(snapshot) = core.snapshot.as_ref() else {
        match core.fundamentals_error.as_deref() {
            Some(error) => note(container, error, true),
            None => note(
                container,
                "Fundamentals are unavailable for this symbol.",
                true,
            ),
        }
        return;
    };
    let profile = &snapshot.profile;
    let mut header = Vec::new();
    if let Some(name) = profile.name.as_deref() {
        header.push(("Name", name.to_string()));
    }
    if let Some(industry) = profile.industry.as_deref() {
        header.push(("Industry", industry.to_string()));
    }
    if let Some(exchange) = profile.exchange.as_deref() {
        header.push(("Exchange", exchange.to_string()));
    }
    if let Some(currency) = profile.currency.as_deref() {
        header.push(("Currency", currency.to_string()));
    }
    if !header.is_empty() {
        section(container, "PROFILE");
        container.append(&grid(&header));
    }
    let groups = metric_groups(snapshot);
    if groups.is_empty() {
        note(
            container,
            "Finnhub returns limited metrics for funds and some symbols.",
            false,
        );
        return;
    }
    for (title, rows) in groups {
        section(container, title);
        container.append(&grid(&rows));
    }
}

pub(super) fn technicals(container: &GtkBox, core: &Core) {
    clear(container);
    let Some(row) = core.metrics.as_ref() else {
        note(
            container,
            "Technical history is unavailable for this symbol.",
            true,
        );
        return;
    };
    let price_vs_sma = |sma: Option<f64>| match (row.price, sma) {
        (Some(price), Some(sma)) if sma > 0.0 => format_percent(Some((price / sma - 1.0) * 100.0)),
        _ => "—".to_string(),
    };
    section(container, "TREND");
    container.append(&grid(&[
        ("RSI (14)", format_number(row.rsi)),
        ("SMA 50", format_price(row.sma50)),
        ("SMA 200", format_price(row.sma200)),
        ("Price vs SMA 50", price_vs_sma(row.sma50)),
        ("Price vs SMA 200", price_vs_sma(row.sma200)),
        ("SMA 50 above SMA 200", yes_no(row.sma50_above_sma200())),
        ("MACD", format_number(row.macd)),
        ("MACD histogram", format_number(row.macd_histogram)),
        ("MACD crossed up", yes_no(row.macd_cross_up)),
    ]));
    section(container, "RANGE");
    container.append(&grid(&[
        ("52-week high", format_price(row.week52_high)),
        ("52-week low", format_price(row.week52_low)),
        ("Off high", format_percent(row.off_high())),
        ("Above low", format_percent(row.above_low())),
        ("Average volume", format_amount(row.average_volume)),
        ("Relative volume", ratio(row.relative_volume)),
    ]));
    section(container, "RETURNS");
    container.append(&grid(&[
        ("1 month", format_percent(row.return_1m)),
        ("3 months", format_percent(row.return_3m)),
        ("6 months", format_percent(row.return_6m)),
        ("1 year", format_percent(row.return_1y)),
    ]));
}

pub(super) fn company(ctx: &Ctx, container: &GtkBox, data: &CompanyData, core: &Core) {
    clear(container);
    if let Some(snapshot) = core.snapshot.as_ref() {
        let profile = &snapshot.profile;
        let mut rows = Vec::new();
        if let Some(name) = profile.name.as_deref() {
            rows.push(("Name", name.to_string()));
        }
        if let Some(ticker) = profile.ticker.as_deref() {
            rows.push(("Ticker", ticker.to_string()));
        }
        if let Some(exchange) = profile.exchange.as_deref() {
            rows.push(("Exchange", exchange.to_string()));
        }
        if let Some(industry) = profile.industry.as_deref() {
            rows.push(("Industry", industry.to_string()));
        }
        if let Some(country) = profile.country.as_deref() {
            rows.push(("Country", country.to_string()));
        }
        if let Some(currency) = profile.currency.as_deref() {
            rows.push(("Currency", currency.to_string()));
        }
        if let Some(ipo) = profile.ipo.as_deref() {
            rows.push(("IPO", ipo.to_string()));
        }
        if let Some(phone) = profile.phone.as_deref() {
            rows.push(("Phone", phone.to_string()));
        }
        if !rows.is_empty() {
            section(container, "PROFILE");
            container.append(&grid(&rows));
        }
        if let Some(site) = profile.weburl.as_deref() {
            section(container, "WEBSITE");
            let link = gtk4::LinkButton::with_label(site, site);
            link.set_halign(gtk4::Align::Start);
            container.append(&link);
        }
    }

    section(container, "PEERS");
    if data.peers.is_empty() {
        note(container, "No peers returned for this symbol.", false);
    } else {
        let flow = gtk4::FlowBox::new();
        flow.set_selection_mode(gtk4::SelectionMode::None);
        flow.set_halign(gtk4::Align::Start);
        flow.set_column_spacing(6);
        flow.set_row_spacing(6);
        flow.set_max_children_per_line(12);
        let own = ctx.symbol.clone();
        for peer in &data.peers {
            if peer.eq_ignore_ascii_case(&own) {
                continue;
            }
            let button = gtk4::Button::new();
            button.add_css_class("peer-chip");
            button.set_tooltip_text(Some(&format!("Show {peer} in this overview")));
            let content = GtkBox::new(Orientation::Horizontal, 6);
            content.append(&logos::widget(peer, 16));
            content.append(&Label::new(Some(peer)));
            button.set_child(Some(&content));
            let on_symbol = ctx.on_symbol.clone();
            let peer = peer.clone();
            button.connect_clicked(move |_| {
                on_symbol(&peer);
            });
            flow.insert(&button, -1);
        }
        container.append(&flow);
    }

    section(container, "INSIDERS");
    if data.insiders.is_empty() {
        note(
            container,
            "No insider filings returned for this symbol.",
            false,
        );
    } else {
        container.append(&insider_table(&data.insiders));
    }
    for notice in &data.notices {
        note(container, notice, true);
    }
}

pub(super) fn news(container: &GtkBox, items: &[NewsItem]) {
    clear(container);
    if items.is_empty() {
        note(container, "No company news in the last two weeks.", false);
        return;
    }
    for item in items {
        let card = GtkBox::new(Orientation::Vertical, 2);
        card.add_css_class("overview-news");
        let head = gtk4::LinkButton::with_label(&item.url, &item.headline);
        head.set_halign(gtk4::Align::Start);
        head.add_css_class("overview-link");
        card.append(&head);
        let when = item
            .published()
            .map(|time| time.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "—".to_string());
        let meta = Label::new(Some(&format!("{when} · {}", item.source)));
        meta.add_css_class("overview-news-meta");
        meta.set_xalign(0.0);
        card.append(&meta);
        if !item.summary.is_empty() {
            let summary = Label::new(Some(&item.summary));
            summary.add_css_class("overview-news-summary");
            summary.set_xalign(0.0);
            summary.set_wrap(true);
            summary.set_max_width_chars(96);
            summary.set_lines(3);
            summary.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            card.append(&summary);
        }
        container.append(&card);
    }
}

pub(super) fn earnings(container: &GtkBox, data: &EarningsData) {
    clear(container);
    section(container, "UPCOMING");
    if data.upcoming.is_empty() {
        note(
            container,
            "No scheduled earnings date in the next 180 days.",
            false,
        );
    } else {
        for entry in &data.upcoming {
            container.append(&grid(&[
                ("Date", entry.date.clone()),
                ("Quarter", quarter(entry)),
                ("EPS estimate", format_number(entry.eps_estimate)),
                ("Revenue estimate", format_amount(entry.revenue_estimate)),
            ]));
        }
    }
    section(container, "REPORTED");
    if data.surprises.is_empty() {
        note(container, "No reported quarters returned.", false);
    } else {
        container.append(&surprise_table(&data.surprises));
    }
    for notice in &data.notices {
        note(container, notice, true);
    }
}

fn insider_table(rows: &[InsiderTransaction]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(14);
    grid.set_row_spacing(4);
    for (column, title) in ["DATE", "INSIDER", "TYPE", "SHARES", "PRICE"]
        .iter()
        .enumerate()
    {
        let label = Label::new(Some(title));
        label.add_css_class("settings-section");
        label.set_xalign(0.0);
        grid.attach(&label, column as i32, 0, 1, 1);
    }
    for (index, row) in rows.iter().enumerate() {
        let kind = if row.is_sale() { "Sale" } else { "Other" };
        let shares = row
            .change
            .map(|change| format!("{change:+.0}"))
            .unwrap_or_else(|| "—".to_string());
        for (column, value) in [
            row.transaction_date.clone(),
            truncate(&row.name, 26),
            kind.to_string(),
            shares,
            format_price(row.transaction_price),
        ]
        .into_iter()
        .enumerate()
        {
            let label = Label::new(Some(&value));
            label.set_xalign(0.0);
            grid.attach(&label, column as i32, index as i32 + 1, 1, 1);
        }
    }
    grid
}

fn surprise_table(rows: &[alpa_finnhub::EarningsSurprise]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(18);
    grid.set_row_spacing(4);
    for (column, title) in ["QUARTER", "PERIOD", "EPS EST.", "EPS ACTUAL", "SURPRISE"]
        .iter()
        .enumerate()
    {
        let label = Label::new(Some(title));
        label.add_css_class("settings-section");
        label.set_xalign(0.0);
        grid.attach(&label, column as i32, 0, 1, 1);
    }
    for (index, row) in rows.iter().enumerate() {
        let quarter = match (row.year, row.quarter) {
            (Some(year), Some(quarter)) => format!("{year} Q{quarter}"),
            _ => "—".to_string(),
        };
        for (column, value) in [
            quarter,
            row.period.clone(),
            format_number(row.estimate),
            format_number(row.actual),
            format_percent(row.surprise_percent),
        ]
        .into_iter()
        .enumerate()
        {
            let label = Label::new(Some(&value));
            label.set_xalign(0.0);
            grid.attach(&label, column as i32, index as i32 + 1, 1, 1);
        }
    }
    grid
}

fn consensus(row: &Recommendation) -> String {
    let label = match row.score() {
        Some(score) if score >= 0.5 => "Strong buy",
        Some(score) if score >= 0.15 => "Buy",
        Some(score) if score <= -0.5 => "Strong sell",
        Some(score) if score <= -0.15 => "Sell",
        Some(_) => "Hold",
        None => "No ratings",
    };
    if row.period.is_empty() {
        label.to_string()
    } else {
        format!("{label} · {}", row.period)
    }
}

fn quarter(entry: &EarningsCalendar) -> String {
    match (entry.year, entry.quarter) {
        (Some(year), Some(quarter)) => format!("{year} Q{quarter}"),
        _ => "—".to_string(),
    }
}

fn ratio(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) => format!("{value:.2}x"),
        None => "—".to_string(),
    }
}

fn yes_no(value: Option<bool>) -> String {
    match value {
        Some(true) => "Yes".to_string(),
        Some(false) => "No".to_string(),
        None => "—".to_string(),
    }
}

fn truncate(text: &str, limit: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out = text
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>();
    out.push('…');
    out
}

#[derive(Clone, Copy)]
enum Kind {
    Millions,
    Percent,
    Price,
    Ratio,
    Volume,
}

const METRICS: &[(&str, &str, &str, Kind)] = &[
    (
        "VALUATION",
        "marketCapitalization",
        "Market cap",
        Kind::Millions,
    ),
    ("VALUATION", "peTTM", "P/E (TTM)", Kind::Ratio),
    ("VALUATION", "pb", "Price / book", Kind::Ratio),
    ("VALUATION", "psTTM", "Price / sales", Kind::Ratio),
    ("VALUATION", "pcfShareTTM", "Price / cash flow", Kind::Ratio),
    (
        "VALUATION",
        "enterpriseValue",
        "Enterprise value",
        Kind::Millions,
    ),
    (
        "PROFITABILITY",
        "grossMarginTTM",
        "Gross margin",
        Kind::Percent,
    ),
    (
        "PROFITABILITY",
        "operatingMarginTTM",
        "Operating margin",
        Kind::Percent,
    ),
    (
        "PROFITABILITY",
        "netProfitMarginTTM",
        "Net margin",
        Kind::Percent,
    ),
    ("PROFITABILITY", "roeTTM", "Return on equity", Kind::Percent),
    ("PROFITABILITY", "roaTTM", "Return on assets", Kind::Percent),
    (
        "GROWTH",
        "revenueGrowthTTMYoy",
        "Revenue growth (YoY)",
        Kind::Percent,
    ),
    (
        "GROWTH",
        "epsGrowthTTMYoy",
        "EPS growth (YoY)",
        Kind::Percent,
    ),
    (
        "GROWTH",
        "revenueGrowth3Y",
        "Revenue growth (3Y)",
        Kind::Percent,
    ),
    ("GROWTH", "epsGrowth3Y", "EPS growth (3Y)", Kind::Percent),
    (
        "FINANCIAL HEALTH",
        "totalDebt/totalEquityQuarterly",
        "Debt / equity",
        Kind::Ratio,
    ),
    (
        "FINANCIAL HEALTH",
        "currentRatioQuarterly",
        "Current ratio",
        Kind::Ratio,
    ),
    (
        "FINANCIAL HEALTH",
        "quickRatioQuarterly",
        "Quick ratio",
        Kind::Ratio,
    ),
    (
        "FINANCIAL HEALTH",
        "netInterestCoverageTTM",
        "Interest coverage",
        Kind::Ratio,
    ),
    (
        "DIVIDENDS",
        "dividendYieldIndicatedAnnual",
        "Dividend yield",
        Kind::Percent,
    ),
    (
        "DIVIDENDS",
        "dividendPerShareTTM",
        "Dividend / share",
        Kind::Price,
    ),
    ("DIVIDENDS", "payoutRatioTTM", "Payout ratio", Kind::Percent),
    ("PER SHARE", "epsTTM", "EPS (TTM)", Kind::Price),
    (
        "PER SHARE",
        "bookValuePerShareQuarterly",
        "Book value / share",
        Kind::Price,
    ),
    (
        "PER SHARE",
        "revenuePerShareTTM",
        "Revenue / share",
        Kind::Price,
    ),
    (
        "PER SHARE",
        "freeCashFlowPerShareTTM",
        "Free cash flow / share",
        Kind::Price,
    ),
    ("MARKET", "beta", "Beta", Kind::Ratio),
    ("MARKET", "52WeekHigh", "52-week high", Kind::Price),
    ("MARKET", "52WeekLow", "52-week low", Kind::Price),
    (
        "MARKET",
        "10DayAverageTradingVolume",
        "10-day average volume",
        Kind::Volume,
    ),
    (
        "MARKET",
        "3MonthAverageTradingVolume",
        "3-month average volume",
        Kind::Volume,
    ),
    (
        "RETURNS",
        "52WeekPriceReturnDaily",
        "1-year return",
        Kind::Percent,
    ),
    (
        "RETURNS",
        "ytdPriceReturnDaily",
        "Year to date",
        Kind::Percent,
    ),
    (
        "RETURNS",
        "13WeekPriceReturnDaily",
        "13-week return",
        Kind::Percent,
    ),
    (
        "RETURNS",
        "26WeekPriceReturnDaily",
        "26-week return",
        Kind::Percent,
    ),
    (
        "RETURNS",
        "5DayPriceReturnDaily",
        "5-day return",
        Kind::Percent,
    ),
];

fn metric_groups(snapshot: &Snapshot) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    let mut groups: Vec<(&'static str, Vec<(&'static str, String)>)> = Vec::new();
    for (group, key, label, kind) in METRICS {
        let Some(value) = snapshot.metric(key) else {
            continue;
        };
        let value = match kind {
            Kind::Millions if *key == "marketCapitalization" => {
                format_amount(snapshot.profile.market_cap.or(Some(value * 1_000_000.0)))
            }
            Kind::Millions => format_amount(Some(value * 1_000_000.0)),
            Kind::Percent => format_percent(Some(value)),
            Kind::Price => format_price(Some(value)),
            Kind::Ratio => format_number(Some(value)),
            Kind::Volume => format_amount(Some(value * 1_000_000.0)),
        };
        match groups.last_mut() {
            Some((name, rows)) if *name == *group => rows.push((label, value)),
            _ => groups.push((group, vec![(label, value)])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_finnhub::Profile;
    use std::collections::BTreeMap;

    #[test]
    fn metric_groups_prefer_the_profile_market_cap() {
        let snapshot = Snapshot {
            profile: Profile {
                market_cap: Some(4_830_000_000_000.0),
                ..Profile::default()
            },
            metrics: BTreeMap::from([
                (
                    "marketCapitalization".to_string(),
                    serde_json::json!(4_840_000.0),
                ),
                ("peTTM".to_string(), serde_json::json!(36.65)),
                ("grossMarginTTM".to_string(), serde_json::json!(48.79)),
            ]),
            ..Snapshot::default()
        };
        let groups = metric_groups(&snapshot);
        assert_eq!(groups[0].0, "VALUATION");
        assert_eq!(groups[0].1[0].0, "Market cap");
        assert_eq!(groups[0].1[0].1, "4.83T");
        assert!(groups[0].1.iter().any(|(_, value)| value == "36.65"));
        assert_eq!(groups[1].0, "PROFITABILITY");
        assert!(groups[1].1[0].1.contains("48.79"));
    }

    #[test]
    fn missing_metrics_are_skipped() {
        let groups = metric_groups(&Snapshot::default());
        assert!(groups.is_empty());
    }

    #[test]
    fn consensus_uses_the_weighted_score() {
        let row = Recommendation {
            period: "2026-12-01".to_string(),
            strong_buy: 12,
            buy: 21,
            hold: 13,
            sell: 3,
            strong_sell: 2,
            ..Recommendation::default()
        };
        assert_eq!(consensus(&row), "Buy · 2026-12-01");
        assert_eq!(
            consensus(&Recommendation {
                strong_buy: 30,
                ..Recommendation::default()
            }),
            "Strong buy"
        );
        assert_eq!(consensus(&Recommendation::default()), "No ratings");
    }

    #[test]
    fn short_names_are_truncated_on_a_char_boundary() {
        assert_eq!(truncate("Apple Inc.", 28), "Apple Inc.");
        assert_eq!(truncate("Ünïcode Corporation Limited", 8), "Ünïcode…");
    }
}
