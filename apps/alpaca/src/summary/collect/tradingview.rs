//! The TradingView side of the block: headline fallback and consensus.
//!
//! Both are guest data from an unofficial endpoint, so anything that cannot be
//! matched to the symbol is dropped rather than shown under its name.

use super::{Coverage, SymbolSummary, NEWS_DAYS};
use crate::summary::news::Item;
use crate::summary::RatingCounts;
use alpa_domain::{Bar, Market, Timeframe};
use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;
use std::time::Duration as StdDuration;

/// How long one symbol's history may take.
const SYMBOL_BUDGET: StdDuration = StdDuration::from_secs(8);
/// How long the whole list may take before Alpaca fills the rest.
const SYMBOL_BUDGET_TOTAL: StdDuration = StdDuration::from_secs(40);

/// Corporate suffixes and generic words that do not identify a company on
/// their own.
const NAME_SUFFIXES: [&str; 21] = [
    "inc",
    "corp",
    "corporation",
    "ltd",
    "limited",
    "plc",
    "llc",
    "lp",
    "co",
    "company",
    "group",
    "holding",
    "holdings",
    "technologies",
    "technology",
    "systems",
    "system",
    "class",
    "sa",
    "nv",
    "ag",
];
const GENERIC_NAMES: [&str; 22] = [
    "digital",
    "capital",
    "energy",
    "health",
    "first",
    "global",
    "united",
    "american",
    "national",
    "general",
    "advanced",
    "smart",
    "cloud",
    "financial",
    "solutions",
    "partners",
    "resources",
    "networks",
    "software",
    "services",
    "media",
    "data",
];

/// The symbol TradingView knows for an app symbol.
///
/// Crypto pairs are quoted as `CRYPTO:BTCUSD`; everything else is the plain
/// ticker, which the resolver then qualifies.
fn tv_symbol(symbol: &str) -> String {
    if symbol.contains(':') {
        return symbol.to_string();
    }
    if Market::from_symbol(symbol).is_crypto() {
        return format!("CRYPTO:{}", symbol.replace('/', "").to_ascii_uppercase());
    }
    symbol.to_string()
}

/// Daily bars for the whole list from the chart's own provider.
///
/// One guest session serves every symbol. A symbol that fails is simply left
/// out, so the caller keeps the series it already had for it.
pub(super) async fn daily_bars(symbols: &[String], limit: usize) -> HashMap<String, Vec<Bar>> {
    let mut fetched = HashMap::new();
    if symbols.is_empty() {
        return fetched;
    }
    let Ok(mut client) = alpa_tradingview::TvClient::connect().await else {
        return fetched;
    };
    let resolution = alpa_tradingview::resolution_for(Timeframe::Day1);
    let started = std::time::Instant::now();
    let mut failures = 0;
    for symbol in symbols {
        // A flaky socket must not hold the whole block open; the symbols that
        // were not read keep their Alpaca series.
        if failures >= 2 || started.elapsed() > SYMBOL_BUDGET_TOTAL {
            break;
        }
        let request = tv_symbol(symbol);
        let call = client.history(&request, resolution, limit, Some(limit), true);
        // Extended hours included, as the chart draws them.
        match tokio::time::timeout(SYMBOL_BUDGET, call).await {
            Ok(Ok(bars)) if bars.len() >= 2 => {
                failures = 0;
                fetched.insert(symbol.to_ascii_uppercase(), bars);
            }
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                failures += 1;
                tracing::debug!(%error, %symbol, "tradingview bars unavailable");
            }
            Err(_) => {
                // A cancelled request leaves the socket's frames unread, so the
                // rest of the list is left to Alpaca.
                tracing::debug!(%symbol, "tradingview bars timed out");
                failures = 2;
            }
        }
    }
    fetched
}

/// Whether a piece of text names the company, so a sector story does not pass
/// as this symbol's news.
pub(super) fn mentions(symbol: &str, hit: &alpa_tradingview::SearchHit, text: &str) -> bool {
    let haystack = text.to_lowercase();
    if word_match(&haystack, &symbol.to_lowercase()) {
        return true;
    }
    for name in [hit.description.as_str(), hit.name.as_str()] {
        let cleaned = clean_name(name);
        if cleaned.is_empty() {
            continue;
        }
        if word_match(&haystack, &cleaned) {
            return true;
        }
        let stripped = cleaned
            .split_whitespace()
            .filter(|token| !NAME_SUFFIXES.contains(token))
            .collect::<Vec<_>>()
            .join(" ");
        if word_match(&haystack, &stripped) {
            return true;
        }
        let distinctive = stripped
            .split_whitespace()
            .filter(|token| token.len() >= 4 && !GENERIC_NAMES.contains(token));
        for token in distinctive {
            if word_match(&haystack, token) {
                return true;
            }
        }
    }
    false
}

