use crate::research::configure;
use alpa_client::{Error, ResolveOptions};
use alpa_research::{
    PrunePolicy, PruneReport, ResearchEventSink, ResearchReport, ResearchRequest, RunStore,
    RunSummary,
};
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

pub struct ResearchCliRequest {
    pub symbol: Option<String>,
    pub model: Option<String>,
    pub horizon_days: u32,
    pub horizon_trading_days: Option<u32>,
    pub max_minutes: u64,
    pub list: bool,
    pub web_search: bool,
    pub repair_latest: bool,
    pub prune: bool,
    pub keep: usize,
    pub days: u64,
    pub dry_run: bool,
    pub calibrate: bool,
}

pub async fn research(
    options: &ResolveOptions,
    request: ResearchCliRequest,
    json: bool,
) -> Result<(), Error> {
    let store = RunStore::discover().map_err(config_error)?;
    if request.calibrate {
        return calibrate_forecasts(options, &store, json).await;
    }
    if request.repair_latest {
        let symbol = request
            .symbol
            .clone()
            .ok_or_else(|| Error::Config("a symbol is required for --repair-latest".to_string()))?;
        let runs = store.list_runs(&symbol).map_err(config_error)?;
        let newest = runs
            .first()
            .ok_or_else(|| Error::Config(format!("no saved research runs for {symbol}")))?;
        let mut record = store
            .load_run(&symbol, &newest.run_id)
            .map_err(config_error)?;
        let repaired = record
            .report
            .as_mut()
            .is_some_and(|report| report.repair_thesis_from_output());
        if !repaired {
            return Err(Error::Config(
                "the newest run has no incomplete narrative that can be repaired from saved output"
                    .to_string(),
            ));
        }
        store.save_report(&record).map_err(config_error)?;
        store.save_snapshot(&record).map_err(config_error)?;
        if let Some(report) = &record.report {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(report).map_err(config_error)?
                );
            } else {
                print_report(report, store.root());
            }
        }
        return Ok(());
    }
    if request.prune {
        let report = store
            .prune(
                PrunePolicy {
                    keep_per_symbol: request.keep,
                    max_age_days: request.days,
                },
                &[],
                request.dry_run,
                request.symbol.as_deref(),
            )
            .map_err(config_error)?;
        print_prune(&report, json)?;
        return Ok(());
    }
    let symbol = request
        .symbol
        .clone()
        .ok_or_else(|| Error::Config("a symbol is required unless --prune is set".to_string()))?;
    if request.list {
        let runs = store.list_runs(&symbol).map_err(config_error)?;
        print_runs(&runs, json)?;
        return Ok(());
    }
    let configured = configure(options, request.model, store.clone())?;
    for notice in &configured.notices {
        eprintln!("notice: {notice}");
    }
    let mut research_request = ResearchRequest::new(&symbol, configured.model);
    research_request.horizon_days = request.horizon_days;
    research_request.horizon_trading_days = request.horizon_trading_days;
    research_request.web_search = request.web_search;
    research_request.max_duration = Duration::from_secs(request.max_minutes.saturating_mul(60));
    let emit: ResearchEventSink = Arc::new(move |event| {
        if !json {
            eprintln!("[{:02}] {}", event.sequence, event.message);
        }
    });
    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let service = configured.service;
    let mut task =
        tokio::spawn(async move { service.run(research_request, task_cancel, emit).await });
    let record = tokio::select! {
        result = &mut task => result.map_err(join_error)?,
        signal = tokio::signal::ctrl_c() => {
            signal.map_err(|error| Error::Stream(format!("could not listen for Ctrl-C: {error}")))?;
            cancel.cancel();
            task.await.map_err(join_error)?
        }
    }
    .map_err(config_error)?;
    let report = record
        .report
        .ok_or_else(|| Error::Stream("research ended without saving a report".to_string()))?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(config_error)?
        );
    } else {
        print_report(&report, store.root());
    }
    Ok(())
}

