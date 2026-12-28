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

#[test]
fn the_balance_sheet_comes_from_the_newest_filing() {
    let facts = serde_json::json!({
        "us-gaap": {
            "CashAndCashEquivalentsAtCarryingValue": {"units": {"USD": [
                {"end":"2025-12-31","val":80.0,"form":"10-K","filed":"2026-02-01"},
                {"end":"2026-09-30","val":100.0,"form":"10-Q","filed":"2026-11-01"}
            ]}},
            "LongTermDebtNoncurrent": {"units": {"USD": [
                {"end":"2026-09-30","val":60.0,"form":"10-Q","filed":"2026-11-01"}
            ]}},
            "DebtCurrent": {"units": {"USD": [
                {"end":"2026-09-30","val":40.0,"form":"10-Q","filed":"2026-11-01"}
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let balance = balance_sheet(&facts, as_of).expect("a balance sheet");
    // The quarter is newer than the 10-K, and both debt tags are summed.
    assert_eq!(balance.cash, Some(100.0));
    assert_eq!(balance.debt, Some(100.0));
    assert_eq!(
        balance.period_end,
        NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
    );
}

#[test]
fn ifrs_filers_are_read_too() {
    let facts = serde_json::json!({
        "ifrs-full": {
            "CashAndCashEquivalents": {"units": {"USD": [
                {"end":"2026-06-30","val":250.0,"form":"20-F","filed":"2026-09-01"}
            ]}},
            "Borrowings": {"units": {"USD": [
                {"end":"2026-06-30","val":70.0,"form":"20-F","filed":"2026-09-01"}
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let balance = balance_sheet(&facts, as_of).expect("an IFRS balance sheet");
    assert_eq!(balance.cash, Some(250.0));
    assert_eq!(balance.debt, Some(70.0));
}

#[test]
fn four_quarters_make_a_ttm_and_three_do_not() {
    let quarter = |start: &str, end: &str, value: f64| serde_json::json!({"start": start, "end": end, "val": value, "form": "10-Q", "filed": end});
    let facts = serde_json::json!({
        "us-gaap": {
            "Revenues": {"units": {"USD": [
                quarter("2025-10-01", "2025-12-31", 10.0),
                quarter("2026-01-01", "2026-03-31", 10.0),
                quarter("2026-04-01", "2026-06-30", 10.0),
                quarter("2026-07-01", "2026-09-30", 10.0)
            ]}},
            "EarningsPerShareDiluted": {"units": {"USD/shares": [
                quarter("2025-10-01", "2025-12-31", 1.0),
                quarter("2026-01-01", "2026-03-31", 1.0),
                quarter("2026-04-01", "2026-06-30", 1.0),
                quarter("2026-07-01", "2026-09-30", 1.0)
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let ttm = trailing_twelve_months(&facts, as_of).expect("four quarters");
    assert_eq!(ttm.revenue, Some(40.0));
    assert_eq!(ttm.eps, Some(4.0));
    assert_eq!(
        ttm.period_end,
        NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
    );

    // Three quarters is not a year; the caller falls back to the fiscal year.
    let short = serde_json::json!({
        "us-gaap": {"Revenues": {"units": {"USD": [
            quarter("2026-01-01", "2026-03-31", 10.0),
            quarter("2026-04-01", "2026-06-30", 10.0),
            quarter("2026-07-01", "2026-09-30", 10.0)
        ]}}}
    });
    assert!(trailing_twelve_months(&short, as_of).is_none());
}

#[test]
fn a_stale_ifrs_total_does_not_beat_a_current_us_gaap_balance() {
    // An issuer that once filed IFRS keeps old 20-F facts in its file. The
    // current 10-Q balance is newer, so its debt is the one to report.
    let facts = serde_json::json!({
        "us-gaap": {
            "LongTermDebtNoncurrent": {"units": {"USD": [
                {"end":"2026-09-30","val":8947000000.0,"form":"10-Q","filed":"2026-11-05"}
            ]}},
            "LongTermDebtCurrent": {"units": {"USD": [
                {"end":"2026-09-30","val":950000000.0,"form":"10-Q","filed":"2026-11-05"}
            ]}}
        },
        "ifrs-full": {
            "Borrowings": {"units": {"USD": [
                {"end":"2023-06-30","val":1448000.0,"form":"20-F","filed":"2023-09-13"}
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let balance = balance_sheet(&facts, as_of).expect("a balance sheet");
    assert_eq!(balance.debt, Some(9_897_000_000.0));
}

#[test]
fn a_missing_fourth_quarter_comes_from_the_annual_total() {
    // Three 10-Q quarters and one 10-K total: the fourth quarter is the
    // remainder, so the sum is still a real trailing twelve months.
    let quarter = |start: &str, end: &str, value: f64| serde_json::json!({"start": start, "end": end, "val": value, "form": "10-Q", "filed": end});
    let facts = serde_json::json!({
        "us-gaap": {
            "Revenues": {"units": {"USD": [
                quarter("2024-11-01", "2025-01-31", 10.0),
                quarter("2025-02-01", "2025-04-30", 10.0),
                quarter("2025-05-01", "2025-07-31", 10.0),
                {"start":"2024-11-01","end":"2025-10-31","val":42.0,"form":"10-K","filed":"2025-12-01"},
                quarter("2025-11-01", "2026-01-31", 12.0),
                quarter("2026-02-01", "2026-04-30", 12.0),
                quarter("2026-05-01", "2026-07-31", 12.0)
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let trailing = trailing_revenue(&facts, as_of);
    // The fiscal fourth quarter is 42 - 30 = 12, ending with the annual total.
    let (end, total) = last_four(&trailing).expect("four consecutive quarters");
    assert_eq!(end, NaiveDate::from_ymd_opt(2026, 7, 31).unwrap());
    assert!((total - 48.0).abs() < 1e-9);
}

#[test]
fn a_foreign_annual_report_is_read_as_a_year() {
    // A 20-F filer states its figures under us-gaap tags; the read must not come
    // back empty just because the form is not a 10-K.
    let facts = serde_json::json!({
        "us-gaap": {
            "Revenues": {"units": {"USD": [
                {"start":"2025-01-01","end":"2025-12-31","val":529.8,"form":"20-F","filed":"2026-04-30"}
            ]}},
            "NetIncomeLoss": {"units": {"USD": [
                {"start":"2025-01-01","end":"2025-12-31","val":82.5,"form":"20-F","filed":"2026-04-30"}
            ]}}
        },
        "ifrs-full": {
            "CashAndCashEquivalents": {"units": {"USD": [
                {"end":"2025-12-31","val":100.0,"form":"20-F","filed":"2026-04-30"}
            ]}}
        }
    });
    let years = annual_series(
        &facts,
        "us-gaap",
        &["Revenues"],
        "USD",
        NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
        true,
    );
    assert_eq!(years.len(), 1);
    assert_eq!(value_at(&years, 2025), Some(529.8));
}

#[test]
fn trailing_eps_falls_back_to_net_income_over_diluted_shares() {
    let quarter = |start: &str, end: &str, value: f64| serde_json::json!({"start": start, "end": end, "val": value, "form": "10-Q", "filed": end});
    let facts = serde_json::json!({
        "us-gaap": {
            "NetIncomeLoss": {"units": {"USD": [
                quarter("2025-10-01", "2025-12-31", 10.0),
                quarter("2026-01-01", "2026-03-31", 10.0),
                quarter("2026-04-01", "2026-06-30", 10.0),
                quarter("2026-07-01", "2026-09-30", 10.0)
            ]}},
            "WeightedAverageNumberOfDilutedSharesOutstanding": {"units": {"shares": [
                {"end":"2026-09-30","val":20.0,"form":"10-Q","filed":"2026-11-01"}
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let (end, eps) = trailing_eps(&facts, as_of).expect("a trailing EPS");
    assert_eq!(end, NaiveDate::from_ymd_opt(2026, 9, 30).unwrap());
    assert!((eps - 2.0).abs() < 1e-9);
}

#[test]
fn a_debt_figure_years_older_than_the_cash_is_not_reported() {
    let facts = serde_json::json!({
        "us-gaap": {
            "CashAndCashEquivalentsAtCarryingValue": {"units": {"USD": [
                {"end":"2026-09-30","val":100.0,"form":"10-Q","filed":"2026-11-01"}
            ]}},
            "LongTermDebtNoncurrent": {"units": {"USD": [
                {"end":"2023-06-30","val":7.0,"form":"10-K","filed":"2023-09-01"}
            ]}}
        }
    });
    let as_of = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let balance = balance_sheet(&facts, as_of).expect("a balance sheet");
    assert_eq!(balance.cash, Some(100.0));
    assert_eq!(balance.debt, None);
}
