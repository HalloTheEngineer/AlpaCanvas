//! Interim statements filed outside XBRL.
//!
//! A foreign private issuer files its quarters as 6-K exhibits, which EDGAR
//! does not publish as company facts. When the newest machine-readable balance
//! sheet is old, the newest 6-K financial statements are read as text: the
//! heading gives the unit scale and the period dates, the balance sheet gives
//! cash and debt, and the operations statement gives the nine-month figures a
//! trailing total needs. Anything unexpected returns `None` for that part, so
//! the caller keeps the dated XBRL figure instead of guessing.

use crate::facts::{AnnualYear, Balance, Ttm};
use chrono::NaiveDate;

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// Prior and current nine-month figures.
type NineMonths = (f64, f64);
/// Revenue, net income and operating income for the nine months.
type Measures = (Option<NineMonths>, Option<NineMonths>, Option<NineMonths>);

/// What one interim filing states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Interim {
    pub(crate) balance: Balance,
    /// Revenue for (prior nine months, current nine months).
    pub(crate) revenue: Option<NineMonths>,
    pub(crate) net_income: Option<NineMonths>,
    pub(crate) operating_income: Option<NineMonths>,
}

/// A trailing total from the last fiscal year plus the nine-month change.
///
/// Both parts are reported figures: the annual total from the last 20-F and
/// the same nine months of the two years from the 6-K. The fiscal year must be
/// the one that ended before the interim period.
pub(crate) fn trailing(report: &Interim, years: &[AnnualYear]) -> Option<Ttm> {
    let year = years.last()?;
    let end = year.period_end?;
    let period = report.balance.period_end;
    if end >= period || (period - end).num_days() > 400 {
        return None;
    }
    let total = |pair: Option<NineMonths>, fiscal: Option<f64>| {
        pair.zip(fiscal)
            .map(|((prior, current), fiscal)| fiscal + current - prior)
    };
    let revenue = total(report.revenue, year.revenue).filter(|value| *value > 0.0);
    let net_income = total(report.net_income, year.net_income);
    let operating_income = total(report.operating_income, year.operating_income);
    if revenue.is_none() && net_income.is_none() && operating_income.is_none() {
        return None;
    }
    Some(Ttm {
        revenue,
        eps: None,
        net_income,
        operating_income,
        period_end: period,
    })
}

/// Tags out, row breaks kept, so a table row stays one line.
pub(crate) fn plain(html: &str) -> String {
    let mut text = String::with_capacity(html.len() / 4);
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start + 1..start + end];
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("/tr") || lower.starts_with("br") || lower.starts_with("/p") {
            text.push('\n');
        } else if lower.starts_with("/td") || lower.starts_with("/th") {
            text.push('|');
        } else {
            text.push(' ');
        }
        rest = &rest[start + end + 1..];
    }
    text.push_str(rest);
    decode(&text)
}

/// The entities a financial statement actually uses.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find(';') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let entity = &rest[start + 1..start + end];
        let replacement = match entity {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\x22",
            "apos" => "'",
            "nbsp" => " ",
            "mdash" => "-",
            "ndash" => "-",
            "rsquo" => "'",
            "lsquo" => "'",
            "ldquo" => "\x22",
            "rdquo" => "\x22",
            "hellip" => "...",
            _ => " ",
        };
        out.push_str(replacement);
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// The newest interim statements in a 6-K exhibit.
pub(crate) fn parse(text: &str, as_of: NaiveDate) -> Option<Interim> {
    let balance = balance(text, as_of)?;
    let (revenue, net_income, operating_income) = operations(text);
    Some(Interim {
        balance,
        revenue,
        net_income,
        operating_income,
    })
}

