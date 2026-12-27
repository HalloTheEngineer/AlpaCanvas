//! Parser tests for annual fundamentals and the quarterly reference.

use super::*;
use chrono::TimeZone;

fn facts() -> Value {
    serde_json::json!({
        "cik": 1,
        "entityName": "Fixture Inc.",
        "facts": {
            "us-gaap": {
                "Revenues": {"units": {"USD": [
                    {"start":"2022-01-01","end":"2022-12-31","val":100.0,"form":"10-K","filed":"2023-02-01"},
                    {"start":"2023-01-01","end":"2023-12-31","val":120.0,"form":"10-K","filed":"2024-02-01"},
                    {"start":"2024-01-01","end":"2024-12-31","val":150.0,"form":"10-K","filed":"2025-02-01"}
                ]}},
                "NetIncomeLoss": {"units": {"USD": [
                    {"start":"2022-01-01","end":"2022-12-31","val":10.0,"form":"10-K","filed":"2023-02-01"},
                    {"start":"2023-01-01","end":"2023-12-31","val":12.0,"form":"10-K","filed":"2024-02-01"},
                    {"start":"2024-01-01","end":"2024-12-31","val":15.0,"form":"10-K","filed":"2025-02-01"}
                ]}},
                "StockholdersEquity": {"units": {"USD": [
                    {"end":"2022-12-31","val":50.0,"form":"10-K","filed":"2023-02-01"},
                    {"end":"2023-12-31","val":60.0,"form":"10-K","filed":"2024-02-01"},
                    {"end":"2024-12-31","val":70.0,"form":"10-K","filed":"2025-02-01"}
                ]}},
                "OperatingIncomeLoss": {"units": {"USD": [
                    {"start":"2024-01-01","end":"2024-12-31","val":25.0,"form":"10-K","filed":"2025-02-01"}
                ]}},
                "CashAndCashEquivalentsAtCarryingValue": {"units": {"USD": [
                    {"end":"2024-12-31","val":40.0,"form":"10-K","filed":"2025-02-01"}
                ]}},
                "LongTermDebtNoncurrent": {"units": {"USD": [
                    {"end":"2024-12-31","val":20.0,"form":"10-K","filed":"2025-02-01"}
                ]}},
                "DebtCurrent": {"units": {"USD": [
                    {"end":"2024-12-31","val":5.0,"form":"10-K","filed":"2025-02-01"}
                ]}}
            },
            "dei": {
                "EntityCommonStockSharesOutstanding": {"units": {"shares": [
                    {"end":"2024-12-31","val":10.0,"form":"10-K","filed":"2025-02-01"}
                ]}}
            }
        }
    })
}

#[test]
fn parses_annual_10k_values_and_point_in_time() {
    let as_of = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
    let parsed = parse("FIX", &facts(), as_of).unwrap();
    assert_eq!(parsed.years.len(), 2);
    assert_eq!(parsed.latest().unwrap().revenue, Some(120.0));
    assert_eq!(parsed.latest().unwrap().net_income, Some(12.0));
    assert!(parsed
        .warnings
        .iter()
        .any(|warning| warning.contains("only 2")));
}

#[test]
fn combines_debt_and_prefers_dei_shares() {
    let as_of = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    let parsed = parse("FIX", &facts(), as_of).unwrap();
    let latest = parsed.latest().unwrap();
    assert_eq!(latest.revenue, Some(150.0));
    assert_eq!(latest.net_income, Some(15.0));
    assert_eq!(latest.equity, Some(70.0));
    assert_eq!(latest.debt, Some(25.0));
    assert_eq!(latest.shares, Some(10.0));
    assert_eq!(latest.net_debt(), Some(-15.0));
}

#[test]
fn accepts_a_string_cik_and_falls_back_to_the_symbol() {
    let mut value = facts();
    value["cik"] = serde_json::json!("2115436");
    value.as_object_mut().unwrap().remove("entityName");
    let parsed = parse(
        "XOM",
        &value,
        Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
    )
    .unwrap();
    assert_eq!(parsed.cik, 2_115_436);
    assert_eq!(parsed.entity_name, "XOM");
}

#[test]
fn quarterly_eps_reference_keeps_filed_quarters_only() {
    let mut value = facts();
    value["facts"]["us-gaap"]["EarningsPerShareBasic"] = serde_json::json!({
        "units": {"USD/shares": [
            {"start":"2026-07-01","end":"2026-09-30","val":0.05,"form":"10-Q","filed":"2026-10-01","fy":2026,"fp":"Q3"},
            {"start":"2026-07-01","end":"2026-09-30","val":0.07,"form":"10-Q","filed":"2026-11-06","fy":2026,"fp":"Q3","accn":"0001158114-26-000123"},
            {"start":"2026-01-01","end":"2026-12-31","val":0.2,"form":"10-K","filed":"2027-02-20","fy":2026,"fp":"FY"},
            {"start":"2026-10-01","end":"2026-12-31","val":0.11,"form":"10-Q","filed":"2027-02-05","fy":2026,"fp":"Q4"}
        ]}
    });
    value["facts"]["us-gaap"]["EarningsPerShareDiluted"] = serde_json::json!({
        "units": {"USD/shares": [
            {"start":"2026-07-01","end":"2026-09-30","val":0.069,"form":"10-Q","filed":"2026-11-06","fy":2026,"fp":"Q3"}
        ]}
    });
    value["facts"]["us-gaap"]["RevenueFromContractWithCustomerExcludingAssessedTax"] = serde_json::json!({
        "units": {"USD": [
            {"start":"2026-07-01","end":"2026-09-30","val":269875000.0,"form":"10-Q","filed":"2026-11-06"}
        ]}
    });
    let as_of = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap();
    let parsed = parse("FIX", &value, as_of).unwrap();
    // The full-year row is not a quarter, and the Q4 filing is not yet
    // available on the run date.
    assert_eq!(parsed.quarters.len(), 1);
    let quarter = &parsed.quarters[0];
    assert_eq!(
        quarter.period_end,
        NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
    );
    assert_eq!(quarter.fiscal_quarter, Some(3));
    // The later filing for the same period supersedes the earlier one.
    assert_eq!(quarter.basic, Some(0.07));
    assert_eq!(quarter.diluted, Some(0.069));
    assert_eq!(quarter.reported(), Some((0.069, "GAAP diluted")));
    // Revenue and the filing identity come from the same period end.
    assert_eq!(quarter.revenue, Some(269_875_000.0));
    assert_eq!(quarter.accession.as_deref(), Some("0001158114-26-000123"));
}
