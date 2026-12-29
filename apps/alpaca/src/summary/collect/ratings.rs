//! Analyst actions stated in the news, when the provider's endpoint is gated.
//!
//! Two kinds are read: a grade change (a named firm, upgrade or downgrade, and
//! both grades in the sentence) and a price-target move (a named firm, the word
//! target or PT, and the new price). The match is deliberately narrow — a
//! sentence that only implies an action is dropped. Everything here is verbatim
//! from the item, dated with the article.

use super::Item;
use crate::summary::RatingChange;
use chrono::NaiveDate;

/// The most actions a section shows, so a grade change and a target move from
/// the same week both fit.
const MAX_ACTIONS: usize = 4;

/// Ratings that often sit next to the verb but never name the firm.
const GRADES: [&str; 18] = [
    "overweight",
    "underweight",
    "equal-weight",
    "equalweight",
    "equal",
    "neutral",
    "buy",
    "sell",
    "hold",
    "outperform",
    "underperform",
    "accumulate",
    "reduce",
    "add",
    "positive",
    "negative",
    "marketweight",
    "market",
];

/// Firms and subjects that are not a firm name.
const NOT_A_FIRM: [&str; 30] = [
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
    // Articles and possessives can open a sentence, but never name a firm.
    "the",
    "a",
    "an",
    "its",
    "their",
    "this",
    "that",
    "these",
    "those",
    "price",
    "target",
    "rating",
    "consensus",
    "average",
];

/// Words that make a clause passive, so the noun before the verb is the
/// subject rather than the firm doing the action.
const AUXILIARIES: [&str; 8] = ["was", "were", "is", "are", "has", "have", "had", "been"];

/// Verbs that move a price target, with the word the line uses.
const TARGET_VERBS: [(&str, &str); 19] = [
    ("cut", "cut"),
    ("cuts", "cut"),
    ("cutting", "cut"),
    ("lowered", "cut"),
    ("lowers", "cut"),
    ("lower", "cut"),
    ("slashed", "cut"),
    ("slashes", "cut"),
    ("trims", "cut"),
    ("trimmed", "cut"),
    ("raised", "raised"),
    ("raises", "raised"),
    ("raise", "raised"),
    ("hiked", "raised"),
    ("hikes", "raised"),
    ("lifted", "raised"),
    ("lifts", "raised"),
    ("boosted", "raised"),
    ("boosts", "raised"),
];

/// Actions stated in the items, newest first.
pub(super) fn from_news(items: &[Item]) -> Vec<RatingChange> {
    let mut actions: Vec<RatingChange> = Vec::new();
    for item in items {
        for sentence in sentences(&format!("{}. {}", item.headline, item.summary)) {
            for change in parse(&sentence, item.date) {
                if actions.iter().any(|seen| same(seen, &change)) {
                    continue;
                }
                actions.push(change);
                if actions.len() == MAX_ACTIONS {
                    return actions;
                }
            }
        }
    }
    actions
}

fn same(left: &RatingChange, right: &RatingChange) -> bool {
    left.firm == right.firm
        && left.action == right.action
        && left.from == right.from
        && left.to == right.to
        && left.target == right.target
}

fn sentences(text: &str) -> Vec<String> {
    text.split(['.', ';', '!', '?'])
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
        .map(str::to_string)
        .collect()
}

/// A sentence can state both a grade change and a target move.
fn parse(sentence: &str, date: NaiveDate) -> Vec<RatingChange> {
    let rating = rating(sentence, date);
    // A second clause often drops the subject ("... and cut its target"), so
    // the grade's firm stands in for it.
    let subject = rating.as_ref().map(|change| change.firm.clone());
    let mut changes = Vec::new();
    if let Some(change) = rating {
        changes.push(change);
    }
    if let Some(change) = target(sentence, date, subject.as_deref()) {
        changes.push(change);
    }
    changes
}

/// "Cantor Fitzgerald downgrades Nebius Group to Neutral from Overweight".
fn rating(sentence: &str, date: NaiveDate) -> Option<RatingChange> {
    let lower = sentence.to_ascii_lowercase();
    let (position, action, verb) = rating_verb(&lower)?;
    let after = &sentence[position + verb..];
    // "Nebius downgraded to Neutral at Cantor Fitzgerald" names the firm after
    // the action, and the noun before it is the company, not the analyst.
    let firm = match firm_after(after) {
        Some(firm) => firm,
        // In a passive clause the noun before the verb is the subject, so
        // without a named firm the sentence is dropped rather than misread.
        None if passive(&lower[..position]) => return None,
        None => firm_before(&sentence[..position])?,
    };
    let (to, from) = grades(after)?;
    Some(RatingChange {
        date,
        firm,
        action: action.to_string(),
        from,
        to,
        reason: None,
        target: false,
    })
}

