use crate::research::{configure, ResearchMode};
use alpa_client::{Error, ResolveOptions};
use alpa_research::{
    PrunePolicy, PruneReport, ResearchEventSink, ResearchReport, ResearchRequest, RunStore,
    RunSummary,
};
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

pub struct ResearchCliRequest {
    pub symbol: Option<String>,
    pub mode: ResearchMode,
    pub model: Option<String>,
    pub horizon_days: u32,
    pub max_minutes: u64,
    pub list: bool,
    pub web_search: bool,
    pub repair_latest: bool,
    pub prune: bool,
    pub keep: usize,
    pub days: u64,
    pub dry_run: bool,
}

pub async fn research(
    options: &ResolveOptions,
    request: ResearchCliRequest,
    json: bool,
) -> Result<(), Error> {
    let store = RunStore::discover().map_err(config_error)?;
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
    eprintln!("mode: {}", request.mode.label());
    let configured = configure(options, request.mode, request.model, store.clone())?;
    for notice in &configured.notices {
        eprintln!("notice: {notice}");
    }
    let mut research_request = ResearchRequest::new(&symbol, configured.model);
    research_request.horizon_days = request.horizon_days;
    research_request.web_search = request.web_search || request.mode == ResearchMode::Fixture;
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
        "Score: {} · confidence {:.0}% · coverage {:.0}%",
        report
            .score
            .map(|score| score.to_string())
            .unwrap_or_else(|| "—".to_string()),
        report.confidence * 100.0,
        report.coverage * 100.0
    );
    if let Some(reason) = report.status_reason() {
        println!("\nStatus: {}", report.status.label());
        println!("{reason}");
    }
    println!("\n{}", report.summary);
    if let Some(model) = &report.price_model {
        match model {
            alpa_research::PriceModel::Available(target) => {
                println!("\nPrice model · {}", target.version);
                println!(
                    "Current {:.2} · target {:.2} ({:+.1}%) · range {:.2}–{:.2} · {} days",
                    target.current_price,
                    target.target,
                    target.expected_return * 100.0,
                    target.low,
                    target.high,
                    target.horizon_days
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
