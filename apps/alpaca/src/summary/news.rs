//! Compress a symbol's recent news into one dated sentence each.
//!
//! The bullets are the only generated text in the block, so they are fenced in:
//! the model sees the provider's dated headlines and summaries and may only
//! restate them. Its answer is checked line by line against the items it was
//! given — each line is mapped back to its item, the date must match, the line
//! must stay one line, and it must say something specific. A line that fails is
//! replaced by its item's own headline, and an item whose headline is also
//! content-free is dropped. When no model is configured the bullets are the
//! headlines verbatim, so both paths carry the same items.

use super::NewsLine;
use chrono::NaiveDate;

/// The most items one symbol contributes.
pub(crate) const MAX_ITEMS: usize = 8;
/// The longest a bullet may be, in characters.
const MAX_LEN: usize = 220;
/// Below this length a summary gives the model nothing to explain a move with.
const THIN_SUMMARY: usize = 80;

/// Words that make a sentence a stated event rather than a price move.
const EVENT_WORDS: [&str; 59] = [
    "guidance",
    "forecast",
    "outlook",
    "target",
    "upgrade",
    "downgrade",
    "earnings",
    "revenue",
    "profit",
    "margin",
    "contract",
    "deal",
    "order",
    "approval",
    "approved",
    "rejects",
    "launch",
    "partnership",
    "partner",
    "join",
    "joins",
    "buyback",
    "repurchase",
    "dividend",
    "split",
    "lawsuit",
    "investigation",
    "probe",
    "ruling",
    "settlement",
    "capex",
    "backlog",
    "capacity",
    "acquisition",
    "acquire",
    "offering",
    "notes",
    "loan",
    "credit",
    "appoint",
    "appoints",
    "appointed",
    "succession",
    "ceo",
    "cfo",
    "resign",
    "delay",
    "halt",
    "recall",
    "ban",
    "legislation",
    "export",
    "tariff",
    "subsidy",
    "funding",
    "investment",
    "stake",
    "merger",
    "shipment",
];

/// Capitalized words that name nothing on their own.
const CAP_STOP: [&str; 45] = [
    "The",
    "A",
    "An",
    "It",
    "Its",
    "This",
    "That",
    "These",
    "Those",
    "Wall",
    "Street",
    "US",
    "U.S.",
    "UK",
    "EU",
    "UN",
    "Fed",
    "CEO",
    "CFO",
    "COO",
    "AI",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
    "Buy",
    "Sell",
    "Hold",
    "Neutral",
    "Overweight",
];

/// Verbs that move a share price without stating anything.
const MOVE_WORDS: [&str; 30] = [
    "fell", "falls", "fall", "falling", "dropped", "drops", "drop", "rose", "rises", "rise",
    "gained", "gains", "gain", "slid", "slides", "slide", "declined", "declines", "tumbled",
    "tumbles", "plunged", "plunges", "down", "up", "lower", "higher", "sank", "sinks", "climbed",
    "jumped",
];

/// Verbs that state an action someone took, rather than a price move.
const ACTION_WORDS: [&str; 68] = [
    "raise",
    "raises",
    "raised",
    "cut",
    "cuts",
    "lower",
    "lowers",
    "lowered",
    "lift",
    "lifts",
    "lifted",
    "boost",
    "boosts",
    "boosted",
    "trim",
    "trims",
    "trimmed",
    "hike",
    "hikes",
    "hiked",
    "price",
    "prices",
    "priced",
    "sign",
    "signs",
    "signed",
    "win",
    "wins",
    "won",
    "lose",
    "loses",
    "lost",
    "buy",
    "buys",
    "bought",
    "sell",
    "sells",
    "sold",
    "plan",
    "plans",
    "planned",
    "expand",
    "expands",
    "build",
    "builds",
    "hire",
    "hires",
    "name",
    "names",
    "named",
    "set",
    "sets",
    "schedule",
    "schedules",
    "beat",
    "beats",
    "miss",
    "misses",
    "warn",
    "warns",
    "file",
    "files",
    "sue",
    "sues",
    "reveal",
    "reveals",
    "announce",
    "announces",
];

/// One provider item, already dated.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub(crate) date: NaiveDate,
    pub(crate) headline: String,
    pub(crate) summary: String,
}

