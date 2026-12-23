mod company;
mod metrics;
mod technicals;
mod viz;
mod widgets;

pub(super) use company::{company, earnings, news};
pub(super) use technicals::technicals;
pub(super) use widgets::{error, loading};

use super::fetch::Core;
use alpa_domain::{format_amount, format_number, format_percent, format_price};
#[cfg(test)]
use alpa_finnhub::{Recommendation, Snapshot};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation};
use metrics::metric_groups;
use rust_decimal::prelude::ToPrimitive;
#[cfg(test)]
use widgets::truncate;
use widgets::{
    card, card_grid, clear, consensus, dashboard_grid, detail_grid, metric_flow, metric_tiles,
    note, notice, text_label,
};

fn dashboard_column() -> GtkBox {
    let column = GtkBox::new(Orientation::Vertical, 14);
    column.add_css_class("overview-dashboard-column");
    column.set_hexpand(true);
    column
}

fn data_notes(container: &GtkBox, core: &Core) {
    if core.notices.is_empty() {
        return;
    }
    let (card, body) = card("DATA NOTES", Some("Provider and coverage messages"));
    for message in &core.notices {
        note(&body, message, true);
    }
    container.append(&card);
}

pub(super) fn overview(container: &GtkBox, core: &Core) {
    clear(container);
    let left = dashboard_column();
    let right = dashboard_column();

    let (chart_card, chart_body) =
        card("PRICE · 60 SESSIONS", Some("Daily closing prices · Alpaca"));
    if core.bars.is_empty() {
        note(
            &chart_body,
            "No daily history is available for this symbol.",
            true,
        );
    } else {
        chart_body.append(&super::sparkline::widget(&core.bars, 640, 130));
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
            chart_body.append(&text_label(
                &format!(
                    "{} sessions · {} to {}",
                    closes.len(),
                    format_price(Some(low)),
                    format_price(Some(high))
                ),
                "overview-chart-meta",
            ));
        }
    }
    left.append(&chart_card);

    let (analyst_card, analyst_body) = card(
        "ANALYST CONSENSUS",
        Some("Latest Finnhub recommendation period"),
    );
    if let Some(recommendation) = core.recommendation.as_ref() {
        analyst_body.append(&text_label(
            &consensus(recommendation),
            "overview-consensus",
        ));
        analyst_body.append(&viz::analyst_bar(recommendation));
    } else {
        note(
            &analyst_body,
            "No analyst recommendation data is available.",
            false,
        );
    }
    left.append(&analyst_card);

    let (snapshot_card, snapshot_body) = card(
        "SNAPSHOT",
        Some("Quote, returns, fundamentals, and technical context"),
    );
    let mut stats = Vec::new();
    let mut sector = None;
    if let Some(snapshot) = core.snapshot.as_ref() {
        let fundamentals = snapshot.fundamentals();
        stats.extend([
            ("Market cap", format_amount(fundamentals.market_cap)),
            ("P/E (TTM)", format_number(fundamentals.pe)),
            (
                "Dividend yield",
                format_percent(fundamentals.dividend_yield),
            ),
        ]);
        sector = fundamentals.sector.clone();
    }
    if let Some(row) = core.metrics.as_ref() {
        stats.extend([
            ("Volume", format_amount(row.volume)),
            ("Average volume", format_amount(row.average_volume)),
            ("Relative volume", widgets::ratio(row.relative_volume)),
            ("RSI (14)", format_number(row.rsi)),
        ]);
        if sector.is_none() && !row.sector.is_empty() {
            sector = Some(row.sector.clone());
        }
    }
    if stats.is_empty() && sector.is_none() {
        note(&snapshot_body, "No snapshot data is available.", false);
    } else {
        if !stats.is_empty() {
            snapshot_body.append(&metric_tiles(&stats));
        }
        if let Some(row) = core.metrics.as_ref() {
            snapshot_body.append(&viz::return_tiles(&[
                ("1M RETURN", row.return_1m),
                ("1Y RETURN", row.return_1y),
            ]));
        }
        if let Some(sector) = sector.filter(|sector| !sector.is_empty()) {
            snapshot_body.append(&detail_grid(&[("Sector", sector)]));
        }
    }
    right.append(&snapshot_card);

    let (earnings_card, earnings_body) = card(
        "NEXT EARNINGS",
        Some("Scheduled dates within the next 180 days"),
    );
    if let Some(earnings) = core.next_earnings.as_ref() {
        earnings_body.append(&detail_grid(&[
            ("Date", earnings.date.clone()),
            ("EPS estimate", format_number(earnings.eps_estimate)),
            ("Revenue estimate", format_amount(earnings.revenue_estimate)),
        ]));
    } else {
        note(
            &earnings_body,
            "No upcoming earnings data is available.",
            false,
        );
    }
    right.append(&earnings_card);

    if let Some(error) = core.fundamentals_error.as_deref() {
        container.append(&notice(error, false));
    }
    container.append(&dashboard_grid(left, right));
    data_notes(container, core);
}

pub(super) fn fundamentals(container: &GtkBox, core: &Core) {
    clear(container);
    let Some(snapshot) = core.snapshot.as_ref() else {
        let message = core
            .fundamentals_error
            .as_deref()
            .unwrap_or("Fundamentals are unavailable for this symbol.");
        container.append(&notice(message, true));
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
        let (card, body) = card("COMPANY PROFILE", Some("Finnhub company metadata"));
        body.append(&metric_flow(&header, 3));
        container.append(&card);
    }

    let groups = metric_groups(snapshot);
    if groups.is_empty() {
        container.append(&notice(
            "Finnhub returns limited metrics for funds and some symbols.",
            false,
        ));
        return;
    }
    let cards = groups
        .into_iter()
        .map(|(title, rows)| {
            let (card, body) = card(title, None);
            body.append(&detail_grid(&rows));
            card
        })
        .collect();
    container.append(&card_grid(cards, 3));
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
