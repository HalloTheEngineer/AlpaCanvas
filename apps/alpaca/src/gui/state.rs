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
pub const MAX_SYMBOLS_PER_LIST: usize = 64;
pub const MAX_WATCHLISTS: usize = 32;
const MAX_LIST_NAME: usize = 40;
pub const REFRESH_OPTIONS: [u64; 4] = [10, 20, 30, 60];
pub const ACCOUNT_REFRESH_OPTIONS: [u64; 5] = [5, 10, 20, 30, 60];
pub const QUOTE_REFRESH_OPTIONS: [u64; 5] = [10, 15, 30, 60, 120];
pub const TEXT_SCALES: [u16; 4] = [100, 110, 125, 150];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watchlist {
    /// Stable in-memory identity. Not persisted.
    #[serde(skip)]
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub symbols: Vec<String>,
}

impl Watchlist {
    pub fn new(id: u64, name: impl Into<String>, symbols: Vec<String>) -> Self {
        Self {
            id,
            name: name.into(),
            symbols,
        }
    }
}

fn default_watchlists() -> Vec<Watchlist> {
    vec![Watchlist::new(
        0,
        "Main",
        DEFAULT_SYMBOLS
            .iter()
            .map(|symbol| symbol.to_string())
            .collect(),
    )]
}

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
    pub watchlists: Vec<Watchlist>,
    pub selected: String,
    pub timeframe: Timeframe,
    pub feed: Feed,
    pub refresh_secs: u64,
    pub account_refresh_secs: u64,
    pub quote_refresh_secs: u64,
    pub chart_auto_scale: bool,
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
        Self {
            watchlists: default_watchlists(),
            selected: DEFAULT_SYMBOL.to_string(),
            timeframe: DEFAULT_TIMEFRAME,
            feed: Feed::Iex,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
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
    watchlists: Vec<Watchlist>,
    /// Legacy single watchlist, migrated to a list named "Main".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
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
    account_refresh_secs: Option<u64>,
    #[serde(default)]
    quote_refresh_secs: Option<u64>,
    #[serde(default)]
    chart_auto_scale: Option<bool>,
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

    let watchlists = load_watchlists(&file);
    let fallback = watchlists
        .iter()
        .flat_map(|list| list.symbols.iter())
        .next()
        .cloned()
        .unwrap_or_else(|| DEFAULT_SYMBOL.to_string());
    let selected = file
        .selected
        .as_deref()
        .and_then(clean_symbol)
        .unwrap_or(fallback);
    let mut state = UiState {
        watchlists,
        selected,
        ..UiState::default()
    };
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
    if let Some(secs) = file.account_refresh_secs {
        if ACCOUNT_REFRESH_OPTIONS.contains(&secs) {
            state.account_refresh_secs = secs;
        }
    }
    if let Some(secs) = file.quote_refresh_secs {
        if QUOTE_REFRESH_OPTIONS.contains(&secs) {
            state.quote_refresh_secs = secs;
        }
    }
    if let Some(auto) = file.chart_auto_scale {
        state.chart_auto_scale = auto;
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
    watchlists: &[Watchlist],
    selected: &str,
    timeframe: Timeframe,
    feed: Feed,
    refresh_secs: u64,
    account_refresh_secs: u64,
    quote_refresh_secs: u64,
    chart_auto_scale: bool,
    view: ChartView,
    equity_range: EquityRange,
    equity_adjust_cashflows: bool,
    equity_extended_hours: bool,
    text_scale: u16,
    equity_view: EquityViewPrefs,
) -> Result<(), String> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.ensure().map_err(|error| error.to_string())?;

    let mut watchlists = normalize_watchlists(watchlists.to_vec());
    if watchlists.is_empty() {
        watchlists = default_watchlists();
    }
    let selected = clean_symbol(selected).unwrap_or_else(|| {
        watchlists
            .iter()
            .flat_map(|list| list.symbols.iter())
            .next()
            .cloned()
            .unwrap_or_else(|| DEFAULT_SYMBOL.to_string())
    });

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
    let account_refresh_secs = if ACCOUNT_REFRESH_OPTIONS.contains(&account_refresh_secs) {
        account_refresh_secs
    } else {
        10
    };
    let quote_refresh_secs = if QUOTE_REFRESH_OPTIONS.contains(&quote_refresh_secs) {
        quote_refresh_secs
    } else {
        60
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
        watchlists,
        watchlist: Vec::new(),
        selected: Some(selected),
        timeframe: Some(timeframe.as_api().to_string()),
        feed: Some(feed.as_api().to_string()),
        refresh_secs: Some(refresh_secs),
        account_refresh_secs: Some(account_refresh_secs),
        quote_refresh_secs: Some(quote_refresh_secs),
        chart_auto_scale: Some(chart_auto_scale),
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

fn load_watchlists(file: &UiFile) -> Vec<Watchlist> {
    let mut lists = if !file.watchlists.is_empty() {
        normalize_watchlists(file.watchlists.clone())
    } else {
        let legacy = normalize(file.watchlist.clone());
        if legacy.is_empty() {
            Vec::new()
        } else {
            vec![Watchlist::new(0, "Main", legacy)]
        }
    };
    if lists.is_empty() {
        lists = default_watchlists();
    }
    for (index, list) in lists.iter_mut().enumerate() {
        list.id = index as u64;
    }
    lists
}

fn normalize_watchlists(lists: Vec<Watchlist>) -> Vec<Watchlist> {
    let mut output: Vec<Watchlist> = Vec::new();
    for list in lists {
        if output.len() >= MAX_WATCHLISTS {
            break;
        }
        let name = clean_name(&list.name);
        if name.is_empty() {
            continue;
        }
        if output
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        output.push(Watchlist::new(0, name, normalize(list.symbols)));
    }
    output
}

fn clean_name(name: &str) -> String {
    let name = name
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>();
    name.chars().take(MAX_LIST_NAME).collect()
}

const CRYPTO_BASES: &[&str] = &[
    "AAVE", "ADA", "APT", "ARB", "ATOM", "AVAX", "BCH", "BNB", "BTC", "DOGE", "DOT", "ETC", "ETH",
    "FIL", "LINK", "LTC", "MATIC", "NEAR", "OP", "SHIB", "SOL", "SUI", "TON", "TRX", "UNI", "XLM",
    "XRP",
];

fn normalize_crypto_dash(symbol: String) -> String {
    let Some((base, quote)) = symbol.split_once('-') else {
        return symbol;
    };
    if !matches!(quote, "USD" | "USDC" | "USDT") || !CRYPTO_BASES.contains(&base) {
        return symbol;
    }
    format!("{base}/{quote}")
}

pub(crate) fn clean_symbol(value: &str) -> Option<String> {
    let symbol = normalize_crypto_dash(value.trim().to_ascii_uppercase());
    if symbol.is_empty()
        || symbol.len() > 16
        || !symbol.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '/')
        })
    {
        return None;
    }
    Some(symbol)
}