impl Item {
    /// The provider's own words, used when compression is unavailable.
    pub(crate) fn verbatim(&self) -> NewsLine {
        NewsLine {
            date: self.date,
            text: super::format::single_line(&self.headline),
        }
    }
}

/// The instruction the model is held to.
pub(crate) const SYSTEM: &str = "You turn financial news items into one factual sentence each. \
Use only facts stated in the item. Name the actor (company, firm, person, or product), the action, \
and every number the item gives: price, target, estimate, amount, and date. When the item explains \
why a stock moved, keep that reason; never answer with only \"the stock fell/rose\" or \"was the \
subject of a report\". Do not add analysis, context, or opinions. Keep each item's ISO date exactly \
as given. Answer with one line per item, in the order given, as 'N. YYYY-MM-DD: sentence'.";

/// Ask the model to compress `items`, and keep only answers that pass the fence.
///
/// `complete` is the model call. Its error, an unavailable model, or an answer
/// with no usable line all fall back to the provider headlines.
pub(crate) async fn compress<F, Fut>(items: &[Item], complete: F) -> Vec<NewsLine>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<String, String>>,
{
    let items = select(items, MAX_ITEMS);
    if items.is_empty() {
        return Vec::new();
    }
    let prompt = prompt(&items);
    match complete(prompt).await {
        Ok(answer) => reconcile(&answer, &items),
        Err(_) => reconcile("", &items),
    }
}

/// The provider's headlines for the same items, without a model.
pub(crate) fn verbatim(items: &[Item]) -> Vec<NewsLine> {
    select(items, MAX_ITEMS)
        .iter()
        .filter(|item| informative(&item.headline))
        .map(Item::verbatim)
        .collect()
}

/// The items worth sending: specific ones first, then the newest.
fn select(items: &[Item], limit: usize) -> Vec<Item> {
    let mut chosen = items.to_vec();
    chosen.sort_by(|left, right| {
        score(right)
            .cmp(&score(left))
            .then_with(|| right.date.cmp(&left.date))
    });
    chosen.truncate(limit);
    chosen.sort_by_key(|item| std::cmp::Reverse(item.date));
    chosen
}

/// How much a headline promises to say, before the model rewrites it.
fn score(item: &Item) -> u8 {
    let mut score = 0;
    if informative(&item.headline) {
        score += 2;
    }
    if item.summary.trim().chars().count() >= THIN_SUMMARY {
        score += 1;
    }
    score
}

/// True when a provider headline is a template that says nothing.
///
/// Such an item is dropped before it reaches the model, unless its summary
/// carries enough text to explain the move.
pub(crate) fn item_is_vague(headline: &str, summary: &str) -> bool {
    let lower = headline.to_ascii_lowercase();
    let template = [
        "was the subject of",
        "here's why",
        "heres why",
        "what's going on with",
        "whats going on with",
        "what to know",
        "stock movers",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
        || movement_only(headline);
    let body = summary.trim();
    if body.chars().count() >= THIN_SUMMARY {
        return false;
    }
    // A short body is still enough when it states the reason.
    if body.chars().count() >= 30 && informative(body) {
        return false;
    }
    template
}

/// True when a sentence states something a reader can use.
pub(crate) fn informative(text: &str) -> bool {
    if text.chars().any(|character| character.is_ascii_digit()) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if has_event(&lower) {
        return true;
    }
    if ACTION_WORDS.iter().any(|word| contains_word(&lower, word)) {
        return true;
    }
    named_runs(text) >= 1 && !movement_only(text)
}

fn has_event(lower: &str) -> bool {
    EVENT_WORDS.iter().any(|word| contains_word(lower, word))
}

/// A share move and nothing else: "SanDisk stock fell on Tuesday".
fn movement_only(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let subject = ["stock", "shares", "share price", "stock price"]
        .iter()
        .any(|word| contains_word(&lower, word));
    let moved = MOVE_WORDS.iter().any(|word| contains_word(&lower, word));
    if !(subject && moved) {
        return false;
    }
    let stated = text.chars().any(|character| character.is_ascii_digit())
        || has_event(&lower)
        || ACTION_WORDS.iter().any(|word| contains_word(&lower, word));
    !stated
}

/// The number of capitalized runs after the first, so the subject company does
/// not count as a second name.
fn named_runs(text: &str) -> usize {
    let mut runs: usize = 0;
    let mut inside = false;
    for word in text.split_whitespace() {
        let word = word.trim_matches(|character: char| {
            !character.is_alphanumeric() && character != '&' && character != '.' && character != '-'
        });
        let named = word.chars().next().is_some_and(char::is_uppercase)
            && !CAP_STOP.iter().any(|stop| word.eq_ignore_ascii_case(stop))
            && !word.chars().any(|character| character.is_ascii_digit());
        if named {
            if !inside {
                runs += 1;
                inside = true;
            }
        } else {
            inside = false;
        }
    }
    runs.saturating_sub(1)
}

fn contains_word(haystack: &str, needle: &str) -> bool {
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
            return true;
        }
        from = end;
    }
    false
}

