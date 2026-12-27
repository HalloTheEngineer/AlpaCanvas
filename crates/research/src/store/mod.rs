use crate::{
    symbol_is_valid, ForecastOutcome, ForecastRecord, MarketSnapshot, ResearchError, ResearchEvent,
    ResearchReport, Result, RunContext, RunRecord, RunSummary,
};
use alpa_llm::Message;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

/// A symbol with its saved-run count, newest activity first.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SymbolActivity {
    pub symbol: String,
    pub runs: usize,
}

/// Saved-run disk usage.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StorageStats {
    pub symbols: usize,
    pub runs: usize,
    pub bytes: u64,
}

/// Retention limits. Zero disables that dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrunePolicy {
    pub keep_per_symbol: usize,
    pub max_age_days: u64,
}

impl Default for PrunePolicy {
    fn default() -> Self {
        Self {
            keep_per_symbol: 100,
            max_age_days: 365,
        }
    }
}

/// Outcome of a prune or dry run.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PruneReport {
    pub dry_run: bool,
    pub symbols: usize,
    pub removed_runs: usize,
    pub removed_bytes: u64,
    pub kept_runs: usize,
}

struct RunDir {
    run_id: String,
    created_at: DateTime<Utc>,
    bytes: u64,
}

fn directory_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            total += directory_size(&entry.path());
        } else {
            total += metadata.len();
        }
    }
    total
}

/// Local-only run persistence. Events are append-only; other files are
/// atomically replaced snapshots. Nothing is uploaded or automatically resumed.
#[derive(Clone, Debug)]
pub struct RunStore {
    root: PathBuf,
    write_lock: Arc<Mutex<()>>,
}

