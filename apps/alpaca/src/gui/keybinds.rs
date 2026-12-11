//! Remappable application shortcuts.

use super::state::ChartView;
use gtk4::gdk::{Key, ModifierType};
use gtk4::prelude::ObjectExt;
use std::collections::BTreeMap;

pub(crate) fn text_focus(window: &gtk4::ApplicationWindow) -> bool {
    gtk4::prelude::GtkWindowExt::focus(window).is_some_and(|widget| widget.is::<gtk4::Editable>())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Global,
    App,
    Chart,
    Equity,
}

impl Context {
    fn available(self, text_focus: bool, view: ChartView) -> bool {
        match self {
            Self::Global => true,
            Self::App => !text_focus,
            Self::Chart => !text_focus && view == ChartView::Chart,
            Self::Equity => !text_focus && view == ChartView::Equity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    Search,
    Settings,
    Refresh,
    ToggleView,
    Developer,
    Alerts,
    DrawMenu,
    ToolCursor,
    ToolHorizontal,
    ToolTrend,
    ToolRectangle,
    ToolFibonacci,
    Undo,
    Redo,
    DeleteDrawing,
    ClearInteraction,
    FitChart,
    TimeframeMin1,
    TimeframeMin5,
    TimeframeMin15,
    TimeframeHour1,
    TimeframeDay1,
    EquityDay,
    EquityWeek,
    EquityMonth,
    EquityQuarter,
    EquityYear,
    EquityAll,
    PaneToggleTable,
    PaneToggleWatchlist,
    WatchlistDeleteSymbol,
}

pub const ALL_ACTIONS: &[Action] = &[
    Action::Search,
    Action::Settings,
    Action::Refresh,
    Action::ToggleView,
    Action::Developer,
    Action::Alerts,
    Action::DrawMenu,
    Action::ToolCursor,
    Action::ToolHorizontal,
    Action::ToolTrend,
    Action::ToolRectangle,
    Action::ToolFibonacci,
    Action::Undo,
    Action::Redo,
    Action::DeleteDrawing,
    Action::ClearInteraction,
    Action::FitChart,
    Action::TimeframeMin1,
    Action::TimeframeMin5,
    Action::TimeframeMin15,
    Action::TimeframeHour1,
    Action::TimeframeDay1,
    Action::EquityDay,
    Action::EquityWeek,
    Action::EquityMonth,
    Action::EquityQuarter,
    Action::EquityYear,
    Action::EquityAll,
    Action::PaneToggleTable,
    Action::PaneToggleWatchlist,
    Action::WatchlistDeleteSymbol,
];

/// Maximum number of keys bound to one action.
pub const MAX_BINDINGS: usize = 3;

impl Action {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Search => "app.search",
            Self::Settings => "app.settings",
            Self::Refresh => "app.refresh",
            Self::ToggleView => "app.toggle_view",
            Self::Developer => "dev.devtools",
            Self::Alerts => "app.alerts",
            Self::DrawMenu => "chart.draw_menu",
            Self::ToolCursor => "chart.tool_cursor",
            Self::ToolHorizontal => "chart.tool_horizontal",
            Self::ToolTrend => "chart.tool_trend",
            Self::ToolRectangle => "chart.tool_rectangle",
            Self::ToolFibonacci => "chart.tool_fibonacci",
            Self::Undo => "chart.undo",
            Self::Redo => "chart.redo",
            Self::DeleteDrawing => "chart.delete_drawing",
            Self::ClearInteraction => "chart.clear_interaction",
            Self::FitChart => "chart.fit",
            Self::TimeframeMin1 => "timeframe.1min",
            Self::TimeframeMin5 => "timeframe.5min",
            Self::TimeframeMin15 => "timeframe.15min",
            Self::TimeframeHour1 => "timeframe.1hour",
            Self::TimeframeDay1 => "timeframe.1day",
            Self::EquityDay => "equity.range_day",
            Self::EquityWeek => "equity.range_week",
            Self::EquityMonth => "equity.range_month",
            Self::EquityQuarter => "equity.range_quarter",
            Self::EquityYear => "equity.range_year",
            Self::EquityAll => "equity.range_all",
            Self::PaneToggleTable => "pane.toggle_table",
            Self::PaneToggleWatchlist => "pane.toggle_watchlist",
            Self::WatchlistDeleteSymbol => "watchlist.delete_symbol",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Search => "Focus symbol search",
            Self::Settings => "Open settings",
            Self::Refresh => "Refresh chart and quotes",
            Self::ToggleView => "Toggle chart / equity view",
            Self::Developer => "Open developer panel",
            Self::Alerts => "Open price alerts",
            Self::DrawMenu => "Open drawing menu",
            Self::ToolCursor => "Drawing: cursor",
            Self::ToolHorizontal => "Drawing: horizontal line",
            Self::ToolTrend => "Drawing: trend line",
            Self::ToolRectangle => "Drawing: rectangle",
            Self::ToolFibonacci => "Drawing: Fibonacci",
            Self::Undo => "Undo drawing change",
            Self::Redo => "Redo drawing change",
            Self::DeleteDrawing => "Delete selected drawing",
            Self::ClearInteraction => "Clear chart interaction",
            Self::FitChart => "Fit chart to loaded bars",
            Self::TimeframeMin1 => "Chart: 1 minute",
            Self::TimeframeMin5 => "Chart: 5 minutes",
            Self::TimeframeMin15 => "Chart: 15 minutes",
            Self::TimeframeHour1 => "Chart: 1 hour",
            Self::TimeframeDay1 => "Chart: 1 day",
            Self::EquityDay => "Equity: day",
            Self::EquityWeek => "Equity: week",
            Self::EquityMonth => "Equity: month",
            Self::EquityQuarter => "Equity: quarter",
            Self::EquityYear => "Equity: year",
            Self::EquityAll => "Equity: all",
            Self::PaneToggleTable => "Toggle positions/orders pane",
            Self::PaneToggleWatchlist => "Toggle watchlist pane",
            Self::WatchlistDeleteSymbol => "Delete focused watchlist symbol",
        }
    }