/// A whole-word search, so `DELL` does not match inside another word.
fn word_match(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(position) = haystack[from..].find(needle) {
        let start = from + position;
        let end = start + needle.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        let boundary = |character: Option<char>| {
            character.is_none_or(|character| !character.is_alphanumeric())
        };
        if boundary(before) && boundary(after) {
            return true;
        }
        from = end;
    }
    false
}

fn clean_name(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Consensus for the rows the provider left empty, from the public scanner.
pub(super) async fn tradingview_news(symbol: &str, now: DateTime<Utc>) -> Vec<Item> {
    let Ok(resolved) = alpa_tradingview::resolve_symbol(symbol).await else {
        return Vec::new();
    };
    let Ok(feed) = alpa_tradingview::headlines(Some(&resolved.symbol), 20).await else {
        return Vec::new();
    };
    let cutoff = now - Duration::days(NEWS_DAYS);
    let mut items = feed
        .articles
        .into_iter()
        .filter(|article| article.published_at >= cutoff)
        // A sector or market piece that never names the company is not this
        // symbol's news.
        .filter(|article| {
            mentions(
                symbol,
                &resolved,
                &format!("{} {}", article.headline, article.summary),
            )
        })
        .map(|article| Item {
            date: alpa_chart::et_date(article.published_at),
            headline: article.headline,
            summary: article.summary,
        })
        .collect::<Vec<_>>();
    items.sort_by_key(|item| item.date);
    items.reverse();
    items.dedup_by(|left, right| left.headline == right.headline);
    items
}

/// How far a scanner date may sit from the provider's before it is treated as
/// a different event rather than a correction.
const DATE_TOLERANCE_DAYS: i64 = 7;

/// Fill what the provider left empty, and correct a date the provider has a
/// day or two off. Returns whether a consensus field was filled.
pub(super) fn apply_targets(row: &mut SymbolSummary, target: &alpa_tradingview::Targets) -> bool {
    let mut filled = false;
    if row.median_pt.is_none() {
        if let Some(median) = target.median {
            row.median_pt = Some(median);
            filled = true;
        }
    }
    if row.avg_pt.is_none() {
        if let Some(average) = target.average {
            row.avg_pt = Some(average);
            filled = true;
        }
    }
    // The counts answer the same question when the provider's trends call is
    // unavailable; buy, hold and sell map one to one.
    if row.rating.is_none() {
        if let (Some(buy), Some(hold), Some(sell)) = (target.buy, target.hold, target.sell) {
            row.rating = Some(RatingCounts { buy, hold, sell });
            filled = true;
        }
    }
    // The company's announced date is what the scanner usually carries; a
    // provider calendar can be a day or two off. A date far from the one the
    // calendar gives is a different event, not a correction.
    if let Some(date) = target.next_earnings {
        match row.next_earnings.as_mut() {
            Some(next) if (date - next.date).num_days().abs() <= DATE_TOLERANCE_DAYS => {
                next.date = date;
            }
            Some(_) => {}
            None => {
                row.next_earnings = Some(crate::summary::NextEarnings {
                    date,
                    estimate_revenue: None,
                    estimate_eps: None,
                    slot: None,
                })
            }
        }
    }
    filled
}

pub(super) async fn fill_targets(rows: &mut [SymbolSummary], coverage: &mut Coverage) {
    // Every row is asked about: the date matters even when the provider
    // already supplied targets.
    let wanted = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| !row.crypto)
        .map(|(index, row)| (index, row.symbol.clone()))
        .collect::<Vec<_>>();
    if wanted.is_empty() {
        return;
    }
    let mut qualified = Vec::new();
    let mut indexes = Vec::new();
    for (index, symbol) in wanted {
        if let Ok(hit) = alpa_tradingview::resolve_symbol(&symbol).await {
            qualified.push(hit.symbol);
            indexes.push(index);
        }
    }
    if qualified.is_empty() {
        return;
    }
    let Ok(targets) = alpa_tradingview::price_targets(&qualified).await else {
        return;
    };
    let mut filled = false;
    for index in indexes {
        let symbol = rows[index].symbol.to_ascii_uppercase();
        let Some(target) = targets.get(&symbol) else {
            continue;
        };
        filled |= apply_targets(&mut rows[index], target);
    }
    if filled {
        // The provider's refusal is no longer the last word on the field.
        coverage.targets_error = None;
        coverage.targets_fallback = true;
    }
}
