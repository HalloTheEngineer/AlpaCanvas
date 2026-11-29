//! Non-secret desktop state: watchlist, selected symbol, and timeframe.

use super::engine::{DEFAULT_SYMBOL, DEFAULT_TIMEFRAME};
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::{EquityRange, Feed, PortfolioRange, Timeframe};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

pub const DEFAULT_SYMBOLS: &[&str] = &["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"];
const MAX_SYMBOLS: usize = 64;
pub const REFRESH_OPTIONS: [u64; 3] = [20, 30, 60];
pub const TEXT_SCALES: [u16; 4] = [100, 110, 125, 150];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ChartView {
    #[default]
    Chart,
    Equity,
}

impl ChartView {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chart => "chart",
            Self::Equity => "equity",
        }
    }
}

const SUPPORTED_TIMEFRAMES: [Timeframe; 5] = [
    Timeframe::Min1,
    Timeframe::Min5,
    Timeframe::Min15,
    Timeframe::Hour1,
    Timeframe::Day1,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EquityViewPrefs {
    pub show_stats: bool,
    pub percent: bool,
    pub benchmark: bool,
}

#[derive(Clone, Debug)]
pub struct UiState {
    pub watchlist: Vec<String>,
    pub selected: String,
    pub timeframe: Timeframe,
    pub feed: Feed,
    pub refresh_secs: u64,
    pub view: ChartView,
    pub equity_range: EquityRange,
    pub equity_adjust_cashflows: bool,
    pub equity_extended_hours: bool,
    pub text_scale: u16,
    pub equity_show_stats: bool,
    pub equity_percent_view: bool,
    pub equity_benchmark: bool,
}

impl Default for UiState {
    fn default() -> Self {
        let watchlist = DEFAULT_SYMBOLS
            .iter()
            .map(|symbol| symbol.to_string())
            .collect::<Vec<_>>();
        Self {
            watchlist,
            selected: DEFAULT_SYMBOL.to_string(),
            timeframe: DEFAULT_TIMEFRAME,
            feed: Feed::Iex,
            refresh_secs: 30,
            view: ChartView::Chart,
            equity_range: EquityRange::default(),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            equity_show_stats: false,
            equity_percent_view: false,
            equity_benchmark: false,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct UiFile {
    #[serde(default)]
    watchlist: Vec<String>,
    #[serde(default)]
    selected: Option<String>,
    #[serde(default)]
    timeframe: Option<String>,
    #[serde(default)]
    feed: Option<String>,
    #[serde(default)]
    refresh_secs: Option<u64>,
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    equity_range: Option<String>,
    #[serde(default)]
    equity_start: Option<String>,
    #[serde(default)]
    equity_end: Option<String>,
    #[serde(default)]
    equity_adjust_cashflows: Option<bool>,
    #[serde(default)]
    equity_extended_hours: Option<bool>,
    #[serde(default)]
    text_scale: Option<u16>,
    #[serde(default)]
    equity_show_stats: Option<bool>,
    #[serde(default)]
    equity_percent_view: Option<bool>,
    #[serde(default)]
    equity_benchmark: Option<bool>,
}

pub fn load(options: &ResolveOptions) -> UiState {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let path = paths.root().join("ui.toml");
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return UiState::default(),
        Err(error) => {
            warn!(%error, path = %path.display(), "could not read desktop state");
            return UiState::default();
        }
    };
    let file = match toml::from_str::<UiFile>(&raw) {
        Ok(file) => file,
        Err(error) => {
            warn!(%error, path = %path.display(), "ignoring malformed desktop state");
            return UiState::default();
        }
    };

    let mut state = UiState::default();
    let watchlist = normalize(file.watchlist);
    if !watchlist.is_empty() {
        state.watchlist = watchlist;
    }
    state.selected = file
        .selected
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| state.watchlist.contains(symbol))
        .unwrap_or_else(|| state.watchlist[0].clone());
    if let Some(timeframe) = file.timeframe {
        if let Ok(timeframe) = timeframe.parse::<Timeframe>() {
            if SUPPORTED_TIMEFRAMES.contains(&timeframe) {
                state.timeframe = timeframe;
            }
        }
    }
    if let Some(feed) = file.feed {
        if let Ok(feed) = feed.parse::<Feed>() {
            if matches!(feed, Feed::Iex | Feed::Sip) {
                state.feed = feed;
            }
        }
    }
    if let Some(refresh_secs) = file.refresh_secs {
        if REFRESH_OPTIONS.contains(&refresh_secs) {
            state.refresh_secs = refresh_secs;
        }
    }
    if let Some(view) = file.view {
        state.view = match view.trim().to_ascii_lowercase().as_str() {
            "equity" => ChartView::Equity,
            _ => ChartView::Chart,
        };
    }
    if let Some(range) = file.equity_range {
        if range.trim().eq_ignore_ascii_case("custom") {
            let start = file
                .equity_start
                .as_deref()
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok());
            let end = file
                .equity_end
                .as_deref()
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok());
            if let (Some(start), Some(end)) = (start, end) {
                let custom = EquityRange::Custom { start, end };
                if custom.is_valid() {
                    state.equity_range = custom;
                }
            }
        } else if let Ok(range) = range.parse::<PortfolioRange>() {
            state.equity_range = EquityRange::preset(range);
        }
    }
    if let Some(adjust) = file.equity_adjust_cashflows {
        state.equity_adjust_cashflows = adjust;
    }
    if let Some(extended) = file.equity_extended_hours {
        state.equity_extended_hours = extended;
    }
    if let Some(scale) = file.text_scale {
        if TEXT_SCALES.contains(&scale) {
            state.text_scale = scale;
        }
    }
    if let Some(show_stats) = file.equity_show_stats {
        state.equity_show_stats = show_stats;
    }
    if let Some(percent) = file.equity_percent_view {
        state.equity_percent_view = percent;
    }
    if let Some(benchmark) = file.equity_benchmark {
        state.equity_benchmark = benchmark;
    }
    state
}