fn prompt(items: &[Item]) -> String {
    let mut out = String::from("Items:\n");
    for (index, item) in items.iter().enumerate() {
        out.push_str(&format!(
            "{}. {}: {}\n",
            index + 1,
            item.date,
            item.headline
        ));
        let summary = item.summary.trim();
        if !summary.is_empty() {
            out.push_str(&format!("   detail: {summary}\n"));
        }
    }
    out
}

/// One parsed model line.
struct Answer {
    index: Option<usize>,
    date: NaiveDate,
    text: String,
}

/// Keep only lines that name an item we supplied and say something specific.
///
/// Each accepted line fills one item; an item with no accepted line keeps its
/// own headline when that headline is specific, so several stories on one day
/// no longer collapse into one bullet.
fn reconcile(answer: &str, items: &[Item]) -> Vec<NewsLine> {
    let mut kept: Vec<Option<String>> = vec![None; items.len()];
    let mut used = vec![false; items.len()];
    for parsed in answer.lines().filter_map(parse_line) {
        let index = match parsed.index {
            Some(index)
                if index < items.len() && !used[index] && items[index].date == parsed.date =>
            {
                index
            }
            _ => match (0..items.len())
                .find(|index| !used[*index] && items[*index].date == parsed.date)
            {
                Some(index) => index,
                None => continue,
            },
        };
        let text = super::format::single_line(&parsed.text);
        if text.is_empty() || text.chars().count() > MAX_LEN || !informative(&text) {
            continue;
        }
        used[index] = true;
        kept[index] = Some(text);
    }
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match &kept[index] {
            Some(text) => out.push(NewsLine {
                date: item.date,
                text: text.clone(),
            }),
            None if informative(&item.headline) => out.push(item.verbatim()),
            None => {}
        }
    }
    out.sort_by_key(|line| std::cmp::Reverse(line.date));
    let mut seen = std::collections::HashSet::new();
    out.retain(|line| seen.insert(line.text.clone()));
    out
}

