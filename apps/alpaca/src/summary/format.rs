//! Render the summary block.
//!
//! A pure function over `Summary`: no clock, no network, no formatting that
//! depends on where it runs. Every absent value is the literal `N/A`, so a
//! reader can tell "we did not read it" from "it is zero".

use super::{Metric, Pair, RatingChange, Session, Summary, SymbolSummary};

/// The literal every missing value becomes.
pub(crate) const MISSING: &str = "N/A";

/// Render the whole block.
pub(crate) fn render(summary: &Summary) -> String {
    let mut out = String::new();
    out.push_str("[MARKET_SNAPSHOT]\n");
    out.push_str(&format!(
        "as_of: {} | session: {} | eur_usd: {}\n",
        summary
            .as_of
            .map(|at| at.format("%Y-%m-%dT%H:%MZ").to_string())
            .unwrap_or_else(|| MISSING.to_string()),
        summary.session.map(Session::label).unwrap_or(MISSING),
        metric(summary.eur_usd, 4, ""),
    ));
    out.push_str("macro:\n");
    out.push_str(&format!(
        "- SPY: {} | QQQ: {} | VIX: {}\n",
        pair(summary.spy),
        pair(summary.qqq),
        metric(summary.vix, 2, ""),
    ));
    out.push_str(&format!(
        "- US10Y: {} | WTI: {} | SOXX: {}\n",
        metric(summary.us10y, 2, "%"),
        metric(summary.wti, 2, ""),
        pair(summary.soxx),
    ));
    out.push_str(&format!("events_14d: {}\n\n", events(&summary.events)));
    out.push_str("[WATCHLIST_DATA]\n");
    for symbol in &summary.symbols {
        out.push('\n');
        out.push_str(&section(symbol));
    }
    out
}

/// One `### TICKER` section.
fn section(symbol: &SymbolSummary) -> String {
    let mut out = format!("### {}\n", symbol.symbol);
    out.push_str(&format!(
        "price: {} (ext: {}) | perf: 1D={} 1W={} 1M={} YTD={}\n",
        price(symbol.price),
        percent(symbol.extended),
        percent(symbol.perf_1d),
        percent(symbol.perf_1w),
        percent(symbol.perf_1m),
        percent(symbol.perf_ytd),
    ));
    out.push_str(&format!(
        "range_52w: {} - {} | levels: {}\n",
        price(symbol.low_52w),
        price(symbol.high_52w),
        match symbol.pivots {
            Some(pivots) => format!(
                "S1={} S2={} | R1={} R2={}",
                price(Some(pivots.s1)),
                price(Some(pivots.s2)),
                price(Some(pivots.r1)),
                price(Some(pivots.r2)),
            ),
            None => MISSING.to_string(),
        },
    ));
    out.push_str(&format!(
        "tech: RSI14={} | vs_SMA50={} | vs_SMA200={} | rel_vol={}{}\n",
        number(symbol.rsi, 2),
        percent(symbol.vs_sma50),
        percent(symbol.vs_sma200),
        match symbol.rel_vol {
            Some(value) => format!("{value:.2}x"),
            None => MISSING.to_string(),
        },
        // The session the bars cover, so a holiday or a cache hit is visible.
        match symbol.bars_date {
            Some(date) => format!(" | bars={date}"),
            None => String::new(),
        },
    ));
    if !symbol.crypto {
        // A crypto pair has no balance sheet, coverage or earnings, so the
        // equity lines are left out instead of drawn as nine `N/A`s.
        out.push_str(&format!(
            "fund: mcap={} | ev={} | cash={} | debt={} | ev_sales_fwd={} | pe_fwd={} | pe_ttm={} | ev_sales_ttm={}\n",
            compact(symbol.market_cap),
            compact(symbol.enterprise_value),
            dated(compact(symbol.cash), symbol.cash_date),
            dated(compact(symbol.debt), symbol.debt_date),
            // Forward multiples need forward estimates we do not read; a number
            // here would be an estimate, which the block's own rules forbid.
            MISSING,
            MISSING,
            multiple(symbol.pe_ttm, symbol.pe_ttm_basis, symbol.pe_ttm_period),
            multiple(
                symbol.ev_sales_ttm,
                symbol.ev_sales_basis,
                symbol.ev_sales_period,
            ),
        ));
        out.push_str(&format!(
            "guide: rev_q={} | rev_fy={} | capex_fy={} | prof_status={}\n",
            // Company guidance is not published by any source we read.
            MISSING,
            MISSING,
            MISSING,
            match symbol.profitable {
                Some(true) => "profitable".to_string(),
                Some(false) => "loss-making".to_string(),
                // A provider margin is the fallback when the filings are silent.
                None => match symbol.net_margin {
                    Some(margin) if margin >= 0.0 => "profitable".to_string(),
                    Some(_) => "loss-making".to_string(),
                    None => MISSING.to_string(),
                },
            },
        ));
        out.push_str(&format!(
            "analysts: B/H/S={} | median_pt={} | avg_pt={} | recent={}\n",
            match symbol.rating {
                Some(rating) => format!(
                    "{}/{}/{}{}",
                    rating.buy,
                    rating.hold,
                    rating.sell,
                    match symbol.rating_period {
                        // The month the counts describe, so stale coverage shows.
                        Some(period) => format!(" ({})", period.format("%Y-%m")),
                        None => String::new(),
                    },
                ),
                None => MISSING.to_string(),
            },
            price(symbol.median_pt),
            price(symbol.avg_pt),
            recent(&symbol.recent),
        ));
        out.push_str(&format!(
            "next_earnings: {}\n",
            match symbol.next_earnings {
                Some(next) => format!(
                    "{} (est_rev={}, est_eps={})",
                    next.date,
                    compact_or(next.estimate_revenue),
                    number(next.estimate_eps, 2),
                ),
                None => MISSING.to_string(),
            },
        ));
    }
    out.push_str("news_14d:\n");
    if symbol.news.is_empty() {
        out.push_str(&format!("- {MISSING}\n"));
    } else {
        for line in &symbol.news {
            out.push_str(&format!("- {}: {}\n", line.date, line.text));
        }
    }
    out
}

