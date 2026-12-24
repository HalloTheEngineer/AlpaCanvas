use crate::{
    symbol_is_valid, MarketSnapshot, ResearchError, ResearchEvent, ResearchReport, Result,
    RunContext, RunRecord, RunSummary,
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

    pub fn save_snapshot(&self, record: &RunRecord) -> Result<()> {
        let _guard = self.lock();
        self.save_snapshot_unlocked(record)
    }

    pub fn save_report(&self, record: &RunRecord) -> Result<()> {
        let report = record.report.as_ref().ok_or_else(|| {
            ResearchError::Store("cannot save a run without a report".to_string())
        })?;
        let _guard = self.lock();
        let run_dir = self.run_dir(&record.context.symbol, &record.context.run_id)?;
        atomic_write(&run_dir.join("report.json"), &pretty(report)?)?;
        self.save_snapshot_unlocked(record)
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
        let report = read_optional_json(&run_dir.join("report.json"))?;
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
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("research");
    let temporary = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        random_hex(4)?
    ));
    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| store_io(&temporary, error))?;
        set_private_file(&temporary)?;
        file.write_all(data)
            .and_then(|()| file.sync_all())
            .map_err(|error| store_io(&temporary, error))?;
        fs::rename(&temporary, path).map_err(|error| store_io(path, error))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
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
mod tests {
    use super::*;
    use crate::{Rating, ResearchReport, RunStatus};

    fn context(run_id: &str, created_at: DateTime<Utc>) -> RunContext {
        RunContext {
            schema_version: 1,
            run_id: run_id.to_string(),
            symbol: "AAPL".to_string(),
            model: "fixture".to_string(),
            horizon_days: 365,
            created_at,
            deadline_at: created_at + chrono::Duration::minutes(30),
            max_steps: 12,
            max_tool_calls: 24,
            scoring_version: "research-score-v1".to_string(),
            curated_sources: vec!["example.test".to_string()],
            web_search_enabled: true,
            source_reading_enabled: true,
        }
    }

    #[test]
    fn storage_stats_count_runs_and_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let now = Utc::now();
        for index in 0..3 {
            let mut context = context(&format!("run-{index}"), now);
            context.symbol = if index == 2 { "MSFT" } else { "AAPL" }.to_string();
            store
                .create_run(&context, &[Message::user("prompt")])
                .unwrap();
        }
        let stats = store.storage_stats().unwrap();
        assert_eq!(stats.symbols, 2);
        assert_eq!(stats.runs, 3);
        assert!(stats.bytes > 0);
    }

    #[test]
    fn prune_keeps_newest_and_protects_a_run() {
        let directory = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let now = Utc::now();
        for index in 0..4 {
            let context = context(&format!("run-{index}"), now - chrono::Duration::days(index));
            store
                .create_run(&context, &[Message::user("prompt")])
                .unwrap();
        }
        let policy = PrunePolicy {
            keep_per_symbol: 2,
            max_age_days: 0,
        };
        let dry = store.prune(policy, &[], true, Some("AAPL")).unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.removed_runs, 2);
        assert_eq!(store.list_runs("AAPL").unwrap().len(), 4);

        let protect = vec!["run-3".to_string()];
        let report = store.prune(policy, &protect, false, Some("AAPL")).unwrap();
        assert_eq!(report.removed_runs, 1);
        assert!(report.removed_bytes > 0);
        let remaining = store.list_runs("AAPL").unwrap();
        assert_eq!(remaining.len(), 3);
        assert!(store.load_run("AAPL", "run-3").is_ok());
    }

    #[test]
    fn prune_removes_runs_older_than_the_age_limit() {
        let directory = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let now = Utc::now();
        store
            .create_run(&context("recent", now), &[Message::user("prompt")])
            .unwrap();
        store
            .create_run(
                &context("old", now - chrono::Duration::days(400)),
                &[Message::user("prompt")],
            )
            .unwrap();
        let report = store
            .prune(
                PrunePolicy {
                    keep_per_symbol: 0,
                    max_age_days: 365,
                },
                &[],
                false,
                None,
            )
            .unwrap();
        assert_eq!(report.removed_runs, 1);
        assert_eq!(store.list_runs("AAPL").unwrap().len(), 1);
        assert_eq!(store.list_runs("AAPL").unwrap()[0].run_id, "recent");
    }

    #[cfg(unix)]
    #[test]
    fn prune_ignores_symlinked_symbol_directories() {
        use std::os::unix::fs::symlink;
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let now = Utc::now();
        store
            .create_run(&context("real", now), &[Message::user("prompt")])
            .unwrap();
        symlink(outside.path(), directory.path().join("LINK")).unwrap();
        let report = store
            .prune(
                PrunePolicy {
                    keep_per_symbol: 100,
                    max_age_days: 365,
                },
                &[],
                false,
                None,
            )
            .unwrap();
        assert_eq!(report.symbols, 1);
        assert_eq!(report.removed_runs, 0);
        assert!(outside.path().exists());
    }

    #[test]
    fn multiple_runs_and_history_coexist() {
        let directory = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let now = Utc::now();
        let first = context("run-a", now);
        let second = context("run-b", now + chrono::Duration::seconds(1));
        store
            .create_run(&first, &[Message::user("first prompt")])
            .unwrap();
        store
            .create_run(&second, &[Message::user("second prompt")])
            .unwrap();
        let event = ResearchEvent {
            run_id: "run-a".to_string(),
            sequence: 1,
            timestamp: now,
            kind: "tool_completed".to_string(),
            message: "done".to_string(),
            data: serde_json::json!({"ok": true}),
        };
        store.append_event("AAPL", &event).unwrap();
        store.append_event("AAPL", &event).unwrap();
        let mut record = store.load_run("AAPL", "run-a").unwrap();
        assert_eq!(record.events.len(), 2);
        assert_eq!(record.history.len(), 1);
        let mut report = ResearchReport::new(&record.context, RunStatus::Completed);
        report.score = Some(42);
        report.rating = Rating::Buy;
        record.report = Some(report);
        store.save_report(&record).unwrap();

        let runs = store.list_runs("AAPL").unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].run_id, "run-b");
        assert_eq!(runs[1].score, Some(42));
        assert_eq!(
            store.load_run("AAPL", "run-b").unwrap().history[0].content,
            "second prompt"
        );
        assert!(store.load_run("AAPL", "run-a").unwrap().report.is_some());
    }

    #[test]
    fn run_ids_are_unique_and_paths_are_validated() {
        let first = RunStore::new_run_id(Utc::now()).unwrap();
        let second = RunStore::new_run_id(Utc::now()).unwrap();
        assert_ne!(first, second);
        assert!(validate_run_id(&first).is_ok());
        assert!(validate_run_id(&second).is_ok());
        assert!(validate_symbol("../secret").is_err());
        assert!(validate_symbol(".").is_err());
        assert!(validate_symbol("..").is_err());
        assert!(validate_run_id("../secret").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn files_and_directories_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let store = RunStore::new(directory.path()).unwrap();
        let now = Utc::now();
        store.create_run(&context("run-a", now), &[]).unwrap();
        let run = directory.path().join("AAPL").join("run-a");
        assert_eq!(
            fs::metadata(&run).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(run.join("context.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(run.join("events.jsonl"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}
