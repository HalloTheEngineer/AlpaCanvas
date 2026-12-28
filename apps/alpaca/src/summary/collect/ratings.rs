//! Rating actions stated in the news, when the provider's endpoint is gated.
//!
//! The match is deliberately narrow: a named firm, an upgrade or downgrade, and
//! both grades in the sentence. Price-target changes are not rating changes, and
//! a sentence that only implies an action is dropped. Everything here is
//! verbatim from the item, dated with the article.

use super::Item;
use crate::summary::RatingChange;
use chrono::NaiveDate;

/// The most actions a section shows, matching what the provider path takes.
const MAX_ACTIONS: usize = 3;

/// Firms and subjects that are not a firm name.
const NOT_A_FIRM: [&str; 16] = [
    "analysts",
    "analyst",
    "brokers",
    "broker",
    "investors",
    "traders",
    "shares",
    "stock",
    "stocks",
    "wall",
    "street",
    "company",
    "firm",
    "it",
    "they",
    "we",
];

/// Actions stated in the items, newest first.
pub(super) fn from_news(items: &[Item]) -> Vec<RatingChange> {
    let mut actions: Vec<RatingChange> = Vec::new();
    for item in items {
        for sentence in sentences(&format!("{}. {}", item.headline, item.summary)) {
            let Some(change) = parse(&sentence, item.date) else {
                continue;
            };
            if actions.iter().any(|seen| {
                seen.firm == change.firm
                    && seen.action == change.action
                    && seen.from == change.from
                    && seen.to == change.to
            }) {
                continue;
            }
            actions.push(change);
            if actions.len() == MAX_ACTIONS {
                return actions;
            }
        }
    }
    actions
}

fn sentences(text: &str) -> Vec<String> {
    text.split(['.', ';', '!', '?'])
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
        .map(str::to_string)
        .collect()
}

/// One sentence into a dated change, when it states all four parts.
fn parse(sentence: &str, date: NaiveDate) -> Option<RatingChange> {
    let lower = sentence.to_ascii_lowercase();
    let (position, action, verb) = verb_at(&lower)?;
    let firm = firm_before(&sentence[..position])?;
    let after = &sentence[position + verb..];
    let (to, from) = grades(after)?;
    Some(RatingChange {
        date,
        firm,
        action: action.to_string(),
        from,
        to,
        reason: None,
    })
}

/// The action verb, its position in bytes, and its length.
fn verb_at(lower: &str) -> Option<(usize, &'static str, usize)> {
    for (needle, action) in [
        ("downgraded", "downgrade"),
        ("downgrades", "downgrade"),
        ("downgrade", "downgrade"),
        ("upgraded", "upgrade"),
        ("upgrades", "upgrade"),
        ("upgrade", "upgrade"),
    ] {
        if let Some(position) = word_position(lower, needle) {
            return Some((position, action, needle.len()));
        }
    }
    // "raised ... rating to X from Y" and "cut ... rating to X from Y" state the
    // same action in other words.
    for (needle, action) in [
        ("raised", "upgrade"),
        ("raises", "upgrade"),
        ("cut", "downgrade"),
        ("cuts", "downgrade"),
    ] {
        if let Some(position) = word_position(lower, needle) {
            if lower[position..].contains(" rating ") {
                return Some((position, action, needle.len()));
            }
        }
    }
    None
}

fn word_position(haystack: &str, needle: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = haystack[from..].find(needle) {
        let start = from + found;
        let end = start + needle.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        let edge = |character: Option<char>| {
            character.is_none_or(|character| !character.is_alphanumeric())
        };
        if edge(before) && edge(after) {
            return Some(start);
        }
        from = end;
    }
    None
}