impl RunStore {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        create_private_dir(&root)?;
        Ok(Self {
            root,
            write_lock: Arc::new(Mutex::new(())),
        })
    }

    pub fn discover() -> Result<Self> {
        let root = std::env::var_os("ALPA_RESEARCH_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::data_dir().map(|path| path.join("alpa").join("research")))
            .ok_or_else(|| {
                ResearchError::Store("could not locate the local data directory".to_string())
            })?;
        Self::new(root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn new_run_id(now: DateTime<Utc>) -> Result<String> {
        Ok(format!(
            "{}-{}",
            now.format("%Y%m%dT%H%M%S%3fZ"),
            random_hex(8)?
        ))
    }

    pub fn create_run(&self, context: &RunContext, history: &[Message]) -> Result<RunRecord> {
        validate_symbol(&context.symbol)?;
        validate_run_id(&context.run_id)?;
        let _guard = self.lock();
        let symbol_dir = self.symbol_dir(&context.symbol);
        create_private_dir(&symbol_dir)?;
        let run_dir = symbol_dir.join(&context.run_id);
        fs::create_dir(&run_dir).map_err(|error| {
            ResearchError::Store(format!("could not create {}: {error}", run_dir.display()))
        })?;
        set_private_dir(&run_dir)?;
        let mut record = RunRecord::new(context.clone());
        record.history = history.to_vec();
        atomic_write(&run_dir.join("context.json"), &pretty(context)?)?;
        atomic_write(&run_dir.join("history.json"), &pretty(&history)?)?;
        atomic_write(&run_dir.join("market.json"), &pretty(&record.market)?)?;
        create_private_file(&run_dir.join("events.jsonl"))?;
        self.save_snapshot_unlocked(&record)?;
        Ok(record)
    }

    pub fn append_event(&self, symbol: &str, event: &ResearchEvent) -> Result<()> {
        validate_symbol(symbol)?;
        validate_run_id(&event.run_id)?;
        let _guard = self.lock();
        let path = self.run_dir(symbol, &event.run_id)?.join("events.jsonl");
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| store_io(&path, error))?;
        set_private_file(&path)?;
        serde_json::to_writer(&mut file, event).map_err(|error| {
            ResearchError::Store(format!(
                "could not encode event {}: {error}",
                event.sequence
            ))
        })?;
        file.write_all(b"\n")
            .and_then(|()| file.sync_data())
            .map_err(|error| store_io(&path, error))
    }

    pub fn save_history(&self, symbol: &str, run_id: &str, history: &[Message]) -> Result<()> {
        let _guard = self.lock();
        let path = self.run_dir(symbol, run_id)?.join("history.json");
        atomic_write(&path, &pretty(&history)?)
    }

    pub fn save_market(&self, symbol: &str, run_id: &str, market: &MarketSnapshot) -> Result<()> {
        let _guard = self.lock();
        let path = self.run_dir(symbol, run_id)?.join("market.json");
        atomic_write(&path, &pretty(market)?)
    }

    pub(crate) fn save_valuation_inputs(
        &self,
        context: &RunContext,
        annual: Option<&alpa_sec::AnnualFundamentals>,
        macro_data: Option<&alpa_fred::MacroData>,
    ) -> Result<()> {
        let _guard = self.lock();
        let path = self
            .run_dir(&context.symbol, &context.run_id)?
            .join("valuation-inputs.json");
        atomic_write(
            &path,
            &pretty(&serde_json::json!({"sec_annual": annual, "fred": macro_data}))?,
        )
    }

    pub fn save_snapshot(&self, record: &RunRecord) -> Result<()> {
        let _guard = self.lock();
        self.save_snapshot_unlocked(record)
    }

    pub fn save_report(&self, record: &RunRecord) -> Result<()> {
        let report = record.report.as_ref().ok_or_else(|| {
            ResearchError::Store("cannot save a run without a report".to_string())
        })?;
        // The saved file follows the same basis rule as the GUI, so a raw
        // percentage for an unconfirmed basis never reaches disk.
        let mut report = report.clone();
        report.sanitize_earnings();
        let _guard = self.lock();
        let run_dir = self.run_dir(&record.context.symbol, &record.context.run_id)?;
        atomic_write(&run_dir.join("report.json"), &pretty(&report)?)?;
        self.save_snapshot_unlocked(record)
    }

    /// Persist the prospective forecast record for calibration.
    pub fn save_forecast(&self, forecast: &ForecastRecord) -> Result<()> {
        let _guard = self.lock();
        let run_dir = self.run_dir(&forecast.symbol, &forecast.run_id)?;
        atomic_write(&run_dir.join("forecast.json"), &pretty(forecast)?)
    }

    pub fn forecast_outcome(&self, forecast: &ForecastRecord) -> Result<Option<ForecastOutcome>> {
        let path = self
            .run_dir(&forecast.symbol, &forecast.run_id)?
            .join("outcome.json");
        match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|error| ResearchError::Store(format!("{}: {error}", path.display()))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(store_io(&path, error)),
        }
    }

    /// Publish once and return the stored outcome, even if another process won the race.
    pub fn save_forecast_outcome(
        &self,
        forecast: &ForecastRecord,
        outcome: &ForecastOutcome,
    ) -> Result<ForecastOutcome> {
        let run_dir = self.run_dir(&forecast.symbol, &forecast.run_id)?;
        let path = run_dir.join("outcome.json");
        atomic_write_with(
            &path,
            &pretty(outcome)?,
            |temporary, path| match fs::hard_link(temporary, path) {
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
                result => result,
            },
        )?;
        self.forecast_outcome(forecast)?.ok_or_else(|| {
            ResearchError::Store(format!("forecast outcome missing at {}", path.display()))
        })
    }

    /// Read every saved forecast. Malformed sidecars are skipped so one old
    /// run cannot break calibration.
    pub fn forecasts(&self) -> Result<Vec<ForecastRecord>> {
        let mut forecasts = Vec::new();
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(_) => return Ok(forecasts),
        };
        for symbol_entry in entries.flatten() {
            if !symbol_entry
                .file_type()
                .map(|kind| kind.is_dir())
                .unwrap_or(false)
            {
                continue;
            }
            let runs = match fs::read_dir(symbol_entry.path()) {
                Ok(runs) => runs,
                Err(_) => continue,
            };
            for run_entry in runs.flatten() {
                if !run_entry
                    .file_type()
                    .map(|kind| kind.is_dir())
                    .unwrap_or(false)
                {
                    continue;
                }
                let path = run_entry.path().join("forecast.json");
                if let Ok(text) = fs::read_to_string(&path) {
                    if let Ok(forecast) = serde_json::from_str::<ForecastRecord>(&text) {
                        forecasts.push(forecast);
                    }
                }
            }
        }
        forecasts.sort_by_key(|forecast| std::cmp::Reverse(forecast.created_at));
        Ok(forecasts)
    }

    pub fn list_runs(&self, symbol: &str) -> Result<Vec<RunSummary>> {
        validate_symbol(symbol)?;
        let _guard = self.lock();
        let symbol_dir = self.symbol_dir(symbol);
        if !symbol_dir.exists() {
            return Ok(Vec::new());
        }
        let mut runs = Vec::new();
        for entry in fs::read_dir(&symbol_dir).map_err(|error| store_io(&symbol_dir, error))? {
            let entry = entry.map_err(|error| store_io(&symbol_dir, error))?;
            if !entry
                .file_type()
                .map_err(|error| store_io(&entry.path(), error))?
                .is_dir()
            {
                continue;
            }
            let run_id = entry.file_name().to_string_lossy().to_string();
            validate_run_id(&run_id)?;
            let run_dir = entry.path();
            let context: RunContext = read_json(&run_dir.join("context.json"))?;
            let report_path = run_dir.join("report.json");
            let report: Option<ResearchReport> = if report_path.exists() {
                Some(read_json(&report_path)?)
            } else {
                None
            };
            let record = RunRecord {
                context,
                events: Vec::new(),
                history: Vec::new(),
                market: MarketSnapshot::default(),
                report,
            };
            runs.push(record.summary());
        }
        runs.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.run_id.cmp(&left.run_id))
        });
        Ok(runs)
    }

    /// Symbols with saved runs, most recently written first.
    pub fn recent_symbols(&self, limit: usize) -> Result<Vec<String>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(&self.root).map_err(|error| store_io(&self.root, error))?;
        let mut symbols: Vec<(std::time::SystemTime, String)> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| store_io(&self.root, error))?;
            if !entry
                .file_type()
                .map_err(|error| store_io(&entry.path(), error))?
                .is_dir()
            {
                continue;
            }
            let symbol = entry.file_name().to_string_lossy().to_string();
            if !symbol_is_valid(&symbol) {
                continue;
            }
            let newest = fs::read_dir(entry.path())
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|run| run.metadata().ok()?.modified().ok())
                .max();
            if let Some(time) = newest {
                symbols.push((time, symbol));
            }
        }
        symbols.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        Ok(symbols
            .into_iter()
            .take(limit)
            .map(|(_, symbol)| symbol)
            .collect())
    }

    /// Symbols with saved runs, newest activity first, plus their run counts.
    ///
    /// Used for the quick-pick chips; symbols without runs are omitted.
    pub fn symbol_activity(&self, limit: usize) -> Result<Vec<SymbolActivity>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut activity: Vec<(DateTime<Utc>, SymbolActivity)> = self
            .scan_runs(None)?
            .into_iter()
            .filter(|(_, runs)| !runs.is_empty())
            .map(|(symbol, runs)| {
                let newest = runs
                    .iter()
                    .map(|run| run.created_at)
                    .max()
                    .unwrap_or_else(Utc::now);
                (
                    newest,
                    SymbolActivity {
                        symbol,
                        runs: runs.len(),
                    },
                )
            })
            .collect();
        activity.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.symbol.cmp(&right.1.symbol))
        });
        Ok(activity
            .into_iter()
            .take(limit)
            .map(|(_, activity)| activity)
            .collect())
    }

    /// Newest saved runs across every symbol, for the recent-runs shortcut.
    pub fn recent_runs(&self, limit: usize) -> Result<Vec<RunSummary>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut runs = Vec::new();
        for (symbol, _) in self.scan_runs(None)? {
            runs.extend(self.list_runs(&symbol)?);
        }
        runs.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.run_id.cmp(&left.run_id))
        });
        runs.truncate(limit);
        Ok(runs)
    }

    /// Run count, symbol count, and on-disk bytes for saved runs.
    pub fn storage_stats(&self) -> Result<StorageStats> {
        let _guard = self.lock();
        let mut stats = StorageStats::default();
        for (_, runs) in self.scan_runs(None)? {
            stats.symbols += 1;
            stats.runs += runs.len();
            stats.bytes += runs.iter().map(|run| run.bytes).sum::<u64>();
        }
        Ok(stats)
    }

    /// Remove runs older than `max_age_days` or beyond `keep_per_symbol`,
    /// protecting explicitly supplied run IDs. A policy value of zero disables
    /// that dimension. Symlinked directories and malformed entries are ignored.
    pub fn prune(
        &self,
        policy: PrunePolicy,
        protect: &[String],
        dry_run: bool,
        only: Option<&str>,
    ) -> Result<PruneReport> {
        let _guard = self.lock();
        let cutoff = (policy.max_age_days > 0).then(|| {
            Utc::now()
                - chrono::Duration::days(i64::try_from(policy.max_age_days).unwrap_or(i64::MAX))
        });
        let mut report = PruneReport {
            dry_run,
            ..PruneReport::default()
        };
        for (symbol, mut runs) in self.scan_runs(only)? {
            report.symbols += 1;
            runs.sort_by_key(|run| std::cmp::Reverse(run.created_at));
            for (index, run) in runs.iter().enumerate() {
                let protected = protect.iter().any(|id| id == &run.run_id);
                let too_old = cutoff.is_some_and(|cutoff| run.created_at < cutoff);
                let beyond = policy.keep_per_symbol > 0 && index >= policy.keep_per_symbol;
                if protected || !(too_old || beyond) {
                    report.kept_runs += 1;
                    continue;
                }
                if !dry_run {
                    let run_dir = self.run_dir(&symbol, &run.run_id)?;
                    if run_dir
                        .symlink_metadata()
                        .is_ok_and(|metadata| metadata.file_type().is_dir())
                    {
                        fs::remove_dir_all(&run_dir).map_err(|error| store_io(&run_dir, error))?;
                    }
                }
                report.removed_runs += 1;
                report.removed_bytes += run.bytes;
            }
        }
        Ok(report)
    }

    fn scan_runs(&self, only: Option<&str>) -> Result<Vec<(String, Vec<RunDir>)>> {
        let mut output = Vec::new();
        let entries = fs::read_dir(&self.root).map_err(|error| store_io(&self.root, error))?;
        for entry in entries {
            let entry = entry.map_err(|error| store_io(&self.root, error))?;
            let metadata = fs::symlink_metadata(entry.path())
                .map_err(|error| store_io(&entry.path(), error))?;
            if !metadata.file_type().is_dir() {
                continue;
            }
            let symbol = entry.file_name().to_string_lossy().to_string();
            if !symbol_is_valid(&symbol) || only.is_some_and(|only| only != symbol.as_str()) {
                continue;
            }
            let mut runs = Vec::new();
            let run_entries =
                fs::read_dir(entry.path()).map_err(|error| store_io(&entry.path(), error))?;
            for run in run_entries {
                let run = run.map_err(|error| store_io(&entry.path(), error))?;
                let metadata = fs::symlink_metadata(run.path())
                    .map_err(|error| store_io(&run.path(), error))?;
                if !metadata.file_type().is_dir() {
                    continue;
                }
                let run_id = run.file_name().to_string_lossy().to_string();
                if validate_run_id(&run_id).is_err() {
                    continue;
                }
                let created_at = read_json::<RunContext>(&run.path().join("context.json"))
                    .map(|context| context.created_at)
                    .or_else(|_| {
                        metadata
                            .modified()
                            .map(DateTime::<Utc>::from)
                            .map_err(|error| store_io(&run.path(), error))
                    })?;
                runs.push(RunDir {
                    run_id,
                    created_at,
                    bytes: directory_size(&run.path()),
                });
            }
            output.push((symbol, runs));
        }
        Ok(output)
    }

    pub fn load_run(&self, symbol: &str, run_id: &str) -> Result<RunRecord> {
        validate_symbol(symbol)?;
        validate_run_id(run_id)?;
        let _guard = self.lock();
        let run_dir = self.run_dir(symbol, run_id)?;
        let context: RunContext = read_json(&run_dir.join("context.json"))?;
        let events = read_json_lines(&run_dir.join("events.jsonl"))?;
        let history = read_optional_json(&run_dir.join("history.json"))?.unwrap_or_default();
        let market = read_optional_json(&run_dir.join("market.json"))?
            .unwrap_or_else(|| MarketSnapshot::empty(symbol));
        let mut report: Option<crate::ResearchReport> =
            read_optional_json(&run_dir.join("report.json"))?;
        if let Some(report) = report.as_mut() {
            // A report written before the basis rule can still carry a raw
            // percentage; withholding it here covers every reader.
            report.sanitize_earnings();
            if report.horizon_trading_days.is_none() {
                report.horizon_trading_days = Some(context.horizon_trading_days());
            }
        }
        Ok(RunRecord {
            context,
            events,
            history,
            market,
            report,
        })
    }

    fn save_snapshot_unlocked(&self, record: &RunRecord) -> Result<()> {
        let path = self
            .run_dir(&record.context.symbol, &record.context.run_id)?
            .join("snapshot.json");
        atomic_write(&path, &pretty(record)?)
    }

    fn symbol_dir(&self, symbol: &str) -> PathBuf {
        self.root.join(symbol.trim().to_ascii_uppercase())
    }

    fn run_dir(&self, symbol: &str, run_id: &str) -> Result<PathBuf> {
        validate_symbol(symbol)?;
        validate_run_id(run_id)?;
        Ok(self.symbol_dir(symbol).join(run_id))
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.write_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }
}