fn normalize(symbols: Vec<String>) -> Vec<String> {
    let mut output = Vec::new();
    for symbol in symbols {
        let Some(symbol) = clean_symbol(&symbol) else {
            continue;
        };
        if !output.contains(&symbol) {
            output.push(symbol);
        }
        if output.len() >= MAX_SYMBOLS_PER_LIST {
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

    fn list(name: &str, symbols: &[&str]) -> Watchlist {
        Watchlist::new(
            0,
            name,
            symbols.iter().map(|symbol| symbol.to_string()).collect(),
        )
    }

    #[test]
    fn round_trips_watchlist_selection_and_timeframe() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[list("Main", &["SPY", "QQQ", "AAPL"])],
            "QQQ",
            Timeframe::Hour1,
            Feed::Sip,
            60,
            20,
            120,
            false,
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
        assert_eq!(state.watchlists[0].name, "Main");
        assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ", "AAPL"]);
        assert_eq!(state.selected, "QQQ");
        assert_eq!(state.timeframe, Timeframe::Hour1);
        assert_eq!(state.feed, Feed::Sip);
        assert_eq!(state.refresh_secs, 60);
        assert_eq!(state.account_refresh_secs, 20);
        assert_eq!(state.quote_refresh_secs, 120);
        assert!(!state.chart_auto_scale);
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
    fn round_trips_multiple_named_watchlists() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[
                list("Main", &["SPY", "QQQ"]),
                list("Growth", &["NVDA", "AMD"]),
            ],
            "NVDA",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
        assert!(raw.contains("[[watchlists]]"));
        assert!(!raw.contains("watchlist ="));

        let state = load(&options);
        assert_eq!(state.watchlists.len(), 2);
        assert_eq!(state.watchlists[0].name, "Main");
        assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ"]);
        assert_eq!(state.watchlists[1].name, "Growth");
        assert_eq!(state.watchlists[1].symbols, vec!["NVDA", "AMD"]);
        assert_eq!(state.selected, "NVDA");
    }

    #[test]
    fn legacy_watchlist_migrates_to_main_list() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(
            dir.path().join("ui.toml"),
            r#"watchlist = ["spy", "QQQ", "QQQ"]
selected = "SPY"
"#,
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.watchlists.len(), 1);
        assert_eq!(state.watchlists[0].name, "Main");
        assert_eq!(state.watchlists[0].symbols, vec!["SPY", "QQQ"]);
    }

    #[test]
    fn empty_and_duplicate_list_names_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[
                list("Main", &["SPY"]),
                list("main", &["QQQ"]),
                list("   ", &["AAPL"]),
                list("Growth", &["NVDA"]),
            ],
            "SPY",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.watchlists.len(), 2);
        assert_eq!(state.watchlists[0].name, "Main");
        assert_eq!(state.watchlists[1].name, "Growth");
    }

    #[test]
    fn malformed_state_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(dir.path().join("ui.toml"), "not = [valid").unwrap();
        let state = load(&options);
        assert_eq!(state.watchlists, UiState::default().watchlists);
        assert_eq!(state.selected, DEFAULT_SYMBOL);
        assert_eq!(state.timeframe, DEFAULT_TIMEFRAME);
    }

    #[test]
    fn invalid_and_duplicate_symbols_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[list("Main", &[" spy ", "SPY", "BAD SYMBOL", "BTC/USD", ""])],
            "SPY",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.watchlists[0].symbols, vec!["SPY", "BTC/USD"]);
    }

    #[test]
    fn legacy_crypto_dash_symbols_are_normalized() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[list("Main", &["BTC-USD", "BRK-B", "ETH-USDT"])],
            "BTC-USD",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(
            state.watchlists[0].symbols,
            vec!["BTC/USD", "BRK-B", "ETH/USDT"]
        );
        assert_eq!(state.selected, "BTC/USD");
    }

    #[test]
    fn selection_outside_watchlists_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[list("Main", &["SPY", "QQQ"])],
            "AAPL",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
            ChartView::Chart,
            EquityRange::preset(PortfolioRange::Month),
            false,
            false,
            100,
            EquityViewPrefs::default(),
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.selected, "AAPL");
    }

    #[test]
    fn invalid_selection_falls_back_to_first_symbol() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        save(
            &options,
            &[list("Main", &["SPY", "QQQ"])],
            "BAD SYMBOL",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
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
            &[list("Main", &["SPY"])],
            "SPY",
            Timeframe::Week1,
            Feed::Iex,
            30,
            10,
            60,
            true,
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
account_refresh_secs = 7
quote_refresh_secs = 7
view = "garbage"
equity_range = "9Y"
"#,
        )
        .unwrap();
        let state = load(&options);
        assert_eq!(state.feed, Feed::Iex);
        assert_eq!(state.refresh_secs, 30);
        assert_eq!(state.account_refresh_secs, 10);
        assert_eq!(state.quote_refresh_secs, 60);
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
            &[list("Main", &["SPY"])],
            "SPY",
            Timeframe::Day1,
            Feed::Iex,
            30,
            10,
            60,
            true,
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