#[allow(clippy::too_many_arguments)]
pub fn save(
    options: &ResolveOptions,
    symbols: &[String],
    selected: &str,
    timeframe: Timeframe,
    feed: Feed,
    refresh_secs: u64,
    view: ChartView,
    equity_range: EquityRange,
    equity_adjust_cashflows: bool,
    equity_extended_hours: bool,
    text_scale: u16,
    equity_view: EquityViewPrefs,
) -> Result<(), String> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.ensure().map_err(|error| error.to_string())?;

    let mut watchlist = normalize(symbols.to_vec());
    if watchlist.is_empty() {
        watchlist = UiState::default().watchlist;
    }
    let selected = selected.trim().to_ascii_uppercase();
    let selected = if watchlist.contains(&selected) {
        selected
    } else {
        watchlist[0].clone()
    };

    let timeframe = if SUPPORTED_TIMEFRAMES.contains(&timeframe) {
        timeframe
    } else {
        DEFAULT_TIMEFRAME
    };
    let feed = if matches!(feed, Feed::Iex | Feed::Sip) {
        feed
    } else {
        Feed::Iex
    };
    let refresh_secs = if REFRESH_OPTIONS.contains(&refresh_secs) {
        refresh_secs
    } else {
        30
    };
    let (equity_range, equity_start, equity_end) = match equity_range {
        EquityRange::Preset { range } => (range.as_str().to_string(), None, None),
        EquityRange::Custom { start, end } if start <= end => (
            "custom".to_string(),
            Some(start.format("%Y-%m-%d").to_string()),
            Some(end.format("%Y-%m-%d").to_string()),
        ),
        _ => ("1M".to_string(), None, None),
    };
    let file = UiFile {
        watchlist,
        selected: Some(selected),
        timeframe: Some(timeframe.as_api().to_string()),
        feed: Some(feed.as_api().to_string()),
        refresh_secs: Some(refresh_secs),
        view: Some(view.as_str().to_string()),
        equity_range: Some(equity_range),
        equity_start,
        equity_end,
        equity_adjust_cashflows: Some(equity_adjust_cashflows),
        equity_extended_hours: Some(equity_extended_hours),
        text_scale: Some(text_scale),
        equity_show_stats: Some(equity_view.show_stats),
        equity_percent_view: Some(equity_view.percent),
        equity_benchmark: Some(equity_view.benchmark),
    };
    let body = toml::to_string(&file).map_err(|error| error.to_string())?;
    let path = paths.root().join("ui.toml");
    write_atomic(&path, body.as_bytes()).map_err(|error| error.to_string())
}

