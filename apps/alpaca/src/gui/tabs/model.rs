//! Pure tab list, titles, and chart sessions.

use crate::gui::state::ChartView;
use crate::gui::table_tab::short_timeframe;
use alpa_domain::Timeframe;

pub(crate) const MAX_TABS: usize = 24;
pub(crate) const MAX_CLOSED_TABS: usize = 8;
pub(crate) const MAX_RECENT_SYMBOLS: usize = 8;

/// What a tab shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabKind {
    Chart,
    Account,
    Heatmap,
    Screener,
    Movers,
    Calendar,
    News,
    Research,
    Overview,
    Launcher,
}

impl TabKind {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Chart => "chart",
            Self::Account => "account",
            Self::Heatmap => "heatmap",
            Self::Screener => "screener",
            Self::Movers => "movers",
            Self::Calendar => "calendar",
            Self::News => "news",
            Self::Research => "research",
            Self::Overview => "overview",
            Self::Launcher => "launcher",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "chart" => Some(Self::Chart),
            "account" | "equity" => Some(Self::Account),
            "heatmap" => Some(Self::Heatmap),
            "screener" | "screen" => Some(Self::Screener),
            "movers" | "mover" => Some(Self::Movers),
            "calendar" | "cal" => Some(Self::Calendar),
            "news" => Some(Self::News),
            "research" | "analyst" => Some(Self::Research),
            "overview" => Some(Self::Overview),
            "launcher" | "new" => Some(Self::Launcher),
            _ => None,
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Chart => "applications-graphics-symbolic",
            Self::Account => "avatar-default-symbolic",
            Self::Heatmap => "view-app-grid-symbolic",
            Self::Screener => "view-list-symbolic",
            Self::Movers => "view-sort-descending-symbolic",
            Self::Calendar => "x-office-calendar-symbolic",
            Self::News => "x-office-document-symbolic",
            Self::Research => "system-search-symbolic",
            Self::Overview => "dialog-information-symbolic",
            Self::Launcher => "list-add-symbolic",
        }
    }

    pub(crate) fn base_title(self) -> &'static str {
        match self {
            Self::Chart => "Chart",
            Self::Account => "Account",
            Self::Heatmap => "Heatmap",
            Self::Screener => "Screener",
            Self::Movers => "Movers",
            Self::Calendar => "Calendar",
            Self::News => "News",
            Self::Research => "Research",
            Self::Overview => "Overview",
            Self::Launcher => "New tab",
        }
    }

    /// Only one of these can exist at a time.
    pub(crate) fn singleton(self) -> bool {
        matches!(
            self,
            Self::Account
                | Self::Heatmap
                | Self::Screener
                | Self::Movers
                | Self::Calendar
                | Self::News
                | Self::Research
                | Self::Launcher
        )
    }
}

/// Chart state saved per tab. Drawings, indicators, and style stay global.
/// Viewport offsets are relative to the global candle-offset preference.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartSession {
    pub symbol: String,
    pub timeframe: Timeframe,
    pub view: ChartView,
    pub offset: i64,
    pub visible: usize,
    pub price_range: Option<(f64, f64)>,
}

impl ChartSession {
    pub(crate) fn title(&self) -> String {
        format!("{} · {}", self.symbol, short_timeframe(self.timeframe))
    }
}

/// One tab. \`symbol\` is set for charts and overviews.
#[derive(Clone, Debug)]
pub(crate) struct Tab {
    pub id: u64,
    pub kind: TabKind,
    pub symbol: String,
    pub session: Option<ChartSession>,
    pub source: Option<String>,
}

impl Tab {
    pub(crate) fn new(id: u64, kind: TabKind) -> Self {
        Self {
            id,
            kind,
            symbol: String::new(),
            session: None,
            source: None,
        }
    }

    pub(crate) fn title(&self) -> String {
        match self.kind {
            TabKind::Chart => self
                .session
                .as_ref()
                .map(ChartSession::title)
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| "Chart".to_string()),
            TabKind::Overview if !self.symbol.is_empty() => {
                format!("{} overview", self.symbol)
            }
            TabKind::Heatmap if self.source.is_some() => "Heatmap".to_string(),
            other => other.base_title().to_string(),
        }
    }
}

/// Ordered tabs and the active index.
#[derive(Default)]
pub(crate) struct TabSet {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
}