    pub const fn context(self) -> Context {
        match self {
            Self::Settings | Self::Refresh | Self::ToggleView | Self::Developer => Context::Global,
            Self::Search
            | Self::Alerts
            | Self::Undo
            | Self::Redo
            | Self::DeleteDrawing
            | Self::ClearInteraction
            | Self::PaneToggleTable
            | Self::PaneToggleWatchlist
            | Self::WatchlistDeleteSymbol => Context::App,
            Self::DrawMenu
            | Self::ToolCursor
            | Self::ToolHorizontal
            | Self::ToolTrend
            | Self::ToolRectangle
            | Self::ToolFibonacci
            | Self::FitChart
            | Self::TimeframeMin1
            | Self::TimeframeMin5
            | Self::TimeframeMin15
            | Self::TimeframeHour1
            | Self::TimeframeDay1 => Context::Chart,
            Self::EquityDay
            | Self::EquityWeek
            | Self::EquityMonth
            | Self::EquityQuarter
            | Self::EquityYear
            | Self::EquityAll => Context::Equity,
        }
    }

    pub const fn defaults(self) -> &'static [&'static str] {
        match self {
            Self::Search => &["Ctrl+F", "/"],
            Self::Settings => &["Ctrl+,", "F1"],
            Self::Refresh => &["Ctrl+R", "F5"],
            Self::ToggleView => &["Ctrl+E"],
            Self::Developer => &["Ctrl+Shift+D"],
            Self::Alerts => &["A"],
            Self::DrawMenu => &["D"],
            Self::ToolCursor => &["V"],
            Self::ToolHorizontal => &["H"],
            Self::ToolTrend => &["T"],
            Self::ToolRectangle => &["R"],
            Self::ToolFibonacci => &["B"],
            Self::Undo => &["Ctrl+Z"],
            Self::Redo => &["Ctrl+Shift+Z", "Ctrl+Y"],
            Self::DeleteDrawing => &["Delete"],
            Self::ClearInteraction => &["Escape"],
            Self::FitChart => &["F"],
            Self::TimeframeMin1 => &["1"],
            Self::TimeframeMin5 => &["2"],
            Self::TimeframeMin15 => &["3"],
            Self::TimeframeHour1 => &["4"],
            Self::TimeframeDay1 => &["5"],
            Self::EquityDay => &["1"],
            Self::EquityWeek => &["2"],
            Self::EquityMonth => &["3"],
            Self::EquityQuarter => &["4"],
            Self::EquityYear => &["5"],
            Self::EquityAll => &["6"],
            Self::PaneToggleTable => &["Ctrl+Shift+P"],
            Self::PaneToggleWatchlist => &["Ctrl+Shift+W"],
            Self::WatchlistDeleteSymbol => &["Delete"],
        }
    }

    pub fn timeframe(self) -> Option<alpa_domain::Timeframe> {
        match self {
            Self::TimeframeMin1 => Some(alpa_domain::Timeframe::Min1),
            Self::TimeframeMin5 => Some(alpa_domain::Timeframe::Min5),
            Self::TimeframeMin15 => Some(alpa_domain::Timeframe::Min15),
            Self::TimeframeHour1 => Some(alpa_domain::Timeframe::Hour1),
            Self::TimeframeDay1 => Some(alpa_domain::Timeframe::Day1),
            _ => None,
        }
    }

    pub fn portfolio_range(self) -> Option<alpa_domain::PortfolioRange> {
        match self {
            Self::EquityDay => Some(alpa_domain::PortfolioRange::Day),
            Self::EquityWeek => Some(alpa_domain::PortfolioRange::Week),
            Self::EquityMonth => Some(alpa_domain::PortfolioRange::Month),
            Self::EquityQuarter => Some(alpa_domain::PortfolioRange::Quarter),
            Self::EquityYear => Some(alpa_domain::PortfolioRange::Year),
            Self::EquityAll => Some(alpa_domain::PortfolioRange::All),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    key: String,
    ctrl: bool,
    alt: bool,
    shift: bool,
    super_key: bool,
}

impl Binding {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        let parts = raw.split('+').map(str::trim).collect::<Vec<_>>();
        let (key_token, modifier_tokens) = parts.split_last()?;
        if key_token.is_empty() {
            return None;
        }
        let mut binding = Self {
            key: canonical_key(key_token)?,
            ctrl: false,
            alt: false,
            shift: false,
            super_key: false,
        };
        for modifier in modifier_tokens {
            match modifier.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => binding.ctrl = true,
                "alt" | "option" => binding.alt = true,
                "shift" => binding.shift = true,
                "super" | "meta" | "cmd" | "command" | "win" => binding.super_key = true,
                _ => return None,
            }
        }
        Some(binding)
    }

    pub fn from_event(key: Key, modifiers: ModifierType) -> Option<Self> {
        if is_modifier_key(key) {
            return None;
        }
        let name = key.to_lower().name()?.to_string();
        if name.is_empty() {
            return None;
        }
        Some(Self {
            key: name,
            ctrl: modifiers.contains(ModifierType::CONTROL_MASK),
            alt: modifiers.contains(ModifierType::ALT_MASK),
            shift: modifiers.contains(ModifierType::SHIFT_MASK),
            super_key: modifiers.contains(ModifierType::SUPER_MASK),
        })
    }

    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        if self.super_key {
            parts.push("Super".to_string());
        }
        parts.push(key_display(&self.key));
        parts.join("+")
    }
}

