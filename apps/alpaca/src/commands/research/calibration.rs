use super::config_error;
use alpa_client::{AlpacaClient, BarsQuery, Error, ResolveOptions};
use alpa_domain::{Adjustment, Bar, Feed, Symbol, Timeframe};
use alpa_research::{
    BenchmarkOutcome, CalibrationReport, ForecastOutcome, RealizedObservation, RunStore,
};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::prelude::ToPrimitive;
use serde::Serialize;
use std::collections::{btree_map::Entry, BTreeMap};

const CLOSE_WINDOW: TimeDelta = TimeDelta::minutes(15);
const DATA_SETTLE: TimeDelta = TimeDelta::minutes(20);
const OUTCOME_SOURCE: &str = "alpaca:iex:raw:1min";

#[derive(Default, Serialize)]
struct Summary {
    #[serde(flatten)]
    report: CalibrationReport,
    pending: usize,
    missing: usize,
    failed: usize,
}

pub(super) async fn run(
    options: &ResolveOptions,
    store: &RunStore,
    json: bool,
) -> Result<(), Error> {
    let forecasts = store.forecasts().map_err(config_error)?;
    if forecasts.is_empty() && !json {
        println!("No forecast records found. Run research first; v2 reports write forecast.json.");
        return Ok(());
    }
    let now = Utc::now();
    let mut client = None;
    let mut closes = BTreeMap::new();
    let mut observations = Vec::new();
    let mut summary = Summary::default();
    for forecast in forecasts {
        let Some(close) = forecast.matures_at() else {
            eprintln!("invalid horizon for forecast {}", forecast.run_id);
            summary.failed += 1;
            continue;
        };
        if close + DATA_SETTLE > now {
            summary.pending += 1;
            continue;
        }
        let outcome = match store.forecast_outcome(&forecast) {
            Ok(Some(outcome)) => Ok(Some(outcome)),
            Ok(None) => {
                let client = match &client {
                    Some(client) => client,
                    None => client.insert(super::super::client(options).await?),
                };
                let cached = cached_close(&mut closes, client, &forecast.symbol, close).await;
                match cached {
                    Ok(Some(mut outcome)) => {
                        if let Some(at) = forecast.as_of.filter(|at| *at < close) {
                            outcome.benchmark =
                                fetch_benchmark(&mut closes, client, at, close).await;
                        }
                        store
                            .save_forecast_outcome(&forecast, &outcome)
                            .map(Some)
                            .map_err(|error| error.to_string())
                    }
                    Ok(None) => Ok(None),
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(error.to_string()),
        };
        match outcome {
            Ok(Some(outcome)) if valid_outcome(&outcome, close) => {
                observations.push(RealizedObservation {
                    forecast,
                    realized_price: outcome.price,
                    realized_at: outcome.session_close,
                    benchmark_return: outcome
                        .benchmark
                        .as_ref()
                        .and_then(BenchmarkOutcome::price_return),
                });
            }
            Ok(Some(_)) => {
                eprintln!("invalid stored outcome for forecast {}", forecast.run_id);
                summary.failed += 1;
            }
            Ok(None) => summary.missing += 1,
            Err(error) => {
                eprintln!("{} close at {close} unavailable: {error}", forecast.symbol);
                summary.failed += 1;
            }
        }
    }
    summary.report = alpa_research::calibrate(&observations);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).map_err(config_error)?
        );
    } else {
        println!(
            "Calibration · {} recorded · {} pending · {} missing close(s) · {} failure(s)",
            summary.report.observations, summary.pending, summary.missing, summary.failed,
        );
        print_report(&summary.report);
    }
    Ok(())
}

type CloseCache = BTreeMap<(String, DateTime<Utc>), Result<Option<ForecastOutcome>, String>>;

async fn cached_close(
    cache: &mut CloseCache,
    client: &AlpacaClient,
    symbol: &str,
    at: DateTime<Utc>,
) -> Result<Option<ForecastOutcome>, String> {
    match cache.entry((symbol.to_string(), at)) {
        Entry::Occupied(entry) => entry.get().clone(),
        Entry::Vacant(entry) => entry
            .insert(
                fetch_close(client, symbol, at)
                    .await
                    .map_err(|error| error.to_string()),
            )
            .clone(),
    }
}

async fn fetch_benchmark(
    cache: &mut CloseCache,
    client: &AlpacaClient,
    quote_at: DateTime<Utc>,
    target_close: DateTime<Utc>,
) -> Option<BenchmarkOutcome> {
    // Use the last fully elapsed minute before the reference quote, never a
    // later price. Seconds are dropped to make it an exclusive bar boundary.
    let quote_minute = DateTime::from_timestamp(quote_at.timestamp().div_euclid(60) * 60, 0)?;
    let start = cached_close(cache, client, "SPY", quote_minute)
        .await
        .ok()??;
    let end = cached_close(cache, client, "SPY", target_close)
        .await
        .ok()??;
    Some(BenchmarkOutcome {
        symbol: "SPY".to_string(),
        start_bar_at: start.bar_at,
        end_bar_at: end.bar_at,
        start_price: start.price,
        end_price: end.price,
    })
}

