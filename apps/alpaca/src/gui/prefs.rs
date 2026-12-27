//! Display preferences: bundled fonts, logo providers, watch columns, and
//! persisted window/pane layout.

use super::table_tab::TableTab;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Built-in interface font presets. Numeric fonts are selected separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontPreset {
    System,
    #[default]
    Inter,
    #[serde(rename = "jetbrainsmono", alias = "jetbrains")]
    JetBrainsMono,
    #[serde(rename = "ibmplexsans", alias = "ibm plex sans")]
    IbmPlexSans,
    #[serde(rename = "sourcesans3", alias = "source sans 3")]
    SourceSans3,
    #[serde(rename = "geist", alias = "geist sans")]
    GeistSans,
}

impl FontPreset {
    pub const ALL: [Self; 6] = [
        Self::Inter,
        Self::System,
        Self::JetBrainsMono,
        Self::IbmPlexSans,
        Self::SourceSans3,
        Self::GeistSans,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Inter => "inter",
            Self::JetBrainsMono => "jetbrainsmono",
            Self::IbmPlexSans => "ibmplexsans",
            Self::SourceSans3 => "sourcesans3",
            Self::GeistSans => "geist",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Inter => "Inter",
            Self::JetBrainsMono => "JetBrains Mono",
            Self::IbmPlexSans => "IBM Plex Sans",
            Self::SourceSans3 => "Source Sans 3",
            Self::GeistSans => "Geist Sans",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "default" => Some(Self::System),
            "inter" => Some(Self::Inter),
            "jetbrainsmono" | "jetbrains" | "jetbrains mono" => Some(Self::JetBrainsMono),
            "ibmplexsans" | "ibm plex sans" | "plexsans" | "plex" => Some(Self::IbmPlexSans),
            "sourcesans3" | "source sans 3" | "sourcesans" | "source sans" => {
                Some(Self::SourceSans3)
            }
            "geist" | "geist sans" | "geistsans" => Some(Self::GeistSans),
            _ => None,
        }
    }

    /// Interface family. `None` keeps the system stack from the stylesheet.
    pub const fn ui_family(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::Inter => Some("Inter"),
            Self::JetBrainsMono => Some("JetBrains Mono"),
            Self::IbmPlexSans => Some("IBM Plex Sans"),
            Self::SourceSans3 => Some("Source Sans 3"),
            Self::GeistSans => Some("Geist"),
        }
    }
}

/// Family used for prices, percentages, tables, and chart labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumericFont {
    #[default]
    #[serde(rename = "jetbrainsmono", alias = "jetbrains")]
    JetBrainsMono,
    #[serde(rename = "match", alias = "interface")]
    MatchInterface,
    #[serde(rename = "systemmono", alias = "system-mono")]
    SystemMono,
    #[serde(rename = "ibmplexmono", alias = "ibm plex mono")]
    IbmPlexMono,
    #[serde(rename = "firacode", alias = "fira code")]
    FiraCode,
    #[serde(rename = "sourcecodepro", alias = "source code pro")]
    SourceCodePro,
    #[serde(rename = "geistmono", alias = "geist mono")]
    GeistMono,
}