async fn calibrate_forecasts(
    options: &ResolveOptions,
    store: &RunStore,
    json: bool,
) -> Result<(), Error> {
    let forecasts = store.forecasts().map_err(config_error)?;
    if forecasts.is_empty() {
        println!("No forecast records found. Run research first; v2 reports write forecast.json.");
        return Ok(());
    }
    let key = crate::fundamentals::load_key(options)?.ok_or_else(|| {
        Error::Config(
            "Finnhub API key is not set; add it in Settings or set FINNHUB_API_KEY".to_string(),
        )
    })?;
    let service = alpa_finnhub::Service::discover(key).map_err(config_error)?;
    let now = chrono::Utc::now();
    let mut quotes = std::collections::BTreeMap::new();
    let mut observations = Vec::new();
    let mut pending = 0;
    let mut failed = 0;
    for forecast in forecasts {
        if forecast.matures_at() > now {
            pending += 1;
            continue;
        }
        let price = if let Some(price) = quotes.get(&forecast.symbol) {
            *price
        } else {
            match service.quote(&forecast.symbol).await {
                Ok(quote) => {
                    quotes.insert(forecast.symbol.clone(), quote.price);
                    quote.price
                }
                Err(error) => {
                    failed += 1;
                    eprintln!("quote unavailable for {}: {error}", forecast.symbol);
                    continue;
                }
            }
        };
        observations.push(alpa_research::RealizedObservation {
            forecast,
            realized_price: price,
            realized_at: now,
        });
    }
    let report = alpa_research::calibrate(&observations);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(config_error)?
        );
        return Ok(());
    }
    println!(
        "Calibration · {} matured · {} pending · {} quote failure(s)",
        observations.len(),
        pending,
        failed
    );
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
        "80% interval coverage",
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
    for note in &report.notes {
        println!("- {note}");
    }
    Ok(())
}

fn print_optional(label: &str, value: Option<String>) {
    println!("{label:<28} {}", value.unwrap_or_else(|| "—".to_string()));
}

fn print_prune(report: &PruneReport, json: bool) -> Result<(), Error> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(report).map_err(config_error)?
        );
        return Ok(());
    }
    let action = if report.dry_run {
        "Would remove"
    } else {
        "Removed"
    };
    println!(
        "{action} {} run(s) from {} symbol(s), {} · {} kept",
        report.removed_runs,
        report.symbols,
        human_size(report.removed_bytes),
        report.kept_runs
    );
    Ok(())
}

fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}

fn print_runs(runs: &[RunSummary], json: bool) -> Result<(), Error> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(runs).map_err(config_error)?
        );
        return Ok(());
    }
    if runs.is_empty() {
        println!("No saved research runs for this symbol.");
        return Ok(());
    }
    for run in runs {
        println!(
            "{}  {}  {}  {}  {}",
            run.created_at.format("%Y-%m-%d %H:%M UTC"),
            run.run_id,
            run.status.label(),
            run.score
                .map(|score| score.to_string())
                .unwrap_or_else(|| "—".to_string()),
            run.rating.label()
        );
    }
    Ok(())
}

