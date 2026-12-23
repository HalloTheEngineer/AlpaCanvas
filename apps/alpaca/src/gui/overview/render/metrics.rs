use alpa_domain::{format_amount, format_number, format_percent, format_price};
use alpa_finnhub::Snapshot;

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

pub(super) fn metric_groups(
    snapshot: &Snapshot,
) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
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