impl NumericFont {
    pub const ALL: [Self; 7] = [
        Self::MatchInterface,
        Self::JetBrainsMono,
        Self::SystemMono,
        Self::IbmPlexMono,
        Self::FiraCode,
        Self::SourceCodePro,
        Self::GeistMono,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MatchInterface => "match",
            Self::JetBrainsMono => "jetbrainsmono",
            Self::SystemMono => "systemmono",
            Self::IbmPlexMono => "ibmplexmono",
            Self::FiraCode => "firacode",
            Self::SourceCodePro => "sourcecodepro",
            Self::GeistMono => "geistmono",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MatchInterface => "Match interface",
            Self::JetBrainsMono => "JetBrains Mono",
            Self::SystemMono => "System mono",
            Self::IbmPlexMono => "IBM Plex Mono",
            Self::FiraCode => "Fira Code",
            Self::SourceCodePro => "Source Code Pro",
            Self::GeistMono => "Geist Mono",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "match" | "match interface" | "interface" => Some(Self::MatchInterface),
            "jetbrainsmono" | "jetbrains" | "jetbrains mono" => Some(Self::JetBrainsMono),
            "systemmono" | "system mono" | "system-mono" | "mono" | "system" => {
                Some(Self::SystemMono)
            }
            "ibmplexmono" | "ibm plex mono" | "plexmono" | "plex" => Some(Self::IbmPlexMono),
            "firacode" | "fira code" | "fira" => Some(Self::FiraCode),
            "sourcecodepro" | "source code pro" | "sourcecode" => Some(Self::SourceCodePro),
            "geistmono" | "geist mono" => Some(Self::GeistMono),
            _ => None,
        }
    }
}

/// Where ticker logos come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogoProvider {
    #[default]
    Elbstream,
    TradingView,
}

impl LogoProvider {
    pub const ALL: [Self; 2] = [Self::Elbstream, Self::TradingView];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Elbstream => "elbstream",
            Self::TradingView => "tradingview",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Elbstream => "Elbstream",
            Self::TradingView => "TradingView",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "elbstream" => Some(Self::Elbstream),
            "tradingview" | "trading-view" | "tv" => Some(Self::TradingView),
            _ => None,
        }
    }
}

/// One column in the watchlist table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchColumn {
    Symbol,
    Last,
    Change,
    Extended,
    Earnings,
    Volume,
    AverageVolume,
    RelativeVolume,
    MarketCap,
}

impl WatchColumn {
    /// The columns a user can hide and move. Symbol stays first so every row
    /// keeps the identity it is selected by.
    pub const OPTIONAL: [Self; 8] = [
        Self::Last,
        Self::Change,
        Self::Extended,
        Self::Earnings,
        Self::Volume,
        Self::AverageVolume,
        Self::RelativeVolume,
        Self::MarketCap,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Symbol => "symbol",
            Self::Last => "last",
            Self::Change => "change",
            Self::Extended => "extended",
            Self::Earnings => "earnings",
            Self::Volume => "volume",
            Self::AverageVolume => "average_volume",
            Self::RelativeVolume => "relative_volume",
            Self::MarketCap => "market_cap",
        }
    }

    /// Accept the column key and the abbreviations used by the width table.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "symbol" => Some(Self::Symbol),
            "last" | "price" => Some(Self::Last),
            "change" | "chg" => Some(Self::Change),
            "extended" | "ext" => Some(Self::Extended),
            "earnings" | "earn" | "next" => Some(Self::Earnings),
            "volume" | "vol" => Some(Self::Volume),
            "average_volume" | "avg_volume" | "avgvol" => Some(Self::AverageVolume),
            "relative_volume" | "rvol" => Some(Self::RelativeVolume),
            "market_cap" | "mcap" => Some(Self::MarketCap),
            _ => None,
        }
    }

    /// True for the columns whose value comes from the watchlist metric worker.
    pub const fn needs_metrics(self) -> bool {
        matches!(
            self,
            Self::Volume | Self::AverageVolume | Self::RelativeVolume | Self::MarketCap
        )
    }
}

/// A saved column list. An unknown name is dropped rather than failing the
/// whole file, so a column added later cannot make an older file unreadable.
fn de_columns<'de, D>(deserializer: D) -> Result<Vec<WatchColumn>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<String>::deserialize(deserializer)?;
    Ok(raw
        .iter()
        .filter_map(|value| WatchColumn::parse(value))
        .fold(Vec::new(), |mut columns, column| {
            if !columns.contains(&column) {
                columns.push(column);
            }
            columns
        }))
}