fn is_modifier_key(key: Key) -> bool {
    key.name()
        .is_some_and(|name| is_modifier_name(name.as_str()))
}

fn canonical_key(token: &str) -> Option<String> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    if let Some(name) = symbol_key_name(token) {
        return Some(name.to_string());
    }
    let direct = Key::from_name(token).or_else(|| Key::from_name(token.to_ascii_lowercase()))?;
    let name = direct.to_lower().name()?.to_string();
    if is_modifier_name(&name) {
        return None;
    }
    Some(name)
}

fn symbol_key_name(token: &str) -> Option<&'static str> {
    Some(match token {
        "/" => "slash",
        "," => "comma",
        "." => "period",
        ";" => "semicolon",
        "'" => "apostrophe",
        "-" => "minus",
        "=" => "equal",
        "[" => "bracketleft",
        "]" => "bracketright",
        "\\" => "backslash",
        " " => "space",
        _ => return None,
    })
}

fn is_modifier_name(name: &str) -> bool {
    matches!(
        name,
        "Shift_L"
            | "Shift_R"
            | "Control_L"
            | "Control_R"
            | "Alt_L"
            | "Alt_R"
            | "Meta_L"
            | "Meta_R"
            | "Super_L"
            | "Super_R"
            | "Hyper_L"
            | "Hyper_R"
            | "Caps_Lock"
            | "Num_Lock"
    )
}

