//! Compress a symbol's recent news into one dated sentence each.
//!
//! The bullets are the only generated text in the block, so they are fenced in:
//! the model sees the provider's dated headlines and summaries and may only
//! compress them. Its answer is checked line by line — the date must be one of
//! the dates it was given, the line must be a single line — and anything that
//! fails is dropped. When no model is configured, or every line fails, the
//! bullets fall back to the provider headlines verbatim.

use super::NewsLine;
use chrono::NaiveDate;

/// The most items one symbol contributes.
pub(crate) const MAX_ITEMS: usize = 8;
/// The longest a bullet may be, in characters.
const MAX_LEN: usize = 220;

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
pub(crate) const SYSTEM: &str = "You compress financial news into one factual sentence per item. \
Use only facts stated in the items you are given. Do not add context, analysis, \
price targets, or opinions. Keep each item's ISO date exactly as given. \
Answer with one line per item and nothing else, in the form 'YYYY-MM-DD: sentence'.";

/// Ask the model to compress `items`, and keep only answers that pass the fence.
///
/// `complete` is the model call. Its error, an unavailable model, or an answer
/// with no usable line all fall back to the provider headlines.
pub(crate) async fn compress<F, Fut>(items: &[Item], complete: F) -> Vec<NewsLine>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<String, String>>,
{
    let items = &items[..items.len().min(MAX_ITEMS)];
    if items.is_empty() {
        return Vec::new();
    }
    let prompt = prompt(items);
    match complete(prompt).await {
        Ok(answer) => {
            let kept = filter(&answer, items);
            if kept.is_empty() {
                fallback(items)
            } else {
                kept
            }
        }
        Err(_) => fallback(items),
    }
}

fn prompt(items: &[Item]) -> String {
    let mut out = String::from("Items:\n");
    for item in items {
        out.push_str(&format!("{}: {}\n", item.date, item.headline));
        let summary = item.summary.trim();
        if !summary.is_empty() {
            out.push_str(&format!("  detail: {summary}\n"));
        }
    }
    out
}

fn fallback(items: &[Item]) -> Vec<NewsLine> {
    items.iter().map(Item::verbatim).collect()
}

/// Keep only lines that name a date we supplied and stay a single sentence.
fn filter(answer: &str, items: &[Item]) -> Vec<NewsLine> {
    let dates = items.iter().map(|item| item.date).collect::<Vec<_>>();
    let mut out: Vec<NewsLine> = Vec::new();
    for line in answer.lines() {
        let line = line.trim().trim_start_matches('-').trim();
        let Some((date, text)) = line.split_once(':') else {
            continue;
        };
        let Ok(date) = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d") else {
            continue;
        };
        if !dates.contains(&date) {
            continue;
        }
        let text = super::format::single_line(text);
        if text.is_empty() || text.chars().count() > MAX_LEN {
            continue;
        }
        // One bullet per date: a model that repeats a day adds nothing.
        out.retain(|kept| kept.date != date);
        out.push(NewsLine { date, text });
    }
    out.sort_by_key(|line| line.date);
    out.reverse();
    out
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
            Ok("2026-12-18: Priced $500m convertible notes.\n2026-12-20: Supplier raised build plans.".to_string())
        })
        .await;
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].date, "2026-12-20".parse().unwrap());
        assert_eq!(lines[0].text, "Supplier raised build plans.");
    }

    #[tokio::test]
    async fn an_invented_date_is_dropped() {
        let lines = compress(&items(), |_| async {
            Ok(
                "2026-12-24: Analyst day announced.\n2026-12-20: Supplier raised build plans."
                    .to_string(),
            )
        })
        .await;
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].date, "2026-12-20".parse().unwrap());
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
}