fn events(events: &[String]) -> String {
    if events.is_empty() {
        return "[]".to_string();
    }
    format!("[{}]", events.join("; "))
}

fn recent(changes: &[RatingChange]) -> String {
    if changes.is_empty() {
        return MISSING.to_string();
    }
    let lines = changes
        .iter()
        .map(|change| {
            if change.target {
                // A target move reads with prices; the old target is shown only
                // when the sentence states it.
                let mut text = format!(
                    "{} {} {} target to {}",
                    change.date, change.firm, change.action, change.to
                );
                if !change.from.is_empty() {
                    text.push_str(&format!(" (from {})", change.from));
                }
                return text;
            }
            let mut text = format!(
                "{} {} {} {}->{}",
                change.date, change.firm, change.action, change.from, change.to
            );
            if let Some(reason) = change.reason.as_deref().filter(|reason| !reason.is_empty()) {
                text.push_str(": ");
                text.push_str(reason);
            }
            text
        })
        .collect::<Vec<_>>();
    format!("[{}]", lines.join("; "))
}

/// `price (1D% / 1W%)`, as the snapshot line reads.
fn pair(pair: Pair) -> String {
    format!(
        "{} ({} / {})",
        price(pair.price),
        percent(pair.day),
        percent(pair.week)
    )
}

/// A multiple with what it is computed over, so a fiscal-year figure cannot be
/// read as a trailing-twelve-month one.
fn multiple(
    value: Option<f64>,
    basis: Option<super::Basis>,
    period: Option<chrono::NaiveDate>,
) -> String {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return MISSING.to_string();
    };
    match (basis, period) {
        // A fiscal-year figure says so, and says which year, so it is never
        // read as a trailing-twelve-month one.
        (Some(basis), Some(period)) => {
            format!("{value:.2} ({basis} {period})", basis = basis.label())
        }
        (Some(basis), None) => format!("{value:.2} ({})", basis.label()),
        (None, _) => format!("{value:.2}"),
    }
}

/// A value and the day its source states, when it states one.
fn dated(value: String, date: Option<chrono::NaiveDate>) -> String {
    match date {
        Some(date) if value != MISSING => format!("{value} ({date})"),
        _ => value,
    }
}

/// A value with the day it was observed, when that day matters.
fn metric(value: Metric, places: usize, suffix: &str) -> String {
    let base = number(value.value, places);
    let base = if base == MISSING {
        base
    } else {
        format!("{base}{suffix}")
    };
    match value.date {
        Some(date) => format!("{base} ({date})"),
        None => base,
    }
}

fn price(value: Option<f64>) -> String {
    number(value, 2)
}

fn percent(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => format!("{value:+.2}%"),
        _ => MISSING.to_string(),
    }
}

fn number(value: Option<f64>, places: usize) -> String {
    match value {
        Some(value) if value.is_finite() => format!("{value:.places$}"),
        _ => MISSING.to_string(),
    }
}

/// Market caps and balance-sheet totals read as `3.28T`, `125.4B`, `980.2M`.
fn compact(value: Option<f64>) -> String {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return MISSING.to_string();
    };
    // A stated zero is a figure, not a rounding artifact.
    if value == 0.0 {
        return "0".to_string();
    }
    let magnitude = value.abs();
    let (scaled, suffix) = if magnitude >= 1e12 {
        (value / 1e12, "T")
    } else if magnitude >= 1e9 {
        (value / 1e9, "B")
    } else if magnitude >= 1e6 {
        (value / 1e6, "M")
    } else if magnitude >= 1e3 {
        (value / 1e3, "K")
    } else {
        (value, "")
    };
    format!("{scaled:.2}{suffix}")
}

