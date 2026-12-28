//! Balance-sheet reader for interim reports filed outside XBRL.
//!
//! A foreign private issuer files its quarters as 6-K exhibits, which EDGAR
//! does not publish as company facts. When the newest machine-readable balance
//! sheet is old, the newest 6-K financial statements are read as text: the
//! heading gives the unit scale and the period dates, and the balance-sheet
//! rows give cash and debt. Anything unexpected returns `None`, so the caller
//! keeps the dated XBRL figure instead of guessing.

use crate::facts::Balance;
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
            "quot" => "\"",
            "apos" => "'",
            "nbsp" => " ",
            "mdash" => "-",
            "ndash" => "-",
            "rsquo" => "'",
            "lsquo" => "'",
            "ldquo" => "\"",
            "rdquo" => "\"",
            "hellip" => "...",
            _ => " ",
        };
        out.push_str(replacement);
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// The newest interim balance sheet in a 6-K exhibit.
pub(crate) fn parse(text: &str, as_of: NaiveDate) -> Option<Balance> {
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("balance sheet") {
        let heading = from + found;
        let section = section_end(&lower, heading);
        let window = &text[heading..section];
        let scale = scale(window)?;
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

/// Where the balance sheet stops and the next statement begins.
fn section_end(lower: &str, heading: usize) -> usize {
    const STOPS: [&str; 6] = [
        "statements of operations",
        "statement of operations",
        "statements of cash flows",
        "statement of cash flows",
        "statements of shareholders",
        "notes to the unaudited",
    ];
    let limit = (heading + 20_000).min(lower.len());
    let mut end = limit;
    for stop in STOPS {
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
    let mut days = Vec::new();
    let lower = head.to_ascii_lowercase();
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
    let lower = window.to_ascii_lowercase();
    let mut start: Option<(usize, usize)> = None;
    for label in labels {
        if let Some(position) = lower.find(label) {
            if start.is_none_or(|(current, _)| position < current) {
                start = Some((position, label.len()));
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
    last_number(&after[..end])
}

/// The rightmost figure in a span of cells.
fn last_number(text: &str) -> Option<f64> {
    let mut last = None;
    let mut current = String::new();
    let flush = |current: &mut String, last: &mut Option<f64>| {
        if !current.is_empty() {
            if let Ok(value) = current.replace(',', "").parse::<f64>() {
                *last = Some(value);
            }
            current.clear();
        }
    };
    for character in text.chars() {
        if character.is_ascii_digit() || character == ',' || character == '.' {
            current.push(character);
        } else {
            flush(&mut current, &mut last);
        }
    }
    flush(&mut current, &mut last);
    last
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
             </table>",
        )
    }

    #[test]
    fn the_newest_column_is_the_period() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let text = exhibit();
        eprintln!(
            "DEBUG text len={} head={:?}",
            text.len(),
            &text[..text.len().min(300)]
        );
        let balance = parse(&text, as_of).expect("a balance sheet");
        assert_eq!(
            balance.period_end,
            NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
        );
        assert!((balance.cash.unwrap() - 7_425_600_000.0).abs() < 1.0);
        assert!((balance.debt.unwrap() - 14_190_800_000.0).abs() < 1.0);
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
        let balance = parse(&text, as_of).expect("a balance sheet");
        assert!((balance.cash.unwrap() - 1_500_000.0).abs() < 1.0);
        assert!((balance.debt.unwrap() - 2_000_000.0).abs() < 1.0);
    }
}