/// Watchlist column preferences: pixel widths, the left-to-right order, and the
/// columns the user hid. Symbol is sized from its visible content; Last is
/// flexible and absorbs spare pane width.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchColumns {
    /// Legacy layout setting. Accepted when loading old configs, but no longer
    /// used for layout or written back to disk.
    #[serde(default = "default_symbol_width", skip_serializing)]
    pub symbol: i32,
    pub last: i32,
    pub chg: i32,
    pub ext: i32,
    /// Next-earnings column. Missing in older configs, so it defaults.
    #[serde(default = "default_earn_width")]
    pub earn: i32,
    #[serde(default = "default_volume_width")]
    pub volume: i32,
    #[serde(default = "default_average_volume_width")]
    pub average_volume: i32,
    #[serde(default = "default_relative_volume_width")]
    pub relative_volume: i32,
    #[serde(default = "default_market_cap_width")]
    pub market_cap: i32,
    /// Left-to-right order of the optional columns. Symbol always stays first.
    /// Empty means the built-in order, so an untouched table writes no key.
    #[serde(
        default,
        deserialize_with = "de_columns",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub order: Vec<WatchColumn>,
    /// Columns hidden through the header menu. The metric columns start
    /// hidden, so the table opens on the five columns it always had.
    #[serde(
        default = "default_hidden_columns",
        deserialize_with = "de_columns",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub hidden: Vec<WatchColumn>,
}

fn default_earn_width() -> i32 {
    52
}

fn default_volume_width() -> i32 {
    52
}

fn default_average_volume_width() -> i32 {
    50
}

fn default_relative_volume_width() -> i32 {
    42
}

fn default_market_cap_width() -> i32 {
    52
}

fn default_symbol_width() -> i32 {
    64
}

fn default_hidden_columns() -> Vec<WatchColumn> {
    vec![
        WatchColumn::Volume,
        WatchColumn::AverageVolume,
        WatchColumn::RelativeVolume,
        WatchColumn::MarketCap,
    ]
}

impl Default for WatchColumns {
    fn default() -> Self {
        Self {
            symbol: default_symbol_width(),
            last: 54,
            chg: 44,
            ext: 44,
            earn: default_earn_width(),
            volume: default_volume_width(),
            average_volume: default_average_volume_width(),
            relative_volume: default_relative_volume_width(),
            market_cap: default_market_cap_width(),
            order: Vec::new(),
            hidden: default_hidden_columns(),
        }
    }
}

impl WatchColumns {
    /// Minimum for Chg% and Ext.
    pub const MIN: i32 = 42;
    /// Minimum for Last, wide enough to show a four-digit price with two
    /// decimals in the price font. Its flexible allocation can be wider.
    pub const LAST_MIN: i32 = 56;
    /// Maximum saved numeric preference and Chg%/Ext drag limit. Last's actual
    /// flexible allocation can exceed this bound.
    pub const MAX: i32 = 160;
    /// Legacy Symbol bounds, retained only to sanitize old configuration data.
    pub const SYMBOL_MIN: i32 = 56;
    pub const SYMBOL_MAX: i32 = 240;

    pub fn sanitized(mut self) -> Self {
        let clamp = |value: i32| value.clamp(Self::MIN, Self::MAX);
        self.symbol = self.symbol.clamp(Self::SYMBOL_MIN, Self::SYMBOL_MAX);
        self.last = self.last.clamp(Self::LAST_MIN, Self::MAX);
        self.chg = clamp(self.chg);
        self.ext = clamp(self.ext);
        self.earn = clamp(self.earn);
        self.volume = clamp(self.volume);
        self.average_volume = clamp(self.average_volume);
        self.relative_volume = clamp(self.relative_volume);
        self.market_cap = clamp(self.market_cap);
        // Symbol is pinned, so it can neither move nor hide.
        self.order.retain(|column| *column != WatchColumn::Symbol);
        self.order.dedup();
        let mut seen = Vec::new();
        self.hidden.retain(|column| {
            if *column == WatchColumn::Symbol || seen.contains(column) {
                return false;
            }
            seen.push(*column);
            true
        });
        self
    }