fn print_report(report: &ResearchReport, store_root: &std::path::Path) {
    println!(
        "Research {} · {} · {}",
        report.symbol,
        report.status.label(),
        report.rating.label()
    );
    println!("Run ID: {}", report.run_id);
    println!(
        "Score: {} · confidence {:.0}% · coverage {:.0}% · {} trading days",
        report
            .score
            .map(|score| score.to_string())
            .unwrap_or_else(|| "—".to_string()),
        report.confidence * 100.0,
        report.coverage * 100.0,
        report.horizon_trading_days()
    );
    if !report.pillars.is_empty() {
        println!("\nPillars (z · weight · contribution)");
        for pillar in &report.pillars {
            println!(
                "  {:<18} {:>6} · {:>5.1}% · {:>+6.2} · confidence {:>3.0}%",
                pillar.label,
                pillar
                    .z
                    .map(|z| format!("{z:+.2}"))
                    .unwrap_or_else(|| "—".to_string()),
                pillar.weight * 100.0,
                pillar.contribution,
                pillar.confidence * 100.0
            );
        }
    }
    println!("Rating basis: {}", report.rating_source.label());
    if let Some(reason) = report.status_reason() {
        println!("\nStatus: {}", report.status.label());
        println!("{reason}");
    }
    if let Some(model) = &report.fair_value {
        match model {
            alpa_research::FairValueModel::Available(value) => {
                println!("\nFair value · {}", value.version);
                println!(
                    "Base {:.2} · range {:.2}–{:.2} · current {:.2} · expected {:+.1}% · confidence {:.0}%",
                    value.base,
                    value.low,
                    value.high,
                    value.current_price,
                    value.expected_return * 100.0,
                    value.confidence * 100.0
                );
                println!(
                    "WACC {:.1}% · cost of equity {:.1}% · terminal growth {:.1}% · regime {}",
                    value.wacc.unwrap_or(0.0) * 100.0,
                    value.cost_of_equity.unwrap_or(0.0) * 100.0,
                    value.terminal_growth.unwrap_or(0.0) * 100.0,
                    value.macro_snapshot.regime.label()
                );
                for model in &value.models {
                    println!(
                        "  {:<24} {:>10.2} · weight {:.0}%",
                        model.name,
                        model.value,
                        model.weight * 100.0
                    );
                }
                for warning in &value.warnings {
                    println!("- {warning}");
                }
            }
            alpa_research::FairValueModel::Unavailable(value) => {
                println!("\nFair value unavailable");
                for reason in &value.reasons {
                    println!("- {reason}");
                }
            }
        }
    }
    if let Some(review) = &report.debate {
        println!(
            "\nRed-team review · {} · confidence {:.0}%",
            review.verdict.label(),
            review.confidence * 100.0
        );
        for (label, values) in [
            ("Bull points", &review.bull_points),
            ("Bear points", &review.bear_points),
            ("Unsupported claims", &review.unsupported_claims),
            ("Missing evidence", &review.missing_evidence),
        ] {
            if values.is_empty() {
                continue;
            }
            println!("{label}:");
            for value in values {
                println!("- {value}");
            }
        }
    }
    println!("\n{}", report.summary);
    if let Some(model) = &report.price_model {
        match model {
            alpa_research::PriceModel::Available(target) => {
                println!("\nPrice model · {}", target.version);
                println!(
                    "Current {:.2} · target {:.2} ({:+.1}%) · range {:.2}–{:.2} · {} trading days",
                    target.current_price,
                    target.target,
                    target.expected_return * 100.0,
                    target.low,
                    target.high,
                    target.horizon_trading_days.unwrap_or(target.horizon_days)
                );
                println!("{}", target.method);
                for warning in &target.warnings {
                    println!("- {warning}");
                }
            }
            alpa_research::PriceModel::Unavailable(model) => {
                println!("\nPrice model unavailable");
                for reason in &model.reasons {
                    println!("- {reason}");
                }
            }
        }
    }
    if !report.bull_case.is_empty() {
        println!("\nBull case\n{}", report.bull_case);
    }
    if !report.bear_case.is_empty() {
        println!("\nBear case\n{}", report.bear_case);
    }
    if !report.catalysts.is_empty() {
        println!("\nCatalysts\n{}", report.catalysts.join("\n"));
    }
    if !report.risks.is_empty() {
        println!("\nRisks\n{}", report.risks.join("\n"));
    }
    if !report.warnings.is_empty() {
        println!("\nWarnings");
        for warning in &report.warnings {
            println!("- {warning}");
        }
    }
    println!(
        "\nSaved to {}",
        store_root
            .join(&report.symbol)
            .join(&report.run_id)
            .display()
    );
}

fn config_error(error: impl std::fmt::Display) -> Error {
    Error::Config(error.to_string())
}

fn join_error(error: tokio::task::JoinError) -> Error {
    Error::Stream(format!("research worker failed: {error}"))
}