fn parse_line(line: &str) -> Option<Answer> {
    let line = line.trim().trim_start_matches(['-', '*', '•']).trim();
    let mut rest = line;
    let mut index = None;
    if let Some((number, tail)) = rest.split_once(['.', ')']) {
        if let Ok(parsed) = number.trim().parse::<usize>() {
            if (1..=MAX_ITEMS).contains(&parsed) {
                index = Some(parsed - 1);
                rest = tail.trim();
            }
        }
    }
    let (date, text) = rest.split_once(':')?;
    let date = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
    Some(Answer {
        index,
        date,
        text: text.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(date: &str, headline: &str) -> Item {
        Item {
            date: date.parse().unwrap(),
            headline: headline.to_string(),
            summary: String::new(),
        }
    }

    fn items() -> Vec<Item> {
        vec![
            item("2026-12-20", "Supplier raises December build plans"),
            item("2026-12-18", "Company prices $500m convertible notes"),
        ]
    }

    #[tokio::test]
    async fn a_dated_answer_is_kept_newest_first() {
        let lines = compress(&items(), |_| async {
            Ok("2026-12-18: Priced $500m convertible notes.\n2026-12-20: Supplier raised build plans."
                .to_string())
        })
        .await;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].date, "2026-12-20".parse().unwrap());
        assert_eq!(lines[0].text, "Supplier raised build plans.");
    }

    #[tokio::test]
    async fn eleven_items_on_one_day_all_keep_their_own_bullet() {
        let items = vec![
            item(
                "2026-12-23",
                "SpaceX to acquire $250 billion in NVIDIA chips",
            ),
            item(
                "2026-12-23",
                "NVIDIA reports $70 billion in 2026 AI investments",
            ),
            item(
                "2026-12-23",
                "S&P downgrades NVIDIA to AA- with negative outlook",
            ),
        ];
        let lines = compress(&items, |_| async {
            Ok("1. 2026-12-23: SpaceX to acquire $250 billion in NVIDIA chips.\n2. 2026-12-23: NVIDIA reported $70 billion in 2026 AI investments.\n3. 2026-12-23: S&P cut NVIDIA to AA-.".to_string())
        })
        .await;
        assert_eq!(lines.len(), 3, "{lines:?}");
    }

    #[tokio::test]
    async fn a_vague_line_falls_back_to_the_specific_headline() {
        let lines = compress(&items(), |_| async {
            Ok("2026-12-20: Stock fell on Tuesday.".to_string())
        })
        .await;
        // The vague line is dropped, and both items keep their own headlines.
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0].text, "Supplier raises December build plans");
    }

    #[tokio::test]
    async fn an_invented_date_is_dropped_and_the_item_keeps_its_headline() {
        let lines = compress(&items(), |_| async {
            Ok(
                "2026-12-24: Analyst day announced.\n2026-12-20: Supplier raised build plans."
                    .to_string(),
            )
        })
        .await;
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[1].date, "2026-12-18".parse().unwrap());
        assert_eq!(lines[1].text, "Company prices $500m convertible notes");
    }

    #[tokio::test]
    async fn a_numbered_line_lands_on_its_own_item() {
        let lines = compress(&items(), |_| async {
            Ok("2. 2026-12-18: Company priced $500m of convertible notes.".to_string())
        })
        .await;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "Supplier raises December build plans");
        assert_eq!(lines[1].text, "Company priced $500m of convertible notes.");
    }

    #[tokio::test]
    async fn a_template_item_with_no_body_is_vague() {
        assert!(item_is_vague(
            "Applied Digital stock was the subject of a Thursday report",
            ""
        ));
        assert!(item_is_vague("SanDisk stock fell on Tuesday", ""));
        assert!(!item_is_vague(
            "Sandisk Shares Decline Following New U.S. Chip Export Legislation",
            ""
        ));
        // A short headline with a real detail in the summary is kept.
        assert!(!item_is_vague(
            "Why the stock fell",
            "The company cut its full-year revenue guidance to $1.2 billion."
        ));
    }

    #[test]
    fn a_bullet_needs_a_fact_not_a_price_move() {
        assert!(!informative("SanDisk stock fell on Tuesday."));
        assert!(!informative(
            "Applied Digital stock was the subject of a report."
        ));
        assert!(informative("Wells Fargo cut its target to $18 from $55."));
        assert!(informative(
            "Cantor Fitzgerald downgraded Nebius to Neutral."
        ));
        assert!(informative("Nebius issued a $40B-$45B capex forecast."));
        assert!(informative("NVIDIA joins Frontier Model Forum."));
    }

    #[tokio::test]
    async fn a_multi_line_paragraph_falls_back_to_the_headlines() {
        let lines = compress(&items(), |_| async {
            Ok("Here is a summary:\n- the supplier news is good\n- bonds are cheap".to_string())
        })
        .await;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "Supplier raises December build plans");
    }

    #[tokio::test]
    async fn a_model_error_falls_back_and_never_fails_the_block() {
        let lines = compress(&items(), |_| async { Err("model unavailable".to_string()) }).await;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "Company prices $500m convertible notes");
    }

    #[tokio::test]
    async fn a_bullet_longer_than_the_limit_is_dropped() {
        let long = format!("2026-12-20: {}", "x".repeat(MAX_LEN + 1));
        let lines = compress(&items(), move |_| async move { Ok(long) }).await;
        assert_eq!(lines.len(), 2, "the over-long line fell back");
        assert_eq!(lines[0].text, "Supplier raises December build plans");
    }

    #[test]
    fn the_most_specific_items_win_the_eight_slots() {
        let mut items = (1..=10)
            .map(|day| item(&format!("2026-12-{day:02}"), "Stock moved"))
            .collect::<Vec<_>>();
        items.push(item(
            "2026-12-01",
            "Wedbush lifts Nebius target to $150 from $120",
        ));
        let chosen = select(&items, MAX_ITEMS);
        assert_eq!(chosen.len(), MAX_ITEMS);
        assert!(
            chosen
                .iter()
                .any(|item| item.headline.starts_with("Wedbush")),
            "a specific older item outranks vague newer ones"
        );
    }
}