/// The balance sheet, with the column of the newest period.
fn balance(text: &str, as_of: NaiveDate) -> Option<Balance> {
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("balance sheet") {
        let heading = from + found;
        let section = section_end(&lower, heading, &BALANCE_STOPS);
        let window = &text[heading..section];
        let Some(scale) = scale(window) else {
            from = heading + "balance sheet".len();
            continue;
        };
        let Some(period) = period(window) else {
            from = heading + "balance sheet".len();
            continue;
        };
        if period > as_of {
            from = heading + "balance sheet".len();
            continue;
        }
        let cash = row_value(
            window,
            &[
                "cash and cash equivalents",
                "cash and cash equivalents and restricted cash",
            ],
        );
        let current = row_value(
            window,
            &[
                "debt, current",
                "short-term debt",
                "short-term borrowings",
                "current portion of long-term debt",
            ],
        );
        let long = row_value(
            window,
            &[
                "debt, non-current",
                "long-term debt",
                "long-term borrowings",
            ],
        );
        let debt = match (current, long) {
            (Some(current), Some(long)) => Some(current + long),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        };
        if cash.is_none() && debt.is_none() {
            from = heading + "balance sheet".len();
            continue;
        }
        return Some(Balance {
            cash: cash.map(|value| value * scale),
            debt: debt.map(|value| value * scale),
            period_end: period,
        });
    }
    None
}

const BALANCE_STOPS: [&str; 6] = [
    "statements of operations",
    "statement of operations",
    "statements of cash flows",
    "statement of cash flows",
    "statements of shareholders",
    "notes to the unaudited",
];

const OPERATIONS_STOPS: [&str; 4] = [
    "statements of comprehensive",
    "statement of comprehensive",
    "statements of shareholders",
    "notes to the unaudited",
];

/// Revenue, net income and operating income for the nine months, prior and
/// current. A statement that does not report nine months is not used: one
/// quarter cannot complete a trailing total.
fn operations(text: &str) -> Measures {
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("statements of operations") {
        let heading = from + found;
        let head = &lower[heading..lower.len().min(heading + 600)];
        if !head.contains("nine months") {
            from = heading + "statements of operations".len();
            continue;
        }
        let section = section_end(&lower, heading, &OPERATIONS_STOPS);
        let window = &text[heading..section];
        let Some(scale) = scale(window) else {
            from = heading + "statements of operations".len();
            continue;
        };
        let revenue = row_pair(window, &["revenues", "revenue", "total revenues"])
            .map(|(prior, current)| (prior * scale, current * scale));
        let net_income = row_pair(window, &["net income / (loss)", "net loss", "net income"])
            .map(|(prior, current)| (prior * scale, current * scale));
        let operating_income = row_pair(
            window,
            &[
                "income / (loss) from operations",
                "operating income / (loss)",
                "operating income",
                "income from operations",
                "loss from operations",
            ],
        )
        .map(|(prior, current)| (prior * scale, current * scale));
        return (revenue, net_income, operating_income);
    }
    (None, None, None)
}

/// Where a section stops and the next statement begins.
fn section_end(lower: &str, heading: usize, stops: &[&str]) -> usize {
    let limit = (heading + 20_000).min(lower.len());
    let mut end = limit;
    for stop in stops {
        if let Some(offset) = lower[heading + 20..limit].find(stop) {
            end = end.min(heading + 20 + offset);
        }
    }
    end
}

/// The unit scale the statement declares.
fn scale(window: &str) -> Option<f64> {
    let lower = window.to_ascii_lowercase();
    let head = &lower[..lower.len().min(600)];
    if head.contains("in millions") {
        return Some(1_000_000.0);
    }
    if head.contains("in thousands") {
        return Some(1_000.0);
    }
    None
}

