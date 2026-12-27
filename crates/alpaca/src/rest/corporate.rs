//! Corporate actions: the declared splits and dividends Alpaca publishes.
//!
//! Rows are sorted by process date, so a caller asks for a process-date window
//! and then filters on the date it displays. The endpoint reports what has been
//! declared; an empty answer means nothing was declared for that window, not
//! that nothing will happen.

use super::AlpacaClient;
use crate::error::Result;
use chrono::NaiveDate;
use serde::Deserialize;
use std::collections::HashMap;

/// The two kinds of action the Calendar and reminders use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Split,
    Dividend,
}

impl ActionKind {
    /// The wire names this kind asks for. Every supported split or dividend
    /// type is listed, so a stock dividend or a unit split is not lost.
    pub const fn types(self) -> &'static str {
        match self {
            Self::Split => "forward_split,reverse_split,unit_split",
            Self::Dividend => {
                "cash_dividend,stock_dividend,capital_gains_distribution,rights_distribution"
            }
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key {
            "forward_splits" | "reverse_splits" | "unit_splits" => Some(Self::Split),
            "cash_dividends"
            | "stock_dividends"
            | "capital_gains_distributions"
            | "rights_distributions" => Some(Self::Dividend),
            _ => None,
        }
    }
}

/// One declared action, normalised across the endpoint's type buckets.
#[derive(Clone, Debug, PartialEq)]
pub struct CorporateAction {
    pub id: String,
    pub symbol: String,
    pub kind: ActionKind,
    /// The endpoint's own type name, e.g. `cash_dividend`.
    pub action_type: String,
    /// The date the action is processed, which is the endpoint's sort key.
    pub process_date: NaiveDate,
    /// The date the action takes effect for a holder.
    pub ex_date: NaiveDate,
    /// The date a cash distribution is paid, when the row states one.
    pub pay_date: Option<NaiveDate>,
    /// Cash per share, for a cash dividend.
    pub rate: Option<f64>,
    /// Shares received and shares replaced, for a split.
    pub new_rate: Option<f64>,
    pub old_rate: Option<f64>,
}

impl CorporateAction {
    /// Whether a shareholder receives shares rather than cash.
    pub fn is_cash(&self) -> bool {
        self.rate.is_some()
    }
}

/// One page of corporate actions.
pub struct CorporateActionsPage {
    pub actions: Vec<CorporateAction>,
    /// Rows that carried no usable date, so a caller can say what it dropped.
    pub skipped: usize,
    pub next_page_token: Option<String>,
}

/// The most pages one window is read through. A month of U.S. splits and
/// dividends is far short of this; the cap only stops a looping token.
pub const MAX_PAGES: usize = 12;

impl AlpacaClient {
    /// One page of actions for a process-date window.
    pub async fn corporate_actions(
        &self,
        symbols: Option<&[String]>,
        kind: ActionKind,
        start: NaiveDate,
        end: NaiveDate,
        limit: u32,
        page_token: Option<&str>,
    ) -> Result<CorporateActionsPage> {
        let mut params = vec![
            ("types", kind.types().to_string()),
            ("start", start.to_string()),
            ("end", end.to_string()),
            ("limit", limit.clamp(1, 1000).to_string()),
        ];
        if let Some(symbols) = symbols {
            let list = symbols
                .iter()
                .map(|symbol| symbol.trim().to_ascii_uppercase())
                .filter(|symbol| !symbol.is_empty())
                .collect::<Vec<_>>()
                .join(",");
            if !list.is_empty() {
                params.push(("symbols", list));
            }
        }
        if let Some(token) = page_token {
            if !token.is_empty() {
                params.push(("page_token", token.to_string()));
            }
        }
        let page: WirePage = self
            .get(
                &self.auth.data_url.clone(),
                "/v1/corporate-actions",
                &params,
            )
            .await?;
        Ok(page.into_page(kind))
    }