fn key_display(name: &str) -> String {
    match name {
        "slash" => "/".to_string(),
        "comma" => ",".to_string(),
        "period" => ".".to_string(),
        "semicolon" => ";".to_string(),
        "apostrophe" => "'".to_string(),
        "minus" => "-".to_string(),
        "equal" => "=".to_string(),
        "bracketleft" => "[".to_string(),
        "bracketright" => "]".to_string(),
        "backslash" => "\\".to_string(),
        "grave" => String::from(char::from(96)),
        "space" => "Space".to_string(),
        "Escape" => "Esc".to_string(),
        name if name.chars().count() == 1 && name.chars().all(|c| c.is_ascii_alphabetic()) => {
            name.to_ascii_uppercase()
        }
        name => name.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingError {
    Conflict(Action),
    Limit,
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keybinds {
    bindings: BTreeMap<Action, Vec<Binding>>,
}

impl Default for Keybinds {
    fn default() -> Self {
        let mut bindings = BTreeMap::new();
        for action in ALL_ACTIONS {
            bindings.insert(*action, action_bindings(*action));
        }
        Self { bindings }
    }
}

impl Keybinds {
    pub fn get(&self, action: Action) -> &[Binding] {
        self.bindings.get(&action).map(Vec::as_slice).unwrap_or(&[])
    }

    #[cfg(test)]
    pub fn display(&self, action: Action) -> String {
        let list = self.get(action);
        if list.is_empty() {
            "Unbound".to_string()
        } else {
            list.iter()
                .map(Binding::display)
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    #[cfg(test)]
    pub fn set_binding(&mut self, action: Action, binding: Binding) -> Result<(), BindingError> {
        if let Some(other) = self.conflict(action, &binding) {
            return Err(BindingError::Conflict(other));
        }
        self.bindings.insert(action, vec![binding]);
        Ok(())
    }

    pub fn add_binding(&mut self, action: Action, binding: Binding) -> Result<(), BindingError> {
        if self.get(action).contains(&binding) {
            return Ok(());
        }
        if self.get(action).len() >= MAX_BINDINGS {
            return Err(BindingError::Limit);
        }
        if let Some(other) = self.conflict(action, &binding) {
            return Err(BindingError::Conflict(other));
        }
        self.bindings.entry(action).or_default().push(binding);
        Ok(())
    }

    pub fn replace_binding_at(
        &mut self,
        action: Action,
        index: usize,
        binding: Binding,
    ) -> Result<(), BindingError> {
        let length = self.get(action).len();
        if index >= length {
            return Err(BindingError::Missing);
        }
        if self.get(action)[index] == binding {
            return Ok(());
        }
        if let Some(position) = self.get(action).iter().position(|item| *item == binding) {
            let list = self.bindings.entry(action).or_default();
            list.remove(position);
            let target = if position < index { index - 1 } else { index };
            list[target] = binding;
            return Ok(());
        }
        if let Some(other) = self.conflict(action, &binding) {
            return Err(BindingError::Conflict(other));
        }
        if let Some(list) = self.bindings.get_mut(&action) {
            list[index] = binding;
        }
        Ok(())
    }

    pub fn remove_binding_at(&mut self, action: Action, index: usize) -> Option<Binding> {
        let list = self.bindings.get_mut(&action)?;
        if index >= list.len() {
            return None;
        }
        Some(list.remove(index))
    }

    pub fn matches(&self, action: Action, key: Key, modifiers: ModifierType) -> bool {
        let Some(binding) = Binding::from_event(key, modifiers) else {
            return false;
        };
        self.get(action).contains(&binding)
    }

    pub fn conflict(&self, action: Action, binding: &Binding) -> Option<Action> {
        ALL_ACTIONS.iter().copied().find(|other| {
            *other != action
                && contexts_conflict(action.context(), other.context())
                && self.get(*other).contains(binding)
        })
    }

    pub fn reset(&mut self, action: Action) {
        self.bindings.insert(action, action_bindings(action));
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    pub fn from_map(map: &BTreeMap<String, Vec<String>>) -> Self {
        let mut output = Self::default();
        for action in ALL_ACTIONS {
            let Some(raw) = map.get(action.id()) else {
                continue;
            };
            let parsed = raw
                .iter()
                .filter_map(|binding| Binding::parse(binding))
                .collect::<Vec<_>>();
            if !parsed.is_empty() {
                output.bindings.insert(*action, parsed);
            }
        }
        output
    }

    pub fn to_map(&self) -> BTreeMap<String, Vec<String>> {
        ALL_ACTIONS
            .iter()
            .map(|action| {
                (
                    action.id().to_string(),
                    self.get(*action)
                        .iter()
                        .map(Binding::display)
                        .collect::<Vec<_>>(),
                )
            })
            .collect()
    }
}

fn action_bindings(action: Action) -> Vec<Binding> {
    action
        .defaults()
        .iter()
        .filter_map(|raw| Binding::parse(raw))
        .collect()
}

fn contexts_conflict(left: Context, right: Context) -> bool {
    !matches!(
        (left, right),
        (Context::Chart, Context::Equity) | (Context::Equity, Context::Chart)
    )
}

pub fn resolve(
    keybinds: &Keybinds,
    key: Key,
    modifiers: ModifierType,
    text_focus: bool,
    view: ChartView,
) -> Option<Action> {
    let binding = Binding::from_event(key, modifiers)?;
    ALL_ACTIONS.iter().copied().find(|action| {
        action.context().available(text_focus, view) && keybinds.get(*action).contains(&binding)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_bindings() {
        let binding = Binding::parse("Ctrl+Shift+D").expect("binding");
        assert_eq!(binding.display(), "Ctrl+Shift+D");
        assert_eq!(Binding::parse("F5").unwrap().display(), "F5");
        assert_eq!(Binding::parse("/").unwrap().display(), "/");
        assert_eq!(Binding::parse("ctrl+,").unwrap().display(), "Ctrl+,");
        assert_eq!(Binding::parse("Ctrl+Escape").unwrap().display(), "Ctrl+Esc");
        assert!(Binding::parse("").is_none());
        assert!(Binding::parse("Ctrl+").is_none());
        assert!(Binding::parse("Hyper+F").is_none());
    }

    #[test]
    fn defaults_parse_and_round_trip() {
        let keybinds = Keybinds::default();
        for action in ALL_ACTIONS {
            assert!(
                !keybinds.get(*action).is_empty(),
                "{} has no default",
                action.id()
            );
        }
        let map = keybinds.to_map();
        assert_eq!(Keybinds::from_map(&map), keybinds);
    }

    #[test]
    fn rejects_conflicting_bindings_within_a_context() {
        let mut keybinds = Keybinds::default();
        let binding = Binding::parse("F").unwrap();
        assert_eq!(
            keybinds.set_binding(Action::Alerts, binding),
            Err(BindingError::Conflict(Action::FitChart))
        );
    }

    #[test]
    fn allows_chart_and_equity_shortcuts_to_share_a_key() {
        let mut keybinds = Keybinds::default();
        assert!(keybinds
            .set_binding(Action::EquityAll, Binding::parse("6").unwrap())
            .is_ok());
        assert!(keybinds
            .set_binding(Action::TimeframeDay1, Binding::parse("6").unwrap())
            .is_ok());
    }

    #[test]
    fn reset_restores_defaults() {
        let mut keybinds = Keybinds::default();
        keybinds
            .set_binding(Action::FitChart, Binding::parse("Ctrl+G").unwrap())
            .unwrap();
        assert_eq!(keybinds.display(Action::FitChart), "Ctrl+G");
        keybinds.reset(Action::FitChart);
        assert_eq!(keybinds.display(Action::FitChart), "F");
        keybinds.reset_all();
        assert_eq!(keybinds, Keybinds::default());
    }

    #[test]
    fn resolves_only_available_contexts() {
        let keybinds = Keybinds::default();
        let key = Key::from_name("f").unwrap();
        assert_eq!(
            resolve(
                &keybinds,
                key,
                ModifierType::empty(),
                false,
                ChartView::Chart
            ),
            Some(Action::FitChart)
        );
        assert_eq!(
            resolve(
                &keybinds,
                key,
                ModifierType::empty(),
                true,
                ChartView::Chart
            ),
            None
        );
    }

    #[test]
    fn adds_replaces_and_removes_secondary_bindings() {
        let mut keybinds = Keybinds::default();
        assert_eq!(keybinds.display(Action::Search), "Ctrl+F, /");
        keybinds
            .add_binding(Action::Search, Binding::parse("Ctrl+K").unwrap())
            .unwrap();
        assert_eq!(keybinds.display(Action::Search), "Ctrl+F, /, Ctrl+K");
        assert_eq!(
            keybinds.add_binding(Action::Search, Binding::parse("Ctrl+F").unwrap()),
            Ok(())
        );
        assert_eq!(keybinds.get(Action::Search).len(), 3);

        keybinds
            .replace_binding_at(Action::Search, 1, Binding::parse("Ctrl+Shift+F").unwrap())
            .unwrap();
        assert_eq!(
            keybinds.display(Action::Search),
            "Ctrl+F, Ctrl+Shift+F, Ctrl+K"
        );
        assert_eq!(
            keybinds.remove_binding_at(Action::Search, 2),
            Some(Binding::parse("Ctrl+K").unwrap())
        );
        assert_eq!(keybinds.display(Action::Search), "Ctrl+F, Ctrl+Shift+F");
        assert_eq!(keybinds.remove_binding_at(Action::Search, 9), None);
    }

    #[test]
    fn limits_and_rejects_conflicting_bindings() {
        let mut keybinds = Keybinds::default();
        keybinds
            .add_binding(Action::Search, Binding::parse("Ctrl+K").unwrap())
            .unwrap();
        assert_eq!(
            keybinds.add_binding(Action::Search, Binding::parse("Ctrl+L").unwrap()),
            Err(BindingError::Limit)
        );
        assert_eq!(
            keybinds.add_binding(Action::Alerts, Binding::parse("Ctrl+R").unwrap()),
            Err(BindingError::Conflict(Action::Refresh))
        );
        assert_eq!(
            keybinds.replace_binding_at(Action::Search, 0, Binding::parse("Ctrl+R").unwrap()),
            Err(BindingError::Conflict(Action::Refresh))
        );
        assert_eq!(
            keybinds.replace_binding_at(Action::Search, 9, Binding::parse("Ctrl+K").unwrap()),
            Err(BindingError::Missing)
        );
    }

    #[test]
    fn pane_and_watchlist_defaults_resolve() {
        let keybinds = Keybinds::default();
        assert_eq!(keybinds.display(Action::PaneToggleTable), "Ctrl+Shift+P");
        assert_eq!(
            keybinds.display(Action::PaneToggleWatchlist),
            "Ctrl+Shift+W"
        );
        assert_eq!(keybinds.display(Action::WatchlistDeleteSymbol), "Delete");
        assert!(keybinds.matches(
            Action::WatchlistDeleteSymbol,
            Key::Delete,
            ModifierType::empty()
        ));
    }
}