/// The newest date in the column header.
fn period(window: &str) -> Option<NaiveDate> {
    let head = &window[..window.len().min(800)];
    let lower = head.to_ascii_lowercase();
    let mut days = Vec::new();
    for (index, month) in MONTHS.iter().enumerate() {
        let mut from = 0;
        while let Some(found) = lower[from..].find(month) {
            let start = from + found;
            let after = &head[start + month.len()..];
            let day = after
                .trim_start()
                .trim_start_matches(',')
                .split(|character: char| !character.is_ascii_digit())
                .next()
                .and_then(|digits| digits.parse::<u32>().ok());
            if let Some(day) = day.filter(|day| (1..=31).contains(day)) {
                // Keep the position: the header states the older column first,
                // and the month table is not in calendar order.
                days.push((start, index as u32 + 1, day));
            }
            from = start + month.len();
        }
    }
    days.sort_by_key(|(position, _, _)| *position);
    let days = days
        .into_iter()
        .map(|(_, month, day)| (month, day))
        .collect::<Vec<_>>();
    let mut years = Vec::new();
    for token in head.split(|character: char| !character.is_ascii_digit()) {
        if token.len() == 4 {
            if let Ok(year) = token.parse::<i32>() {
                if (2000..=2100).contains(&year) {
                    years.push(year);
                }
            }
        }
    }
    let mut dates = Vec::new();
    if days.len() == years.len() {
        for ((month, day), year) in days.iter().zip(years.iter()) {
            if let Some(date) = NaiveDate::from_ymd_opt(*year, *month, *day) {
                dates.push(date);
            }
        }
    } else if days.len() == 1 && years.len() == 1 {
        if let Some(date) = NaiveDate::from_ymd_opt(years[0], days[0].0, days[0].1) {
            dates.push(date);
        }
    }
    dates.into_iter().max()
}

/// The last number between the label and the next label.
///
/// A filing renders the label in one cell and its values in the cells below,
/// so the row runs until the next line that starts a word.
fn row_value(window: &str, labels: &[&str]) -> Option<f64> {
    let span = row_span(window, labels)?;
    all_numbers(span).last().copied()
}

/// The last two numbers of a row: the prior and current nine months.
fn row_pair(window: &str, labels: &[&str]) -> Option<NineMonths> {
    let span = row_span(window, labels)?;
    let numbers = all_numbers(span);
    let window = numbers.len().checked_sub(2)?;
    Some((numbers[window], numbers[window + 1]))
}

/// The text from the label to the next label line.
fn row_span<'a>(window: &'a str, labels: &[&str]) -> Option<&'a str> {
    let lower = window.to_ascii_lowercase();
    let mut start: Option<(usize, usize)> = None;
    for label in labels {
        if let Some((position, length)) = label_position(&lower, label) {
            if start.is_none_or(|(current, _)| position < current) {
                start = Some((position, length));
            }
        }
    }
    let (position, length) = start?;
    let after = &window[position + length..];
    let mut end = after.len().min(800);
    let mut offset = 0;
    for line in after.split_inclusive('\n') {
        let content = line.trim_start().trim_start_matches('|').trim_start();
        if offset > 0
            && content
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            end = offset;
            break;
        }
        offset += line.len();
        if offset >= end {
            break;
        }
    }
    Some(&after[..end])
}

/// A label that stands on its own line, so "net income" does not match
/// "net income before income taxes".
fn label_position(lower: &str, label: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(found) = lower[from..].find(label) {
        let position = from + found;
        let before = lower[..position].chars().next_back();
        let rest = &lower[position + label.len()..];
        let line_rest = rest.split('\n').next().unwrap_or("");
        let boundary = before.is_none_or(|character| !character.is_alphanumeric());
        if boundary
            && !line_rest
                .trim_matches(|c: char| c == '|' || c == ' ')
                .chars()
                .any(|c| c.is_ascii_alphabetic())
        {
            return Some((position, label.len()));
        }
        from = position + label.len();
    }
    None
}

/// Every figure in a span of cells, with parentheses read as negative.
fn all_numbers(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut token = String::new();
    for character in text.chars() {
        if character.is_ascii_digit()
            || character == ','
            || character == '.'
            || character == '('
            || character == ')'
            || character == '-'
        {
            token.push(character);
        } else if !token.is_empty() {
            if let Some(value) = parse_token(&token) {
                out.push(value);
            }
            token.clear();
        }
    }
    if !token.is_empty() {
        if let Some(value) = parse_token(&token) {
            out.push(value);
        }
    }
    out
}