async fn fetch_close(
    client: &AlpacaClient,
    symbol: &str,
    close: DateTime<Utc>,
) -> Result<Option<ForecastOutcome>, Error> {
    let query = BarsQuery {
        timeframe: Timeframe::Min1,
        limit: 16,
        feed: Feed::Iex,
        adjustment: Adjustment::Raw,
        start: Some(close - CLOSE_WINDOW),
        end: Some(close),
    };
    let bars = client.bars(&Symbol::new(symbol), &query).await?;
    Ok(outcome_from_bars(&bars, close))
}

fn outcome_from_bars(bars: &[Bar], close: DateTime<Utc>) -> Option<ForecastOutcome> {
    let bar = bars
        .iter()
        .filter(|bar| in_close_window(bar.time, close))
        .max_by_key(|bar| bar.time)?;
    let outcome = ForecastOutcome {
        session_close: close,
        bar_at: bar.time,
        price: bar.close.to_f64()?,
        source: OUTCOME_SOURCE.to_string(),
        benchmark: None,
    };
    valid_outcome(&outcome, close).then_some(outcome)
}

fn in_close_window(bar_at: DateTime<Utc>, close: DateTime<Utc>) -> bool {
    bar_at >= close - CLOSE_WINDOW && bar_at < close
}

fn valid_outcome(outcome: &ForecastOutcome, close: DateTime<Utc>) -> bool {
    outcome.session_close == close
        && in_close_window(outcome.bar_at, close)
        && outcome.price.is_finite()
        && outcome.price > 0.0
        && !outcome.source.is_empty()
}

fn print_report(report: &CalibrationReport) {
    print_optional(
        "Direction accuracy",
        report
            .direction_accuracy
            .map(|value| format!("{:.1}%", value * 100.0)),
    );
    print_optional(
        "Brier score",
        report.brier_score.map(|value| format!("{value:.3}")),
    );
    print_optional(
        "Scenario range coverage",
        report
            .interval_coverage
            .map(|value| format!("{:.1}%", value * 100.0)),
    );
    print_optional(
        "Mean interval score",
        report
            .mean_interval_score
            .map(|value| format!("{value:.4}")),
    );
    print_optional(
        "Mean absolute return error",
        report
            .mean_absolute_return_error
            .map(|value| format!("{:.2}%", value * 100.0)),
    );
    print_optional(
        "Rank IC",
        report.rank_ic.map(|value| format!("{value:+.3}")),
    );
    if !report.by_horizon.is_empty() {
        println!("\nBy horizon");
        for bucket in &report.by_horizon {
            println!(
                "  {:<14} n={:<3} direction {} · Brier {} · coverage {}",
                bucket.label,
                bucket.observations,
                bucket
                    .direction_accuracy
                    .map(|value| format!("{:.0}%", value * 100.0))
                    .unwrap_or_else(|| "—".to_string()),
                bucket
                    .brier_score
                    .map(|value| format!("{value:.3}"))
                    .unwrap_or_else(|| "—".to_string()),
                bucket
                    .interval_coverage
                    .map(|value| format!("{:.0}%", value * 100.0))
                    .unwrap_or_else(|| "—".to_string()),
            );
        }
    }
    if !report.by_policy.is_empty() {
        println!(
            "\nBy exact horizon and model policy · {} repeated runs excluded",
            report.duplicate_runs
        );
        for group in &report.by_policy {
            println!("  {} days · {} / {} · n={} · model error {:.2}% vs no-change {:.2}% · SPY matches {}",
                group.horizon_trading_days, group.scoring_version, group.price_model_version, group.observations,
                group.mean_absolute_return_error * 100.0, group.no_change_mean_absolute_return_error * 100.0, group.benchmark_observations);
            if let Some(rank_ic) = group.benchmark_relative_rank_ic {
                println!(
                    "    SPY-relative rank IC {rank_ic:+.3} · {} cohorts",
                    group.benchmark_rank_cohorts
                );
            }
        }
    }
    for note in &report.notes {
        println!("- {note}");
    }
}

fn print_optional(label: &str, value: Option<String>) {
    println!("{label:<28} {}", value.unwrap_or_else(|| "—".to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    #[test]
    fn uses_only_the_last_regular_bar_in_the_target_session() {
        let close: DateTime<Utc> = "2026-11-27T18:00:00Z".parse().unwrap();
        let bar = |minutes: i64, price: i64| Bar {
            time: close + TimeDelta::minutes(minutes),
            open: Decimal::from(price),
            high: Decimal::from(price),
            low: Decimal::from(price),
            close: Decimal::from(price),
            volume: 1,
            trade_count: None,
            vwap: None,
        };
        let bars = [bar(-1, 101), bar(-4, 99), bar(0, 110), bar(24 * 60, 120)];
        let outcome = outcome_from_bars(&bars, close).unwrap();
        assert_eq!(outcome.price, 101.0);
        assert_eq!(outcome.bar_at, close - TimeDelta::minutes(1));
        assert!(outcome_from_bars(&bars[2..], close).is_none());
    }
}