fn normalize(symbols: Vec<String>) -> Vec<String> {
    let mut output = Vec::new();
    for symbol in symbols {
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty()
            || symbol.len() > 16
            || !symbol.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
            })
        {
            continue;
        }
        if !output.contains(&symbol) {
            output.push(symbol);
        }
        if output.len() >= MAX_SYMBOLS {
            break;
        }
    }
    output
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("ui.toml.tmp");

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
    }

    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_client::{Backend, EnvSnapshot};
    use std::path::PathBuf;

    fn options(dir: &std::path::Path) -> ResolveOptions {
        ResolveOptions {
            profile: None,
            config_dir: Some(PathBuf::from(dir)),
            backend: Backend::File,
            env: EnvSnapshot::default(),
        }
    }

    #[test]
    fn round_trips_watchlist_selection_and_timeframe() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &["SPY".into(), "QQQ".into(), "AAPL".into()],
            "QQQ",
            Timeframe::Hour1,
            Feed::Sip,
            60,
            ChartView::Equity,
            EquityRange::Custom {
                start: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
            },
            true,
            true,
            125,
            EquityViewPrefs {
                show_stats: true,
                percent: true,
                benchmark: true,
            },
        )
        .unwrap();

        let state = load(&options);
        assert_eq!(state.watchlist, vec!["SPY", "QQQ", "AAPL"]);
        assert_eq!(state.selected, "QQQ");
        assert_eq!(state.timeframe, Timeframe::Hour1);
        assert_eq!(state.feed, Feed::Sip);
        assert_eq!(state.refresh_secs, 60);
        assert_eq!(state.view, ChartView::Equity);
        assert_eq!(
            state.equity_range,
            EquityRange::Custom {
                start: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
            }
        );
        assert!(state.equity_adjust_cashflows);
        assert!(state.equity_extended_hours);
        assert_eq!(state.text_scale, 125);
        assert!(state.equity_show_stats);
        assert!(state.equity_percent_view);
        assert!(state.equity_benchmark);
    }

    #[test]
    fn malformed_state_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(dir.path().join("ui.toml"), "not = [valid").unwrap();
        let state = load(&options);
        assert_eq!(state.watchlist, UiState::default().watchlist);
        assert_eq!(state.selected, DEFAULT_SYMBOL);
        assert_eq!(state.timeframe, DEFAULT_TIMEFRAME);
    }

    #[test]
    fn invalid_and_duplicate_symbols_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[
                " spy ".into(),
                "SPY".into(),
                "BAD SYMBOL".into(),
                "BTC/USD".into(),
                "".into(),
            ],
            "SPY",
            Timeframe::Day1,
            Feed::Iex,
            30,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.watchlist, vec!["SPY"]);
    }

    #[test]
    fn missing_selection_falls_back_to_first_symbol() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &["SPY".into(), "QQQ".into()],
            "AAPL",
            Timeframe::Day1,
            Feed::Iex,
            30,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.selected, "SPY");
    }

    #[test]
    fn unsupported_timeframe_falls_back_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &["SPY".into()],
            "SPY",
            Timeframe::Week1,
            Feed::Iex,
            30,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.timeframe, DEFAULT_TIMEFRAME);
    }

    #[test]
    fn unsupported_feed_and_cadence_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(
            dir.path().join("ui.toml"),
            r#"watchlist = ["SPY"]
selected = "SPY"
feed = "otc"
refresh_secs = 7
view = "garbage"
equity_range = "9Y"
"#,
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.feed, Feed::Iex);
        assert_eq!(state.refresh_secs, 30);
        assert_eq!(state.view, ChartView::Chart);
        assert_eq!(state.equity_range, EquityRange::default());
    }

    #[test]
    fn invalid_custom_range_falls_back_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(
            dir.path().join("ui.toml"),
            r#"watchlist = ["SPY"]
selected = "SPY"
equity_range = "custom"
equity_start = "2026-02-01"
equity_end = "2026-01-01"
equity_adjust_cashflows = true
equity_extended_hours = true
"#,
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.equity_range, EquityRange::default());
        assert!(state.equity_adjust_cashflows);
        assert!(state.equity_extended_hours);
    }

    #[cfg(unix)]
    #[test]
    fn state_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &["SPY".into()],
            "SPY",
            Timeframe::Day1,
            Feed::Iex,
            30,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let mode = std::fs::metadata(dir.path().join("ui.toml"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}