/// "Wells Fargo cut its Sandisk stock target to $100 from $150".
fn target(sentence: &str, date: NaiveDate, subject: Option<&str>) -> Option<RatingChange> {
    let lower = sentence.to_ascii_lowercase();
    let (target_position, target_length) = target_word(&lower)?;
    let after = &sentence[target_position + target_length..];
    let (firm, action, rest) = match target_verb(&lower[..target_position]) {
        Some((position, action, _)) => {
            let firm = match firm_after(after) {
                Some(firm) => firm,
                // A second clause ("and cut its target") keeps the grade's
                // firm; without one the passive sentence is dropped.
                None if passive(&lower[..position]) => subject.map(str::to_string)?,
                None => {
                    firm_before(&sentence[..position]).or_else(|| subject.map(str::to_string))?
                }
            };
            (firm, action, after)
        }
        // Headline order: "Sandisk price target cut to $100 at Wells Fargo".
        None => headline_target(after, &sentence[..target_position])?,
    };
    let (to, from) = prices(rest)?;
    Some(RatingChange {
        date,
        firm,
        action: action.to_string(),
        from: from.unwrap_or_default(),
        to,
        reason: None,
        target: true,
    })
}

/// A target stated with the verb after the word: "price target was cut to
/// $100 at Wells Fargo".
///
/// The firm must be named after the action; the noun before the target word is
/// the company whose target moved, and attributing the move to it would be
/// wrong.
fn headline_target<'a>(after: &'a str, prefix: &str) -> Option<(String, &'static str, &'a str)> {
    let mut rest = after.trim_start();
    // Skip an auxiliary, so "was cut" and "cut" both read.
    for _ in 0..3 {
        let word = rest.split_whitespace().next()?;
        let cleaned = clean_word(word).to_ascii_lowercase();
        if AUXILIARIES.contains(&cleaned.as_str()) {
            rest = &rest[word.len()..];
            continue;
        }
        let action = TARGET_VERBS
            .iter()
            .find(|(needle, _)| *needle == cleaned)
            .map(|(_, action)| *action)?;
        let rest = &rest[word.len()..];
        let firm = firm_after(rest).or_else(|| {
            // "at Wells Fargo" sometimes opens the clause before the verb.
            firm_after(prefix)
        })?;
        return Some((firm, action, rest));
    }
    None
}

/// True when the clause before the verb ends in an auxiliary, as in "was cut".
fn passive(before: &str) -> bool {
    before
        .split_whitespace()
        .next_back()
        .map(clean_word)
        .map(str::to_ascii_lowercase)
        .is_some_and(|word| AUXILIARIES.contains(&word.as_str()))
}

/// A firm named after the action: "to Neutral at Cantor Fitzgerald".
fn firm_after(text: &str) -> Option<String> {
    for marker in [" at ", " by "] {
        let lower = text.to_ascii_lowercase();
        let mut from = 0;
        while let Some(found) = lower[from..].find(marker) {
            let start = from + found + marker.len();
            let tail = &text[start..];
            let mut words = Vec::new();
            for word in tail.split_whitespace() {
                let word = clean_word(word);
                let lower = word.to_ascii_lowercase();
                if GRADES.contains(&lower.as_str())
                    || NOT_A_FIRM.contains(&lower.as_str())
                    || !is_name_word(word)
                {
                    break;
                }
                words.push(word.to_string());
                if words.len() == 3 {
                    break;
                }
            }
            if !words.is_empty() {
                return Some(words.join(" "));
            }
            from = start;
        }
    }
    None
}