    /// Every declared action of one kind in a window, following the token.
    pub async fn corporate_actions_window(
        &self,
        symbols: Option<&[String]>,
        kind: ActionKind,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<CorporateActionsPage> {
        let mut actions = Vec::new();
        let mut skipped = 0;
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = self
                .corporate_actions(symbols, kind, start, end, 1000, token.as_deref())
                .await?;
            actions.extend(page.actions);
            skipped += page.skipped;
            match page.next_page_token {
                Some(next) if !next.is_empty() => token = Some(next),
                _ => {
                    return Ok(CorporateActionsPage {
                        actions,
                        skipped,
                        next_page_token: None,
                    })
                }
            }
        }
        Ok(CorporateActionsPage {
            actions,
            skipped,
            next_page_token: token,
        })
    }
}

/// The endpoint sends `null` for a field it has no value for, including the
/// pagination token, so every optional wire string accepts both a missing field
/// and an explicit null. Deserialising them as plain strings rejected whole
/// pages of otherwise usable rows.
#[derive(Deserialize)]
struct WirePage {
    #[serde(default)]
    corporate_actions: HashMap<String, Vec<WireAction>>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct WireAction {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    symbol: Option<String>,
    #[serde(default)]
    process_date: Option<String>,
    #[serde(default)]
    ex_date: Option<String>,
    #[serde(default)]
    payable_date: Option<String>,
    #[serde(default)]
    rate: Option<f64>,
    #[serde(default)]
    new_rate: Option<f64>,
    #[serde(default)]
    old_rate: Option<f64>,
}

/// A wire string, where a missing field and an explicit null both mean "none".
fn wire_text(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("")
}

impl WirePage {
    fn into_page(self, kind: ActionKind) -> CorporateActionsPage {
        let mut actions = Vec::new();
        let mut skipped = 0;
        for (key, rows) in self.corporate_actions {
            // Only the buckets this request asked for are read; the endpoint
            // ignores `types` for some rows over time, so it is filtered here too.
            let Some(row_kind) = ActionKind::from_key(&key) else {
                continue;
            };
            if row_kind != kind {
                continue;
            }
            let action_type = key.trim_end_matches('s').to_string();
            for row in rows {
                match (
                    date(wire_text(&row.ex_date)),
                    date(wire_text(&row.process_date)),
                ) {
                    (Some(ex_date), Some(process_date)) => actions.push(CorporateAction {
                        id: wire_text(&row.id).to_string(),
                        symbol: wire_text(&row.symbol).to_ascii_uppercase(),
                        kind: row_kind,
                        action_type: action_type.clone(),
                        process_date,
                        ex_date,
                        pay_date: date(wire_text(&row.payable_date)),
                        rate: row.rate,
                        new_rate: row.new_rate,
                        old_rate: row.old_rate,
                    }),
                    // A row without a usable date cannot be placed on a
                    // calendar, and is reported rather than guessed.
                    _ => skipped += 1,
                }
            }
        }
        actions.sort_by(|left, right| {
            left.process_date
                .cmp(&right.process_date)
                .then_with(|| left.symbol.cmp(&right.symbol))
                .then_with(|| left.id.cmp(&right.id))
        });
        CorporateActionsPage {
            actions,
            skipped,
            next_page_token: self
                .next_page_token
                .filter(|token| !token.trim().is_empty()),
        }
    }
}

fn date(value: &str) -> Option<NaiveDate> {
    let value = value.trim();
    (!value.is_empty())
        .then(|| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(body: &str) -> CorporateActionsPage {
        serde_json::from_str::<WirePage>(body)
            .expect("fixture")
            .into_page(ActionKind::Dividend)
    }

    #[test]
    fn dividends_keep_their_rate_and_dates() {
        let page = page(
            r#"{"corporate_actions":{"cash_dividends":[
                {"id":"a","symbol":"FCF","process_date":"2023-05-19","ex_date":"2023-05-04","payable_date":"2023-05-19","rate":0.125},
                {"id":"b","symbol":"FCF","process_date":"2023-05-18","ex_date":"2023-05-03","rate":0.1}
            ]},"next_page_token":""}"#,
        );
        assert_eq!(page.actions.len(), 2);
        assert_eq!(
            page.actions[0].ex_date,
            NaiveDate::from_ymd_opt(2023, 5, 3).unwrap()
        );
        assert_eq!(page.actions[0].rate, Some(0.1));
        assert_eq!(
            page.actions[1].pay_date,
            Some(NaiveDate::from_ymd_opt(2023, 5, 19).unwrap())
        );
        assert_eq!(page.actions[0].action_type, "cash_dividend");
        assert!(page.actions[0].is_cash());
        assert!(page.next_page_token.is_none());
    }

    #[test]
    fn a_split_reports_both_ratios() {
        let page = serde_json::from_str::<WirePage>(
            r#"{"corporate_actions":{"forward_splits":[
                {"id":"s","symbol":"sre","process_date":"2023-08-22","ex_date":"2023-08-22","new_rate":2,"old_rate":1}
            ]},"next_page_token":"next"}"#,
        )
        .expect("fixture")
        .into_page(ActionKind::Split);
        assert_eq!(page.actions[0].symbol, "SRE");
        assert_eq!(page.actions[0].new_rate, Some(2.0));
        assert_eq!(page.actions[0].old_rate, Some(1.0));
        assert!(page.actions[0].rate.is_none());
        assert_eq!(page.next_page_token.as_deref(), Some("next"));
    }

    #[test]
    fn rows_of_another_bucket_are_not_returned() {
        // The endpoint can answer with more buckets than were asked for.
        let page = page(
            r#"{"corporate_actions":{
                "cash_dividends":[{"id":"a","symbol":"AAA","process_date":"2023-05-19","ex_date":"2023-05-04","rate":0.2}],
                "name_changes":[{"id":"n","symbol":"BBB","process_date":"2023-05-19","ex_date":"2023-05-04"}]
            },"next_page_token":""}"#,
        );
        assert_eq!(page.actions.len(), 1);
        assert_eq!(page.actions[0].symbol, "AAA");
    }

    #[test]
    fn a_null_token_ends_the_pages_and_keeps_the_rows() {
        // The endpoint documents the token as string or null, and null is the
        // normal last page. Treating it as a string rejected the whole answer.
        let page = serde_json::from_str::<WirePage>(
            r#"{"corporate_actions":{"forward_splits":[
                {"id":"s","symbol":"SRE","process_date":"2023-08-22","ex_date":"2023-08-22","new_rate":2,"old_rate":1}
            ]},"next_page_token":null}"#,
        )
        .expect("a null token is a value, not a type error")
        .into_page(ActionKind::Split);
        assert_eq!(page.actions.len(), 1);
        assert_eq!(page.actions[0].symbol, "SRE");
        assert!(page.next_page_token.is_none());
    }

    #[test]
    fn null_fields_do_not_reject_the_row() {
        let page = page(
            r#"{"corporate_actions":{"cash_dividends":[
                {"id":"a","symbol":"MU","cusip":null,"process_date":"2026-12-18","ex_date":"2026-12-28","payable_date":null,"rate":0.15}
            ]},"next_page_token":null}"#,
        );
        assert_eq!(page.actions.len(), 1);
        assert_eq!(page.actions[0].pay_date, None);
        assert_eq!(page.actions[0].rate, Some(0.15));
    }

    #[test]
    fn a_row_without_a_date_is_counted_not_placed() {
        let page = page(
            r#"{"corporate_actions":{"cash_dividends":[
                {"id":"a","symbol":"AAA","process_date":"","ex_date":""}
            ]},"next_page_token":""}"#,
        );
        assert!(page.actions.is_empty());
        assert_eq!(page.skipped, 1);
    }
}
