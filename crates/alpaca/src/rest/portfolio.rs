//! Account equity history and its query parameters.

use super::AlpacaClient;
use crate::error::{Error, Result};
use alpa_domain::{EquityRange, IntradayReporting, PortfolioHistory, PortfolioHistoryResponse};
use chrono::{NaiveDate, TimeZone, Utc};
use chrono_tz::America::New_York;

impl AlpacaClient {
    pub async fn portfolio_history(
        &self,
        range: EquityRange,
        reporting: IntradayReporting,
    ) -> Result<PortfolioHistory> {
        if !range.is_valid() {
            return Err(Error::Config(
                "custom range end date must be on or after the start date".into(),
            ));
        }
        let path = "/v2/account/portfolio/history";
        let timeframe = range.timeframe();
        let response: PortfolioHistoryResponse = match self
            .get(
                &self.auth.base_url,
                path,
                &portfolio_params(range, timeframe, reporting),
            )
            .await
        {
            Ok(response) => response,
            Err(Error::Api {
                status,
                ref message,
                ..
            }) if timeframe != "1D"
                && matches!(status, 400 | 422)
                && message.to_ascii_lowercase().contains("timeframe") =>
            {
                tracing::debug!(%range, "retrying portfolio history with daily bars");
                self.get(
                    &self.auth.base_url,
                    path,
                    &portfolio_params(range, "1D", reporting),
                )
                .await?
            }
            Err(error) => return Err(error),
        };
        Ok(PortfolioHistory::from_response(response, range, reporting))
    }
}

pub(super) fn portfolio_params(
    range: EquityRange,
    timeframe: &str,
    reporting: IntradayReporting,
) -> Vec<(&'static str, String)> {
    let mut params = vec![
        ("timeframe", timeframe.to_string()),
        ("cashflow_types", "JNLC,CSD,CSW".to_string()),
    ];
    match range {
        EquityRange::Preset { range } => {
            params.push(("period", range.period().to_string()));
        }
        EquityRange::Custom { start, end } => {
            let (start, end) = custom_bounds(start, end, timeframe);
            params.push(("start", start));
            params.push(("end", end));
        }
    }
    if timeframe != "1D" {
        params.push(("intraday_reporting", reporting.as_api().to_string()));
    }
    params
}

fn custom_bounds(start: NaiveDate, end: NaiveDate, timeframe: &str) -> (String, String) {
    let start_naive = start.and_hms_opt(0, 0, 0).expect("valid start time");
    let end_naive = end.and_hms_opt(23, 59, 59).expect("valid end time");
    if timeframe == "1D" {
        return (
            format!("{}T00:00:00Z", start.format("%Y-%m-%d")),
            format!("{}T23:59:59Z", end.format("%Y-%m-%d")),
        );
    }
    let start_utc = New_York
        .from_local_datetime(&start_naive)
        .earliest()
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&start_naive));
    let end_utc = New_York
        .from_local_datetime(&end_naive)
        .earliest()
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&end_naive));
    (start_utc.to_rfc3339(), end_utc.to_rfc3339())
}