/// The firm is the run of capitalized words immediately before the verb.
fn firm_before(before: &str) -> Option<String> {
    let mut words = Vec::new();
    for word in before.split_whitespace().rev() {
        let word = word.trim_matches(|character: char| {
            !character.is_alphanumeric() && character != '&' && character != '.'
        });
        let lower = word.to_ascii_lowercase();
        if word.is_empty()
            || NOT_A_FIRM.contains(&lower.as_str())
            || !word.starts_with(char::is_uppercase)
            || word.chars().any(|character| character.is_ascii_digit())
        {
            break;
        }
        words.push(word.to_string());
        if words.len() == 3 {
            break;
        }
    }
    words.reverse();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The grades around "to ... from ...", both stated in the same sentence.
fn grades(after: &str) -> Option<(String, String)> {
    let (to, from) = split_grades(after)?;
    Some((clean_grade(&to)?, clean_grade(&from)?))
}

fn split_grades(after: &str) -> Option<(String, String)> {
    let lower = after.to_ascii_lowercase();
    let to_start = word_position(&lower, "to")? + 2;
    let rest = &after[to_start..];
    let rest_lower = rest.to_ascii_lowercase();
    let from_start = word_position(&rest_lower, "from")?;
    Some((
        rest[..from_start].to_string(),
        rest[from_start + 4..].to_string(),
    ))
}

/// A grade is a short run of words, not a price or a target.
fn clean_grade(text: &str) -> Option<String> {
    let text = text
        .split([',', '.', ';', ':', ')', '('])
        .next()
        .unwrap_or(text)
        .trim();
    if text.is_empty() || text.len() > 40 {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains('$')
        || lower.contains("target")
        || lower.contains("price")
        || text.chars().any(|character| character.is_ascii_digit())
    {
        return None;
    }
    let words = text.split_whitespace().count();
    if !(1..=4).contains(&words) {
        return None;
    }
    Some(text.trim_end_matches('.').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summary::news::Item;

    fn item(date: &str, headline: &str) -> Item {
        Item {
            date: date.parse().unwrap(),
            headline: headline.to_string(),
            summary: String::new(),
        }
    }

    #[test]
    fn a_stated_downgrade_becomes_a_dated_change() {
        let items = vec![
            item(
                "2026-12-28",
                "Cantor Fitzgerald downgraded Nebius Group to Neutral from Overweight.",
            ),
            item(
                "2026-12-24",
                "Nebius forecast $40B-$45B in capex, its Q3 results missed, Cantor downgraded it and Baird cut its target.",
            ),
        ];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        let change = &actions[0];
        assert_eq!(change.firm, "Cantor Fitzgerald");
        assert_eq!(change.action, "downgrade");
        assert_eq!(change.from, "Overweight");
        assert_eq!(change.to, "Neutral");
        assert_eq!(change.date, NaiveDate::from_ymd_opt(2026, 12, 28).unwrap());
    }

    #[test]
    fn the_verbatim_headline_forms_are_matched_too() {
        let items = vec![item(
            "2026-12-28",
            "Cantor Fitzgerald downgrades Nebius Group to Neutral from Overweight",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].from, "Overweight");
        assert_eq!(actions[0].to, "Neutral");
    }

    #[test]
    fn a_price_target_cut_is_not_a_rating_change() {
        let items = vec![
            item(
                "2026-12-28",
                "Wells Fargo cut its Sandisk stock target to $100 despite an $88.9 billion backlog.",
            ),
            item(
                "2026-12-23",
                "APLD's substation expansion was approved, Q2 results are set for Jan. 7, and the target was cut to $22.",
            ),
        ];
        assert!(from_news(&items).is_empty());
    }

    #[test]
    fn an_upgrade_needs_both_grades_and_a_firm() {
        let items = vec![
            item(
                "2026-12-20",
                "Morgan Stanley upgraded Apple to Overweight from Equal-Weight.",
            ),
            item(
                "2026-12-19",
                "Analysts upgraded the sector to Overweight from Neutral.",
            ),
            item("2026-12-18", "A broker downgraded it to Neutral."),
        ];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].firm, "Morgan Stanley");
        assert_eq!(actions[0].action, "upgrade");
        assert_eq!(actions[0].to, "Overweight");
        assert_eq!(actions[0].from, "Equal-Weight");
    }
}