    /// The saved width of one column. Symbol is sized from its content.
    pub fn width(&self, column: WatchColumn) -> i32 {
        match column {
            WatchColumn::Symbol => self.symbol,
            WatchColumn::Last => self.last,
            WatchColumn::Change => self.chg,
            WatchColumn::Extended => self.ext,
            WatchColumn::Earnings => self.earn,
            WatchColumn::Volume => self.volume,
            WatchColumn::AverageVolume => self.average_volume,
            WatchColumn::RelativeVolume => self.relative_volume,
            WatchColumn::MarketCap => self.market_cap,
        }
    }

    pub fn set_width(&mut self, column: WatchColumn, width: i32) {
        let value = width.clamp(Self::min_width(column), Self::MAX);
        match column {
            WatchColumn::Symbol => self.symbol = value,
            WatchColumn::Last => self.last = value,
            WatchColumn::Change => self.chg = value,
            WatchColumn::Extended => self.ext = value,
            WatchColumn::Earnings => self.earn = value,
            WatchColumn::Volume => self.volume = value,
            WatchColumn::AverageVolume => self.average_volume = value,
            WatchColumn::RelativeVolume => self.relative_volume = value,
            WatchColumn::MarketCap => self.market_cap = value,
        }
    }

    pub const fn min_width(column: WatchColumn) -> i32 {
        match column {
            WatchColumn::Symbol | WatchColumn::Last => Self::LAST_MIN,
            _ => Self::MIN,
        }
    }

    /// Every optional column in its saved order, with columns a newer app
    /// added appended. Hidden columns keep their place for when they return.
    pub fn order(&self) -> Vec<WatchColumn> {
        let mut order = Vec::with_capacity(WatchColumn::OPTIONAL.len());
        for column in &self.order {
            if !order.contains(column) {
                order.push(*column);
            }
        }
        for column in WatchColumn::OPTIONAL {
            if !order.contains(&column) {
                order.push(column);
            }
        }
        order
    }

    /// The columns on screen, left to right. Symbol always leads.
    pub fn visible(&self) -> Vec<WatchColumn> {
        let mut visible = vec![WatchColumn::Symbol];
        visible.extend(
            self.order()
                .into_iter()
                .filter(|column| !self.hidden.contains(column)),
        );
        visible
    }

    pub fn is_hidden(&self, column: WatchColumn) -> bool {
        self.hidden.contains(&column)
    }

    pub fn set_hidden(&mut self, column: WatchColumn, hidden: bool) {
        if column == WatchColumn::Symbol {
            return;
        }
        self.hidden.retain(|candidate| *candidate != column);
        if hidden {
            self.hidden.push(column);
        }
    }

    /// Move one column in front of another, or to the end when `before` is
    /// `None`. Returns whether the order actually changed.
    pub fn move_column(&mut self, column: WatchColumn, before: Option<WatchColumn>) -> bool {
        if column == WatchColumn::Symbol {
            return false;
        }
        let current = self.order();
        let Some(from) = current.iter().position(|candidate| *candidate == column) else {
            return false;
        };
        // Resolve the target in the original order. Resolving it after the
        // removal would make "before itself" a missing target and send the
        // column to the end: the bug that turned a short drag left into a jump
        // to the far right.
        let target = before.and_then(|target| current.iter().position(|c| *c == target));
        let mut order = current;
        order.remove(from);
        let to = match target {
            Some(index) if index > from => index - 1,
            Some(index) => index,
            None => order.len(),
        };
        if to == from {
            return false;
        }
        order.insert(to, column);
        self.order = order;
        true
    }