impl TabSet {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            ..Self::default()
        }
    }

    pub(crate) fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub(crate) fn tabs_mut(&mut self) -> &mut [Tab] {
        &mut self.tabs
    }

    pub(crate) fn len(&self) -> usize {
        self.tabs.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub(crate) fn active_index(&self) -> usize {
        self.active
    }

    pub(crate) fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub(crate) fn active_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Tab> {
        self.tabs.get(index)
    }

    pub(crate) fn set_active(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() || index == self.active {
            return false;
        }
        self.active = index;
        true
    }

    pub(crate) fn push(&mut self, tab: Tab) -> usize {
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.active
    }

    pub(crate) fn insert(&mut self, index: usize, tab: Tab) -> usize {
        let index = index.min(self.tabs.len());
        self.tabs.insert(index, tab);
        self.active = index;
        index
    }

    pub(crate) fn insert_after_active(&mut self, tab: Tab) -> usize {
        self.insert(self.active + 1, tab)
    }

    pub(crate) fn new_tab(&mut self, kind: TabKind) -> Tab {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        Tab::new(id, kind)
    }

    /// Remove a tab, choosing the right neighbour and then the left.
    pub(crate) fn remove(&mut self, index: usize) -> Option<Tab> {
        if index >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if index < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        Some(removed)
    }

    pub(crate) fn find_singleton(&self, kind: TabKind) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.kind == kind)
    }

    pub(crate) fn find_overview(&self, symbol: &str) -> Option<usize> {
        self.tabs.iter().position(|tab| {
            tab.kind == TabKind::Overview && tab.symbol.eq_ignore_ascii_case(symbol)
        })
    }

    pub(crate) fn last_chart(&self, before: usize) -> Option<usize> {
        self.tabs
            .iter()
            .enumerate()
            .rev()
            .find(|(index, tab)| tab.kind == TabKind::Chart && *index != before)
            .map(|(index, _)| index)
            .or_else(|| self.tabs.iter().position(|tab| tab.kind == TabKind::Chart))
    }

    pub(crate) fn cycle(&mut self, delta: isize) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        let len = self.tabs.len() as isize;
        let next = (self.active as isize + delta).rem_euclid(len) as usize;
        self.active = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(symbol: &str) -> ChartSession {
        ChartSession {
            symbol: symbol.to_string(),
            timeframe: Timeframe::Min5,
            view: ChartView::Chart,
            offset: 0,
            visible: 140,
            price_range: None,
        }
    }

    #[test]
    fn chart_titles_follow_symbols_and_timeframes() {
        let mut set = TabSet::new();
        let mut tab = set.new_tab(TabKind::Chart);
        tab.session = Some(session("AAPL"));
        assert_eq!(tab.title(), "AAPL · 5m");
        tab.session.as_mut().unwrap().timeframe = Timeframe::Day1;
        assert_eq!(tab.title(), "AAPL · 1D");
    }

    #[test]
    fn addresses_find_singletons_and_overviews() {
        let mut set = TabSet::new();
        let account = set.new_tab(TabKind::Account);
        set.push(account);
        let overview = set.new_tab(TabKind::Overview);
        set.push(overview);
        set.active_mut().unwrap().symbol = "MSFT".to_string();
        let heatmap = set.new_tab(TabKind::Heatmap);
        set.push(heatmap);
        assert_eq!(set.find_singleton(TabKind::Account), Some(0));
        assert_eq!(set.find_singleton(TabKind::Heatmap), Some(2));
        assert_eq!(set.find_overview("msft"), Some(1));
        assert_eq!(set.find_overview("AAPL"), None);
    }

    #[test]
    fn removal_chooses_the_right_neighbour() {
        let mut set = TabSet::new();
        for kind in [TabKind::Chart, TabKind::Chart, TabKind::Chart] {
            let tab = set.new_tab(kind);
            set.push(tab);
        }
        set.set_active(1);
        set.remove(1);
        assert_eq!(set.len(), 2);
        assert_eq!(set.active_index(), 1);
        set.remove(1);
        assert_eq!(set.active_index(), 0);
        set.remove(0);
        assert!(set.is_empty());
    }

    #[test]
    fn insertion_after_active_and_cycling_wrap() {
        let mut set = TabSet::new();
        let first = set.new_tab(TabKind::Chart);
        set.push(first);
        let second = set.new_tab(TabKind::Chart);
        set.insert_after_active(second);
        assert_eq!(set.active_index(), 1);
        set.cycle(1);
        assert_eq!(set.active_index(), 0);
        set.cycle(-1);
        assert_eq!(set.active_index(), 1);
    }

    #[test]
    fn last_chart_skips_the_current_tab() {
        let mut set = TabSet::new();
        for kind in [TabKind::Chart, TabKind::Heatmap, TabKind::Chart] {
            let tab = set.new_tab(kind);
            set.push(tab);
        }
        assert_eq!(set.last_chart(2), Some(0));
        assert_eq!(set.last_chart(0), Some(2));
    }
}
