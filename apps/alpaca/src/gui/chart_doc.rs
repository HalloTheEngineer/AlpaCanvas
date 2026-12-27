//! Chart markers from the documented calendars.
//!
//! Finnhub supplies earnings dates and Alpaca the corporate actions. Each route
//! is read on its own, so one provider failing still leaves the other's markers
//! on the chart.

use super::chart_events::{ChartMarker, MarkerBody, MarkerSet};
use chrono::{NaiveDate, Utc};

/// Markers from the documented calendars: Finnhub for earnings, Alpaca for
/// corporate actions. One failing route still leaves the other's markers.
pub(crate) async fn documented(
    symbol: &str,
    start: NaiveDate,
    end: NaiveDate,
    options: &alpa_client::ResolveOptions,
    monitor: &std::sync::Arc<alpa_client::NetworkMonitor>,
) -> Result<MarkerSet, String> {
    let earnings = crate::gui::alt_sources::finnhub(options);
    let earnings = match earnings {
        Ok(service) => service
            .earnings_calendar(symbol, &start.to_string(), &end.to_string())
            .await
            .map_err(|error| format!("Finnhub calendar failed: {error}")),
        Err(error) => Err(error),
    };
    let client = crate::gui::alt_sources::alpaca(options, monitor);
    let actions = match client {
        Ok(client) => {
            let symbols = [symbol.to_ascii_uppercase()];
            match client
                .corporate_actions_window(
                    Some(&symbols),
                    alpa_client::ActionKind::Dividend,
                    start,
                    end,
                )
                .await
            {
                Ok(dividends) => match client
                    .corporate_actions_window(
                        Some(&symbols),
                        alpa_client::ActionKind::Split,
                        start,
                        end,
                    )
                    .await
                {
                    Ok(splits) => Ok((dividends.actions, splits.actions)),
                    Err(error) => Err(format!("Alpaca split calendar failed: {error}")),
                },
                Err(error) => Err(format!("Alpaca dividend calendar failed: {error}")),
            }
        }
        Err(error) => Err(error),
    };
    let mut markers = Vec::new();
    let mut fetched_at = None;
    match earnings {
        Ok(rows) => {
            fetched_at = Some(Utc::now());
            for row in rows {
                let Ok(date) = NaiveDate::parse_from_str(row.date.trim(), "%Y-%m-%d") else {
                    continue;
                };
                let (Some(year), Some(quarter)) = (row.year, row.quarter) else {
                    continue;
                };
                if quarter <= 0 {
                    continue;
                }
                markers.push(ChartMarker {
                    id: format!("earnings-{}-{year}-{quarter}", symbol.to_ascii_uppercase()),
                    date,
                    body: MarkerBody::Earnings {
                        fiscal_year: year as i32,
                        fiscal_quarter: quarter as i32,
                        reported: row.eps_actual.is_some(),
                        actual_eps: row.eps_actual,
                    },
                });
            }
        }
        Err(error) => {
            if fetched_at.is_none() {
                markers.clear();
            }
            tracing::debug!(%error, "documented earnings markers unavailable");
        }
    }
    match actions {
        Ok((dividends, splits)) => {
            fetched_at = Some(fetched_at.unwrap_or_else(Utc::now));
            for action in dividends {
                markers.push(ChartMarker {
                    id: action.id.clone(),
                    date: action.ex_date,
                    body: MarkerBody::Dividend {
                        amount: action.rate,
                        currency: Some("USD".to_string()),
                        pay_date: action.pay_date,
                        plan: None,
                    },
                });
            }
            for action in splits {
                markers.push(ChartMarker {
                    id: action.id.clone(),
                    date: action.ex_date,
                    body: MarkerBody::Split {
                        ratio: split_ratio_label(&action),
                        announced: Some(action.process_date),
                    },
                });
            }
        }
        Err(error) => tracing::debug!(%error, "documented corporate actions unavailable"),
    }
    let Some(fetched_at) = fetched_at else {
        return Err(format!("{symbol}: both documented calendars failed"));
    };
    markers.sort_by_key(|marker| marker.date);
    markers.dedup_by(|later, earlier| later.id == earlier.id);
    Ok(MarkerSet {
        markers,
        // The documented feeds answer by symbol, so no listing identity is
        // claimed for them.
        ticker_id: 0,
        exchange: String::new(),
        fetched_at,
        source: "Finnhub and Alpaca calendars".to_string(),
    })
}

/// A split ratio in the provider's own direction.
fn split_ratio_label(action: &alpa_client::CorporateAction) -> Option<String> {
    match (action.new_rate, action.old_rate) {
        (Some(new), Some(old)) if old != 0.0 => Some(format!("{new}:{old}")),
        _ => None,
    }
}