fn compact_or(value: Option<f64>) -> String {
    match value {
        Some(value) => compact(Some(value)),
        None => MISSING.to_string(),
    }
}

/// A news bullet has to be one line: a provider headline can carry newlines.
pub(crate) fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summary::{Basis, NewsLine, NextEarnings, Pivots, RatingCounts};

    fn symbol() -> SymbolSummary {
        SymbolSummary {
            symbol: "AAPL".to_string(),
            crypto: false,
            price: Some(218.04),
            extended: Some(-0.11),
            perf_1d: Some(0.42),
            perf_1w: Some(1.1),
            perf_1m: Some(2.3),
            perf_ytd: Some(12.4),
            low_52w: Some(164.08),
            high_52w: Some(260.1),
            pivots: Some(Pivots {
                s1: 214.02,
                s2: 209.1,
                r1: 222.1,
                r2: 228.05,
            }),
            rsi: Some(58.2),
            vs_sma50: Some(1.4),
            vs_sma200: Some(6.2),
            rel_vol: Some(1.12),
            bars_date: Some("2026-12-24".parse().unwrap()),
            market_cap: Some(3.28e12),
            enterprise_value: Some(3.31e12),
            cash: Some(65.2e9),
            cash_date: Some("2025-09-27".parse().unwrap()),
            debt: Some(111.1e9),
            debt_date: Some("2025-09-27".parse().unwrap()),
            pe_ttm: Some(31.42),
            pe_ttm_basis: Some(Basis::Ttm),
            pe_ttm_period: Some("2026-09-30".parse().unwrap()),
            ev_sales_ttm: Some(8.13),
            ev_sales_basis: Some(Basis::Fy),
            ev_sales_period: Some("2025-09-27".parse().unwrap()),
            net_margin: Some(24.3),
            profitable: Some(true),
            rating: Some(RatingCounts {
                buy: 21,
                hold: 13,
                sell: 5,
            }),
            rating_period: Some("2026-12-01".parse().unwrap()),
            median_pt: Some(250.0),
            avg_pt: Some(247.5),
            recent: vec![RatingChange {
                target: false,
                date: "2026-12-15".parse().unwrap(),
                firm: "Morgan Stanley".to_string(),
                action: "upgrade".to_string(),
                from: "Hold".to_string(),
                to: "Overweight".to_string(),
                reason: Some("services mix".to_string()),
            }],
            next_earnings: Some(NextEarnings {
                date: "2027-01-27".parse().unwrap(),
                estimate_revenue: Some(124.3e9),
                estimate_eps: Some(2.96),
                slot: Some("amc"),
            }),
            news: vec![NewsLine {
                date: "2026-12-20".parse().unwrap(),
                text: "Supplier raised December build plans.".to_string(),
            }],
        }
    }

    #[test]
    fn a_target_move_reads_with_its_price() {
        let date = "2026-12-28".parse().unwrap();
        let target = |from: &str| RatingChange {
            date,
            firm: "Wells Fargo".to_string(),
            action: "cut".to_string(),
            from: from.to_string(),
            to: "100.00".to_string(),
            reason: None,
            target: true,
        };
        assert_eq!(
            recent(&[target(""), target("150.00")]),
            "[2026-12-28 Wells Fargo cut target to 100.00; 2026-12-28 Wells Fargo cut target to 100.00 (from 150.00)]"
        );
    }

    #[test]
    fn a_stated_zero_is_not_a_rounding_slip() {
        assert_eq!(compact(Some(0.0)), "0");
    }

    #[test]
    fn a_full_section_reads_as_the_format_says() {
        let summary = Summary {
            as_of: Some("2026-12-28T17:42:00Z".parse().unwrap()),
            session: Some(Session::Regular),
            eur_usd: Metric {
                value: Some(1.0693),
                date: Some("2026-12-18".parse().unwrap()),
            },
            spy: Pair {
                price: Some(590.81),
                day: Some(0.42),
                week: Some(1.1),
            },
            qqq: Pair::default(),
            soxx: Pair::default(),
            vix: Metric {
                value: Some(14.82),
                date: Some("2026-12-24".parse().unwrap()),
            },
            us10y: Metric {
                value: Some(4.12),
                date: Some("2026-12-24".parse().unwrap()),
            },
            wti: Metric::default(),
            events: vec!["2027-01-05: AAPL earnings (FY2027 Q1)".to_string()],
            symbols: vec![symbol()],
        };
        let text = render(&summary);
        assert!(text.starts_with("[MARKET_SNAPSHOT]\n"));
        assert!(
            text.contains("as_of: 2026-12-28T17:42Z | session: REG | eur_usd: 1.0693 (2026-12-18)")
        );
        assert!(text.contains(
            "- SPY: 590.81 (+0.42% / +1.10%) | QQQ: N/A (N/A / N/A) | VIX: 14.82 (2026-12-24)"
        ));
        assert!(text.contains("events_14d: [2027-01-05: AAPL earnings (FY2027 Q1)]"));
        assert!(text.contains("### AAPL"));
        assert!(text.contains(
            "price: 218.04 (ext: -0.11%) | perf: 1D=+0.42% 1W=+1.10% 1M=+2.30% YTD=+12.40%"
        ));
        assert!(text.contains(
            "range_52w: 164.08 - 260.10 | levels: S1=214.02 S2=209.10 | R1=222.10 R2=228.05"
        ));
        assert!(text.contains(
            "tech: RSI14=58.20 | vs_SMA50=+1.40% | vs_SMA200=+6.20% | rel_vol=1.12x | bars=2026-12-24"
        ));
        assert!(text.contains(
            "fund: mcap=3.28T | ev=3.31T | cash=65.20B (2025-09-27) | debt=111.10B (2025-09-27) | ev_sales_fwd=N/A | pe_fwd=N/A | pe_ttm=31.42 (TTM 2026-09-30) | ev_sales_ttm=8.13 (FY 2025-09-27)"
        ));
        assert!(
            text.contains("guide: rev_q=N/A | rev_fy=N/A | capex_fy=N/A | prof_status=profitable")
        );
        assert!(text.contains("analysts: B/H/S=21/13/5 (2026-12) | median_pt=250.00 | avg_pt=247.50 | recent=[2026-12-15 Morgan Stanley upgrade Hold->Overweight: services mix]"));
        assert!(text.contains("next_earnings: 2027-01-27 (est_rev=124.30B, est_eps=2.96)"));
        assert!(text.contains("news_14d:\n- 2026-12-20: Supplier raised December build plans.\n"));
    }

    #[test]
    fn every_missing_value_is_the_literal_not_a_zero() {
        let summary = Summary {
            symbols: vec![SymbolSummary {
                symbol: "MSFT".to_string(),
                ..SymbolSummary::default()
            }],
            ..Summary::default()
        };
        let text = render(&summary);
        assert!(text.contains("price: N/A (ext: N/A) | perf: 1D=N/A 1W=N/A 1M=N/A YTD=N/A"));
        assert!(text.contains("levels: N/A"));
        assert!(text.contains("fund: mcap=N/A | ev=N/A | cash=N/A | debt=N/A"));
        assert!(text.contains("guide: rev_q=N/A | rev_fy=N/A | capex_fy=N/A | prof_status=N/A"));
        assert!(text.contains("analysts: B/H/S=N/A | median_pt=N/A | avg_pt=N/A | recent=N/A"));
        assert!(text.contains("next_earnings: N/A"));
        assert!(text.contains("news_14d:\n- N/A"));
        assert!(text.contains("as_of: N/A | session: N/A"));
        // A zero would read as a measured value; it must not appear for a
        // field that was never read.
        assert!(!text.contains("0.00"));
    }

    #[test]
    fn a_bullet_cannot_carry_a_newline() {
        assert_eq!(single_line("A  line\nwith\tbreaks "), "A line with breaks");
    }

    #[test]
    fn a_loss_making_company_says_so() {
        let summary = Summary {
            symbols: vec![SymbolSummary {
                symbol: "LOSS".to_string(),
                net_margin: Some(-12.5),
                profitable: None,
                ..SymbolSummary::default()
            }],
            ..Summary::default()
        };
        assert!(render(&summary).contains("prof_status=loss-making"));
    }

    #[test]
    fn a_crypto_section_leaves_out_the_equity_lines() {
        let mut row = symbol();
        row.symbol = "BTC/USD".to_string();
        row.crypto = true;
        // Even when a stray value is present, the equity lines are not drawn.
        row.market_cap = Some(1.0e12);
        let text = section(&row);
        assert!(text.starts_with("### BTC/USD\n"));
        for line in ["fund:", "guide:", "analysts:", "next_earnings:"] {
            assert!(!text.contains(line), "{line} belongs to an equity section");
        }
        assert!(text.contains("tech: RSI14="));
        assert!(text.contains("news_14d:\n- 2026-12-20:"));
    }

    #[test]
    fn an_equity_section_keeps_the_equity_lines() {
        let text = section(&symbol());
        for line in ["fund:", "guide:", "analysts:", "next_earnings:"] {
            assert!(text.contains(line), "{line} is part of an equity section");
        }
    }
}