fn rating_verb(lower: &str) -> Option<(usize, &'static str, usize)> {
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
    // "raised/cut its rating to X from Y" is the same action in other words.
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

/// The word target or PT, and its length.
fn target_word(lower: &str) -> Option<(usize, usize)> {
    if let Some(position) = word_position(lower, "target") {
        return Some((position, "target".len()));
    }
    word_position(lower, "pt").map(|position| (position, "pt".len()))
}

/// The verb nearest before the target word.
fn target_verb(prefix: &str) -> Option<(usize, &'static str, usize)> {
    let mut best: Option<(usize, &'static str, usize)> = None;
    for (needle, action) in TARGET_VERBS {
        let mut from = 0;
        while let Some(found) = word_position(&prefix[from..], needle) {
            let position = from + found;
            if best
                .map(|(current, _, _)| position > current)
                .unwrap_or(true)
            {
                best = Some((position, action, needle.len()));
            }
            from = position + needle.len();
        }
    }
    best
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
        let word = clean_word(word);
        let lower = word.to_ascii_lowercase();
        // A rating can sit between the firm and the verb ("... at Overweight,
        // lowers ..."); it is not part of the name.
        if GRADES.contains(&lower.as_str()) {
            continue;
        }
        if !is_name_word(word) || NOT_A_FIRM.contains(&lower.as_str()) {
            break;
        }
        words.push(word.to_string());
        if words.len() == 3 {
            break;
        }
    }
    words.reverse();
    if !words.is_empty() {
        return Some(words.join(" "));
    }
    // "Wells Fargo maintains Applied Digital at Overweight, lowers ...": the
    // firm opens the sentence, the rating sits beside the verb.
    lead_firm(before)
}

/// The firm that opens a sentence, before the first lowercase word.
fn lead_firm(before: &str) -> Option<String> {
    let mut words = Vec::new();
    for word in before.split_whitespace() {
        let word = clean_word(word);
        let lower = word.to_ascii_lowercase();
        if GRADES.contains(&lower.as_str())
            || NOT_A_FIRM.contains(&lower.as_str())
            || !is_name_word(word)
        {
            break;
        }
        words.push(word.to_string());
        if words.len() == 3 {
            break;
        }
    }
    (!words.is_empty()).then(|| words.join(" "))
}

fn clean_word(word: &str) -> &str {
    word.trim_matches(|character: char| {
        !character.is_alphanumeric() && character != '&' && character != '.'
    })
}

fn is_name_word(word: &str) -> bool {
    !word.is_empty()
        && word.starts_with(char::is_uppercase)
        && !word.chars().any(|character| character.is_ascii_digit())
}

/// The grades around "to ... from ...", both stated in the same sentence.
fn grades(after: &str) -> Option<(String, String)> {
    let lower = after.to_ascii_lowercase();
    let to_start = word_position(&lower, "to")? + 2;
    let rest = &after[to_start..];
    let rest_lower = rest.to_ascii_lowercase();
    let from_start = word_position(&rest_lower, "from")?;
    let to = clean_grade(&rest[..from_start])?;
    let from = clean_grade(&rest[from_start + 4..])?;
    Some((to, from))
}

/// The new target after "to", and the old one after "from" when stated.
fn prices(after: &str) -> Option<(String, Option<String>)> {
    let lower = after.to_ascii_lowercase();
    let to_start = word_position(&lower, "to")? + 2;
    let rest = &after[to_start..];
    let (to, tail) = price_token(rest)?;
    let tail_lower = tail.to_ascii_lowercase();
    let from = word_position(&tail_lower, "from")
        .and_then(|position| price_token(&tail[position + 4..]))
        .map(|(value, _)| value);
    Some((to, from))
}

/// One price token, and the text after it.
fn price_token(text: &str) -> Option<(String, &str)> {
    let text = text.trim_start();
    let token = text.split_whitespace().next()?;
    let cleaned = token
        .trim_matches(|character: char| {
            !character.is_ascii_digit() && character != '.' && character != ','
        })
        .replace(',', "");
    let value: f64 = cleaned.parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let rest = &text[token.len()..];
    Some((format!("{value:.2}"), rest))
}

/// A grade is a short run of words, not a price or a target.
fn clean_grade(text: &str) -> Option<String> {
    let text = text
        .split([',', '.', ';', ':', ')', '('])
        .next()
        .unwrap_or(text);
    let text = text.split(" and ").next().unwrap_or(text).trim();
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
        assert!(!change.target);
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
    fn a_target_cut_keeps_its_price() {
        let items = vec![item(
            "2026-12-28",
            "Wells Fargo cut its Sandisk stock target to $100 despite an $88.9 billion backlog.",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        let change = &actions[0];
        assert_eq!(change.firm, "Wells Fargo");
        assert_eq!(change.action, "cut");
        assert_eq!(change.to, "100.00");
        assert_eq!(change.from, "");
        assert!(change.target);
    }

    #[test]
    fn a_target_with_both_prices_keeps_the_old_one() {
        let items = vec![item(
            "2026-12-23",
            "Cantor raised its price target to $150 from $125.",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].action, "raised");
        assert_eq!(actions[0].to, "150.00");
        assert_eq!(actions[0].from, "125.00");
    }

    #[test]
    fn a_rating_beside_the_verb_is_not_the_firm() {
        // The headline sits the rating between the firm and "lowers".
        let items = vec![item(
            "2026-12-16",
            "Wells Fargo maintains Applied Digital at Overweight, lowers price target to $18 from $55",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].firm, "Wells Fargo");
        assert_eq!(actions[0].action, "cut");
        assert_eq!(actions[0].to, "18.00");
        assert_eq!(actions[0].from, "55.00");
    }

    #[test]
    fn a_target_without_a_firm_or_a_new_price_is_dropped() {
        let items = vec![
            item(
                "2026-12-23",
                "APLD's substation expansion was approved, Q2 results are set for Jan. 7, and the target was cut to $22.",
            ),
            item("2026-12-24", "Baird cut its target"),
            item(
                "2026-12-23",
                "Wall Street sees 339% upside for IREN despite funding risks.",
            ),
        ];
        assert!(from_news(&items).is_empty());
    }

    #[test]
    fn a_price_target_cut_is_not_a_rating_change() {
        let items = vec![item(
            "2026-12-28",
            "Wells Fargo cut its Sandisk stock target to $100 despite an $88.9 billion backlog.",
        )];
        let actions = from_news(&items);
        assert!(actions.iter().all(|change| change.target));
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

    #[test]
    fn one_sentence_can_state_both_a_grade_and_a_target() {
        let items = vec![item(
            "2026-12-22",
            "Morgan Stanley downgraded Apple to Equal-Weight from Overweight and cut its target to $180 from $220.",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 2, "{actions:?}");
        assert!(!actions[0].target);
        assert!(actions[1].target);
        assert_eq!(actions[1].to, "180.00");
        assert_eq!(actions[1].from, "220.00");
    }

    #[test]
    fn a_firm_named_after_the_action_is_the_firm() {
        // "at Cantor Fitzgerald" names the actor; the company is the subject.
        let items = vec![item(
            "2026-12-28",
            "Nebius downgraded to Neutral from Overweight at Cantor Fitzgerald.",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].firm, "Cantor Fitzgerald");
        assert_eq!(actions[0].action, "downgrade");
    }

    #[test]
    fn a_passive_downgrade_without_a_firm_is_dropped() {
        let items = vec![item(
            "2026-12-28",
            "Nebius was downgraded to Neutral from Overweight.",
        )];
        assert!(from_news(&items).is_empty());
    }

    #[test]
    fn a_passive_downgrade_keeps_the_firm_it_names() {
        let items = vec![item(
            "2026-12-28",
            "Nebius was downgraded to Neutral from Overweight by Citi.",
        )];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 1, "{actions:?}");
        assert_eq!(actions[0].firm, "Citi");
    }

    #[test]
    fn a_target_cut_before_its_verb_is_read_in_headline_order() {
        let items = vec![
            item(
                "2026-12-28",
                "Sandisk price target was cut to $100 from $150 at Wells Fargo.",
            ),
            item(
                "2026-12-27",
                "Nebius price target cut to $95 at Morgan Stanley",
            ),
        ];
        let actions = from_news(&items);
        assert_eq!(actions.len(), 2, "{actions:?}");
        assert_eq!(actions[0].firm, "Wells Fargo");
        assert_eq!(actions[0].action, "cut");
        assert_eq!(actions[0].to, "100.00");
        assert_eq!(actions[0].from, "150.00");
        assert!(actions[0].target);
        assert_eq!(actions[1].firm, "Morgan Stanley");
        assert_eq!(actions[1].to, "95.00");
    }

    #[test]
    fn an_unnamed_target_move_is_still_dropped() {
        let items = vec![item(
            "2026-12-28",
            "The price target was cut to $22 from $30.",
        )];
        assert!(from_news(&items).is_empty());
    }
}
