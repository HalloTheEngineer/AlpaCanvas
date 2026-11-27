//! Plain-text rendering helpers. No color, no cursor tricks: M0 is a CLI.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;

pub fn kv(label: &str, value: impl std::fmt::Display) {
    println!("{label:<18} {value}");
}

pub fn table(headers: &[&str], rows: &[Vec<String>]) {
    let columns = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate().take(columns) {
            widths[index] = widths[index].max(cell.chars().count());
        }
    }

    let line = |cells: &[String]| {
        let mut out = String::new();
        for (index, cell) in cells.iter().enumerate().take(columns) {
            if index > 0 {
                out.push_str("  ");
            }
            out.push_str(cell);
            if index + 1 < columns {
                out.push_str(&" ".repeat(widths[index] - cell.chars().count()));
            }
        }
        println!("{}", out.trim_end());
    };

    line(&headers.iter().map(|h| h.to_string()).collect::<Vec<_>>());
    let separator = widths
        .iter()
        .map(|width| "-".repeat(*width))
        .collect::<Vec<_>>()
        .join("  ");
    println!("{separator}");
    for row in rows {
        line(row);
    }
}

pub fn money(value: Option<Decimal>) -> String {
    match value {
        Some(value) => format!("{:.2}", value),
        None => "-".to_string(),
    }
}

pub fn signed(value: Option<Decimal>) -> String {
    match value {
        Some(value) => format!("{:+.2}", value),
        None => "-".to_string(),
    }
}

pub fn pct(value: Option<Decimal>) -> String {
    match value {
        Some(value) => format!("{:+.2}%", value * Decimal::from(100)),
        None => "-".to_string(),
    }
}

pub fn ts(value: Option<DateTime<Utc>>) -> String {
    value
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "-".to_string())
}

pub fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

pub fn mask_account(number: &str) -> String {
    let tail: String = number
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("****{tail}")
}