fn validate_symbol(symbol: &str) -> Result<()> {
    if symbol_is_valid(symbol) {
        Ok(())
    } else {
        Err(ResearchError::Store("invalid research symbol".to_string()))
    }
}

fn validate_run_id(run_id: &str) -> Result<()> {
    let valid = !run_id.is_empty()
        && run_id.len() <= 80
        && run_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if valid {
        Ok(())
    } else {
        Err(ResearchError::Store("invalid research run ID".to_string()))
    }
}

fn random_hex(bytes: usize) -> Result<String> {
    let mut random = vec![0u8; bytes];
    getrandom::fill(&mut random)
        .map_err(|error| ResearchError::Store(format!("could not generate a run ID: {error}")))?;
    Ok(random.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn pretty(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(value)
        .map_err(|error| ResearchError::Store(format!("could not encode run data: {error}")))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let data = fs::read(path).map_err(|error| store_io(path, error))?;
    serde_json::from_slice(&data).map_err(|error| {
        ResearchError::Store(format!("could not parse {}: {error}", path.display()))
    })
}

fn read_optional_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    if path.exists() {
        read_json(path).map(Some)
    } else {
        Ok(None)
    }
}

fn read_json_lines<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Vec<T>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let file = fs::File::open(path).map_err(|error| store_io(path, error))?;
    let mut rows = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|error| store_io(path, error))?;
        if line.trim().is_empty() {
            continue;
        }
        rows.push(serde_json::from_str(&line).map_err(|error| {
            ResearchError::Store(format!(
                "could not parse {} line {}: {error}",
                path.display(),
                index + 1
            ))
        })?);
    }
    Ok(rows)
}

fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_private_dir(parent)?;
    }
    atomic_write_with(path, data, |temporary, path| fs::rename(temporary, path))
}

fn atomic_write_with(
    path: &Path,
    data: &[u8],
    publish: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("research");
    let temporary = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        random_hex(4)?
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| store_io(&temporary, error))?;
    let result = (|| -> Result<()> {
        set_private_file(&temporary)?;
        file.write_all(data)
            .and_then(|()| file.sync_all())
            .map_err(|error| store_io(&temporary, error))?;
        publish(&temporary, path).map_err(|error| store_io(path, error))
    })();
    let _ = fs::remove_file(&temporary);
    result
}

fn create_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|error| store_io(path, error))?;
    set_private_dir(path)
}

fn set_private_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|error| store_io(path, error))?;
    }
    Ok(())
}

fn create_private_file(path: &Path) -> Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| store_io(path, error))?;
    set_private_file(path)
}

fn set_private_file(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|error| store_io(path, error))?;
    }
    Ok(())
}

fn store_io(path: &Path, error: std::io::Error) -> ResearchError {
    ResearchError::Store(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
