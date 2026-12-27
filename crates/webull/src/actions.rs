//! Parsing for the guest dividend and split calendar.

use crate::error::{Error, Result};
use crate::types::{date, integer, number, text, ActionKind, CorporateAction};
use serde_json::Value;

/// One dividend or split row per entry, for every listing in the response.
///
/// A row without an exchange-local ex-date or a ticker id is skipped rather
/// than guessed, so a caller can always tell which listing a row belongs to.
pub(crate) fn parse_action_rows(body: &[u8], kind: ActionKind) -> Result<Vec<CorporateAction>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("corporate-action response is not a list".to_string()))?;
    let actions = rows
        .iter()
        .filter_map(|row| {
            let ex_date = date(row.get("exDate"))?;
            let ticker = row.get("ticker");
            let ticker_id = integer(row.get("quoteId"))
                .or_else(|| integer(ticker.and_then(|ticker| ticker.get("tickerId"))))
                .and_then(|value| u64::try_from(value).ok())?;
            let currency = text(ticker.and_then(|ticker| ticker.get("currencyCode")));
            let plan = text(row.get("planDesc"));
            let amount = number(row.get("dividendAmount"));
            let (ratio_new, ratio_old) = (number(row.get("ratioNew")), number(row.get("ratioOld")));
            let id = match kind {
                ActionKind::Dividend => text(row.get("dividendId"))?,
                ActionKind::Split => format!(
                    "split-{ex_date}-{}-{}",
                    ratio_new.unwrap_or_default(),
                    ratio_old.unwrap_or_default()
                ),
            };
            Some(CorporateAction {
                kind,
                ticker_id,
                id,
                symbol: text(ticker.and_then(|ticker| ticker.get("symbol"))).unwrap_or_default(),
                ex_date,
                pay_date: date(row.get("payDate")),
                publish_date: date(row.get("publishDate")),
                amount,
                ratio_new,
                ratio_old,
                currency,
                plan,
                status: integer(row.get("status")),
            })
        })
        .collect::<Vec<_>>();
    Ok(actions)
}

/// Rows for one listing. A row for another ticker is dropped rather than
/// decorating the wrong symbol.
#[cfg(test)]
pub(crate) fn parse_actions(
    body: &[u8],
    kind: ActionKind,
    instrument: &crate::Instrument,
) -> Result<Vec<CorporateAction>> {
    let mut rows = parse_action_rows(body, kind)?;
    rows.retain(|action| action.ticker_id == instrument.ticker_id);
    for row in &mut rows {
        if row.symbol.is_empty() {
            row.symbol = instrument.symbol.clone();
        }
    }
    Ok(rows)
}