fn parse_token(token: &str) -> Option<f64> {
    let negative = token.starts_with('(') || token.starts_with('-');
    let cleaned = token
        .chars()
        .filter(|character| character.is_ascii_digit() || *character == '.' || *character == ',')
        .collect::<String>();
    if cleaned.is_empty() {
        return None;
    }
    let value: f64 = cleaned.replace(',', "").parse().ok()?;
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exhibit() -> String {
        plain(
            "<p>UNAUDITED CONDENSED CONSOLIDATED BALANCE SHEETS</p>\
             <p>(In millions of U.S. dollars)</p>\
             <table>\
             <tr><td>As of December 31,</td><td>September 30,</td><td>Notes</td><td>2025</td><td>2026</td></tr>\
             <tr><td>Cash and cash equivalents</td><td>4</td><td>3,678.1</td><td>7,425.6</td></tr>\
             <tr><td>Accounts receivable</td><td>4</td><td>720.3</td><td>4,039.9</td></tr>\
             <tr><td>Debt, current</td><td>12</td><td>24.5</td><td>187.5</td></tr>\
             <tr><td>Debt, non-current</td><td>12</td><td>4,103.2</td><td>14,003.3</td></tr>\
             </table>\
             <p>UNAUDITED CONDENSED CONSOLIDATED STATEMENTS OF OPERATIONS</p>\
             <p>(In millions of U.S. dollars)</p>\
             <p>Three months ended September 30, Nine months ended September 30,</p>\
             <table>\
             <tr><td></td><td>2025</td><td>2026</td><td>2025</td><td>2026</td></tr>\
             <tr><td>Revenues</td><td>146.1</td><td>980.8</td><td>302.1</td><td>1,962.1</td></tr>\
             <tr><td>Cost of revenues</td><td>42.9</td><td>219.7</td><td>97.7</td><td>457.1</td></tr>\
             <tr><td>Income / (loss) from operations</td><td>(130.2)</td><td>50.4</td><td>(361.7)</td><td>(253.5)</td></tr>\
             <tr><td>Net income / (loss) before income taxes</td><td>(119.9)</td><td>(62.7)</td><td>280.0</td><td>376.0</td></tr>\
             <tr><td>Net income / (loss)</td><td>(119.6)</td><td>(37.5)</td><td>351.3</td><td>393.3</td></tr>\
             <tr><td>Net income / (loss) per share</td><td>(0.50)</td><td>(0.13)</td><td>1.16</td><td>1.40</td></tr>\
             </table>\
             <p>UNAUDITED CONDENSED CONSOLIDATED STATEMENTS OF COMPREHENSIVE INCOME</p>",
        )
    }

    #[test]
    fn the_newest_column_is_the_period() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let report = parse(&exhibit(), as_of).expect("an interim report");
        assert_eq!(
            report.balance.period_end,
            NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
        );
        assert!((report.balance.cash.unwrap() - 7_425_600_000.0).abs() < 1.0);
        assert!((report.balance.debt.unwrap() - 14_190_800_000.0).abs() < 1.0);
    }

    #[test]
    fn the_nine_month_pairs_keep_their_signs() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let report = parse(&exhibit(), as_of).expect("an interim report");
        let (prior, current) = report.revenue.expect("revenue");
        assert!((prior - 302_100_000.0).abs() < 1.0);
        assert!((current - 1_962_100_000.0).abs() < 1.0);
        // The total row, not "before income taxes" and not "per share".
        let (prior, current) = report.net_income.expect("net income");
        assert!((prior - 351_300_000.0).abs() < 1.0);
        assert!((current - 393_300_000.0).abs() < 1.0);
        let (prior, current) = report.operating_income.expect("operating income");
        assert!((prior + 361_700_000.0).abs() < 1.0);
        assert!((current + 253_500_000.0).abs() < 1.0);
    }

    #[test]
    fn the_trailing_total_adds_the_year_and_the_nine_month_change() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let report = parse(&exhibit(), as_of).expect("an interim report");
        let year = AnnualYear {
            fiscal_year: 2025,
            period_end: Some(NaiveDate::from_ymd_opt(2025, 12, 31).unwrap()),
            filed: Some(NaiveDate::from_ymd_opt(2026, 4, 30).unwrap()),
            revenue: Some(529_800_000.0),
            gross_profit: None,
            operating_income: Some(-611_700_000.0),
            pretax_income: None,
            tax_expense: None,
            net_income: Some(82_500_000.0),
            depreciation_amortization: None,
            capex: None,
            operating_cash_flow: None,
            equity: None,
            assets: None,
            cash: None,
            debt: None,
            shares: None,
            dividends: None,
        };
        let ttm = trailing(&report, &[year]).expect("a trailing total");
        assert_eq!(
            ttm.period_end,
            NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
        );
        assert!((ttm.revenue.unwrap() - 2_189_800_000.0).abs() < 1.0);
        assert!((ttm.net_income.unwrap() - 124_500_000.0).abs() < 1.0);
        assert!((ttm.operating_income.unwrap() + 503_500_000.0).abs() < 1.0);
    }

    #[test]
    fn a_statement_without_a_scale_is_not_read() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let text = plain(
            "<p>BALANCE SHEET</p><p>As of September 30, 2026</p>\
             <tr><td>Cash and cash equivalents</td><td>7,425.6</td></tr>",
        );
        assert!(parse(&text, as_of).is_none());
    }

    #[test]
    fn a_period_after_the_request_is_ignored() {
        let as_of = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        assert!(parse(&exhibit(), as_of).is_none());
    }

    #[test]
    fn thousand_scale_and_long_term_debt_are_read() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let text = plain(
            "<p>CONDENSED CONSOLIDATED BALANCE SHEET</p>\
             <p>(In thousands)</p>\
             <tr><td>As of June 30, 2026</td></tr>\
             <tr><td>Cash and cash equivalents</td><td>1,500</td></tr>\
             <tr><td>Long-term debt</td><td>2,000</td></tr>",
        );
        let report = parse(&text, as_of).expect("a balance sheet");
        assert!((report.balance.cash.unwrap() - 1_500_000.0).abs() < 1.0);
        assert!((report.balance.debt.unwrap() - 2_000_000.0).abs() < 1.0);
        assert!(report.revenue.is_none());
    }

    #[test]
    fn statements_split_across_exhibits_read_as_one_report() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let balance = plain(
            "<p>CONDENSED CONSOLIDATED BALANCE SHEET</p>\
             <p>(In thousands)</p>\
             <tr><td>As of June 30, 2026</td></tr>\
             <tr><td>Cash and cash equivalents</td><td>1,500</td></tr>\
             <tr><td>Long-term debt</td><td>2,000</td></tr>",
        );
        let operations = plain(
            "<p>CONDENSED CONSOLIDATED STATEMENTS OF OPERATIONS</p>\
             <p>(In thousands)</p>\
             <p>Nine months ended June 30,</p>\
             <tr><td></td><td>2025</td><td>2026</td></tr>\
             <tr><td>Revenues</td><td>900</td><td>1,200</td></tr>\
             <tr><td>Net loss</td><td>(50)</td><td>(20)</td></tr>",
        );
        // Neither document is a full report on its own.
        assert!(parse(&balance, as_of).is_some());
        assert!(parse(&operations, as_of).is_none());
        let report = parse(&format!("{balance}\n{operations}"), as_of).expect("one report");
        assert!((report.balance.cash.unwrap() - 1_500_000.0).abs() < 1.0);
        let (_, revenue) = report.revenue.expect("a trailing revenue pair");
        assert!((revenue - 1_200_000.0).abs() < 1.0);
    }
}