    /// Back to the built-in columns in the built-in order.
    pub fn reset_columns(&mut self) -> bool {
        let defaults = Self::default();
        let changed = self.order != defaults.order || self.hidden != defaults.hidden;
        self.order = defaults.order;
        self.hidden = defaults.hidden;
        changed
    }

    /// Whether any visible column needs the watchlist metric worker.
    pub fn needs_metrics(&self) -> bool {
        self.visible().iter().any(|column| column.needs_metrics())
    }
}

/// Persisted window geometry and pane layout. Missing fields fall back to
/// defaults, and values are clamped on load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutPrefs {
    pub window_width: i32,
    pub window_height: i32,
    pub window_maximized: bool,
    pub watch_open: bool,
    pub watch_width: i32,
    pub watch_scroll: i32,
    pub table_open: bool,
    pub table_height: i32,
    pub table_width: i32,
    #[serde(
        default = "default_table_tab",
        deserialize_with = "deserialize_table_tab",
        serialize_with = "serialize_table_tab"
    )]
    pub table_tab: TableTab,
    /// Name of the selected watchlist; empty means the first list.
    pub selected_list: String,
}

fn default_table_tab() -> TableTab {
    TableTab::Positions
}

fn deserialize_table_tab<'de, D>(deserializer: D) -> Result<TableTab, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    Ok(TableTab::parse(&value).unwrap_or_default())
}

fn serialize_table_tab<S>(tab: &TableTab, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(tab.as_str())
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self {
            window_width: super::app::WINDOW_DEFAULT_WIDTH,
            window_height: super::app::WINDOW_DEFAULT_HEIGHT,
            window_maximized: false,
            watch_open: false,
            watch_width: super::app::RIGHT_PANEL_DEFAULT,
            watch_scroll: 0,
            table_open: false,
            table_height: super::app::BOTTOM_PANEL_DEFAULT,
            table_width: super::app::LEFT_PANEL_DEFAULT,
            table_tab: default_table_tab(),
            selected_list: String::new(),
        }
    }
}

impl LayoutPrefs {
    pub const WINDOW_MAX: i32 = 16_384;
    pub const WATCH_MIN: i32 = 180;
    pub const WATCH_MAX: i32 = 4_000;
    pub const TABLE_MIN: i32 = 120;
    pub const TABLE_MAX: i32 = 4_000;
    pub const SCROLL_MAX: i32 = 1_000_000;
    pub const WATCHLIST_NAME_MAX: usize = 40;

    /// Defaults for a config with no `[layout]` table: preserve the look's
    /// original start state, with expanded panes only in the TradingView shell.
    pub fn first_run(tradingview: bool) -> Self {
        Self {
            watch_open: tradingview,
            table_open: tradingview,
            ..Self::default()
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.window_width = self
            .window_width
            .clamp(super::app::WINDOW_MIN_WIDTH, Self::WINDOW_MAX);
        self.window_height = self
            .window_height
            .clamp(super::app::WINDOW_MIN_HEIGHT, Self::WINDOW_MAX);
        self.watch_width = self.watch_width.clamp(Self::WATCH_MIN, Self::WATCH_MAX);
        self.watch_scroll = self.watch_scroll.clamp(0, Self::SCROLL_MAX);
        self.table_height = self.table_height.clamp(Self::TABLE_MIN, Self::TABLE_MAX);
        self.table_width = self.table_width.clamp(Self::TABLE_MIN, Self::TABLE_MAX);
        self.selected_list = self
            .selected_list
            .trim()
            .chars()
            .take(Self::WATCHLIST_NAME_MAX)
            .collect();
        self
    }

    /// The saved watchlist name if it still exists in `lists`.
    pub fn watchlist_name(&self, lists: &[super::state::Watchlist]) -> Option<String> {
        if self.selected_list.is_empty() {
            return None;
        }
        lists
            .iter()
            .find(|list| list.name.eq_ignore_ascii_case(&self.selected_list))
            .map(|list| list.name.clone())
    }
}
