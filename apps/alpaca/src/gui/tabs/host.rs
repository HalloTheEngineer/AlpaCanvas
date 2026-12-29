//! GTK tab strip, page stack, and tab lifecycle.

use super::model::{ChartSession, TabKind, TabSet, MAX_CLOSED_TABS, MAX_TABS};
use super::pages::TabPages;
use super::strip::TabStrip;
use super::workspace::{session_from_saved, WorkspaceFile};
use crate::gui::chart_offset;
use crate::gui::heatmap;
use crate::gui::search::SearchActivation;
use crate::gui::state::{self as ui_state, ChartView};
use crate::gui::table_tab::short_timeframe;
use crate::gui::watchlist::{apply_symbol, WatchCtx};
use alpa_domain::Timeframe;
use gtk4::prelude::*;
use gtk4::{glib, Box as GtkBox, Stack, ToggleButton};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tracing::warn;

mod navigation;
mod open;
mod persistence;
mod recent;
mod scroll;

thread_local! {
    static HOST: RefCell<Option<Rc<TabHost>>> = const { RefCell::new(None) };
}

/// Handles the tabs need from the main window.
pub(crate) struct Shell {
    pub(crate) ctx: WatchCtx,
    /// Keep the `Rc` allocation alive for pickers holding `Weak<WatchCtx>`.
    pub(crate) ctx_owner: Rc<WatchCtx>,
    pub(crate) stack: Stack,
    pub(crate) strip_slot: GtkBox,
    pub(crate) chart_view: ToggleButton,
    pub(crate) equity_view: ToggleButton,
    pub(crate) timeframe_buttons: Vec<(Timeframe, ToggleButton)>,
    pub(crate) set_account_active: Rc<dyn Fn(bool)>,
}

struct ClosedTab {
    index: usize,
    kind: TabKind,
    symbol: String,
    session: Option<ChartSession>,
    source: Option<String>,
}

pub(crate) struct TabHost {
    ctx: WatchCtx,
    _ctx_owner: Rc<WatchCtx>,
    stack: Stack,
    chart_view: ToggleButton,
    equity_view: ToggleButton,
    timeframe_buttons: Vec<(Timeframe, ToggleButton)>,
    set_account_active: Rc<dyn Fn(bool)>,
    set: RefCell<TabSet>,
    closed: RefCell<Vec<ClosedTab>>,
    recent: RefCell<Vec<String>>,
    recent_tabs: RefCell<recent::RecentTabs>,
    workspace_revision: Cell<u64>,
    workspace_save: RefCell<Option<glib::SourceId>>,
    close_without_saving: Cell<bool>,
    last_chart: Cell<Option<u64>>,
    strip: TabStrip,
    pages: TabPages,
}

/// Build the tab strip and restore the saved workspace.
pub(crate) fn init(shell: Shell) {
    let pages = TabPages::new(shell.stack.clone(), shell.ctx.clone());
    let strip = TabStrip::new(shell.strip_slot.clone());
    let host = Rc::new(TabHost {
        ctx: shell.ctx,
        _ctx_owner: shell.ctx_owner,
        stack: shell.stack,
        chart_view: shell.chart_view,
        equity_view: shell.equity_view,
        timeframe_buttons: shell.timeframe_buttons,
        set_account_active: shell.set_account_active,
        set: RefCell::new(TabSet::new()),
        closed: RefCell::new(Vec::new()),
        recent: RefCell::new(Vec::new()),
        recent_tabs: RefCell::new(recent::RecentTabs::default()),
        workspace_revision: Cell::new(0),
        workspace_save: RefCell::new(None),
        close_without_saving: Cell::new(false),
        last_chart: Cell::new(None),
        strip,
        pages,
    });
    HOST.with(|slot| *slot.borrow_mut() = Some(host.clone()));
    host.mount_scroll();
    host.restore();
    host.mount_recent();
    host.start_title_timer();

    host.ctx.window.connect_destroy(|_| {
        HOST.with(|slot| *slot.borrow_mut() = None);
    });
}

fn with_host(callback: impl FnOnce(&Rc<TabHost>)) {
    let host = HOST.with(|slot| slot.borrow().clone());
    if let Some(host) = host {
        callback(&host);
    }
}

impl TabHost {
    fn restore(self: &Rc<Self>) {
        let file = WorkspaceFile::load(&self.ctx.options);
        let mut set = TabSet::new();
        for saved in file.tabs {
            if set.len() >= MAX_TABS {
                break;
            }
            let Some(kind) = TabKind::parse(&saved.kind) else {
                continue;
            };
            if kind.singleton() && set.find_singleton(kind).is_some() {
                continue;
            }
            let mut tab = set.new_tab(kind);
            match kind {
                TabKind::Chart => {
                    let session = session_from_saved(&saved, &self.ctx);
                    tab.symbol = session.symbol.clone();
                    tab.session = Some(session);
                }
                TabKind::Overview => {
                    if saved.symbol.trim().is_empty() {
                        continue;
                    }
                    tab.symbol = saved.symbol.trim().to_ascii_uppercase();
                }
                TabKind::Heatmap => {
                    tab.source = saved.source.clone();
                }
                _ => {}
            }
            set.push(tab);
        }
        if set.is_empty() {
            let mut tab = set.new_tab(TabKind::Chart);
            let session = self.current_session();
            tab.symbol = session.symbol.clone();
            tab.session = Some(session);
            set.push(tab);
        }
        let target = file.active.min(set.len().saturating_sub(1));
        set.set_active(target);
        self.recent.replace(file.recent_symbols);
        self.recent_tabs.borrow_mut().restore(&set);
        *self.set.borrow_mut() = set;
        self.rebuild_strip();
        self.apply_active();
    }

    fn current_session(&self) -> ChartSession {
        let state = self.ctx.state.borrow();
        let saved = crate::gui::replay::workspace_view(&state);
        ChartSession {
            symbol: state.selection.symbol.clone(),
            timeframe: state.selection.timeframe,
            view: ChartView::Chart,
            offset: chart_offset::relative(saved.offset, state.chart_prefs.candle_offset),
            visible: saved.visible,
            price_range: saved.price_range,
        }
    }

    fn capture(&self) {
        let kind = self.set.borrow().active().map(|tab| tab.kind);
        if kind != Some(TabKind::Chart) {
            return;
        }
        let session = self.current_session();
        let mut set = self.set.borrow_mut();
        if let Some(tab) = set.active_mut() {
            tab.symbol = session.symbol.clone();
            tab.session = Some(session);
        }
    }

    fn rebuild_strip(self: &Rc<Self>) {
        let tabs = self.set.borrow().tabs().to_vec();
        let active = self.set.borrow().active_index();
        let activate: Rc<dyn Fn(usize)> = Rc::new({
            let weak = Rc::downgrade(self);
            move |index| {
                if let Some(host) = weak.upgrade() {
                    host.activate_index(index);
                }
            }
        });
        let close: Rc<dyn Fn(usize)> = Rc::new({
            let weak = Rc::downgrade(self);
            move |index| {
                if let Some(host) = weak.upgrade() {
                    host.close_index(index);
                }
            }
        });
        let new_tab: Rc<dyn Fn()> = Rc::new({
            let weak = Rc::downgrade(self);
            move || {
                if let Some(host) = weak.upgrade() {
                    host.open_launcher();
                }
            }
        });
        self.strip
            .rebuild(&tabs, active, &activate, &close, &new_tab);
    }

    fn apply_active(self: &Rc<Self>) {
        let (fade, kind, symbol, session, id) = {
            let state = self.ctx.state.borrow();
            let set = self.set.borrow();
            let Some(tab) = set.active() else {
                return;
            };
            (
                state.settings.motion.page_fade,
                tab.kind,
                tab.symbol.clone(),
                tab.session.clone(),
                tab.id,
            )
        };
        (self.set_account_active)(kind == TabKind::Account);
        self.stack.set_transition_type(if fade {
            gtk4::StackTransitionType::Crossfade
        } else {
            gtk4::StackTransitionType::None
        });
        self.stack.set_transition_duration(140);
        {
            let mut state = self.ctx.state.borrow_mut();
            crate::gui::replay::exit_context(&mut state);
            crate::gui::chart_widget::cancel_motion(&mut state);
        }
        if kind == TabKind::Chart {
            self.last_chart.set(Some(id));
        }
        match kind {
            TabKind::Chart => {
                self.stack.set_visible_child_name("workspace");
                if let Some(session) = session {
                    self.apply_session(&session);
                }
                crate::gui::chart_widget::start_series_fade(&self.ctx.state);
            }
            TabKind::Account => {
                self.stack.set_visible_child_name("workspace");
                self.equity_view.set_active(true);
            }
            TabKind::Heatmap => {
                let page = self.pages.heatmap_page(true);
                self.stack.set_visible_child(&page);
                if let Some(view) = self.pages.heatmap_view() {
                    view.set_active(true);
                }
            }
            TabKind::Screener => {
                let page = self.pages.screener_page();
                self.stack.set_visible_child(&page);
            }
            TabKind::Movers => {
                let page = self.pages.movers_page();
                self.stack.set_visible_child(&page);
            }
            TabKind::Calendar => {
                let page = self.pages.calendar_page();
                self.stack.set_visible_child(&page);
            }
            TabKind::News => {
                let page = self.pages.news_page();
                self.stack.set_visible_child(&page);
            }
            TabKind::Research => {
                let page = self.pages.research_page();
                self.stack.set_visible_child(&page);
            }
            TabKind::Overview => {
                let rebind: Rc<dyn Fn(&str)> = Rc::new({
                    let weak = Rc::downgrade(self);
                    move |symbol| {
                        let symbol = symbol.to_string();
                        let weak = weak.clone();
                        glib::idle_add_local_once(move || {
                            if let Some(host) = weak.upgrade() {
                                host.rebind_overview(id, &symbol);
                            }
                        });
                    }
                });
                let open_new: Rc<dyn Fn(&str)> = Rc::new({
                    let weak = Rc::downgrade(self);
                    move |symbol| {
                        if let Some(host) = weak.upgrade() {
                            host.open_overview(symbol);
                        }
                    }
                });
                let page = self.pages.overview_page(id, &symbol, &rebind, &open_new);
                self.stack.set_visible_child(&page);
            }
            TabKind::Launcher => {
                let page = self.pages.launcher_page(&self.recent.borrow());
                self.stack.set_visible_child(&page);
                self.pages.focus_launcher();
            }
        }
        self.sync_title();
    }

    /// Point an existing overview tab at another symbol. The page is rebuilt
    /// so no data or lazy-load flag from the previous stock leaks through.
    fn rebind_overview(self: &Rc<Self>, id: u64, raw_symbol: &str) {
        let Some(symbol) = ui_state::clean_symbol(raw_symbol) else {
            return;
        };
        {
            let mut set = self.set.borrow_mut();
            let Some(tab) = set
                .tabs_mut()
                .iter_mut()
                .find(|tab| tab.id == id && tab.kind == TabKind::Overview)
            else {
                return;
            };
            if tab.symbol.eq_ignore_ascii_case(&symbol) {
                return;
            }
            tab.symbol = symbol;
        }
        self.pages.drop_overview(id);
        if self.set.borrow().active().is_some_and(|tab| tab.id == id) {
            self.apply_active();
        }
        self.save();
    }

    fn apply_session(&self, session: &ChartSession) {
        let ctx = &self.ctx;
        let current = {
            let state = ctx.state.borrow();
            (
                state.selection.symbol.clone(),
                state.selection.timeframe,
                state.viewport.view,
            )
        };
        if !session.symbol.is_empty() && current.0 != session.symbol {
            apply_symbol(
                &session.symbol,
                &ctx.state,
                &ctx.symbol_label,
                &ctx.chart,
                &ctx.ensure_chart,
                &ctx.options,
            );
        }
        if current.1 != session.timeframe {
            if let Some((_, button)) = self
                .timeframe_buttons
                .iter()
                .find(|(timeframe, _)| *timeframe == session.timeframe)
            {
                button.set_active(true);
            }
        }
        // Chart tabs are price-only; equity lives in the Account tab.
        self.chart_view.set_active(true);
        let _ = session.view;
        {
            let mut state = ctx.state.borrow_mut();
            state.viewport.offset =
                chart_offset::actual(session.offset, state.chart_prefs.candle_offset);
            state.viewport.visible = session.visible.max(1);
            state.viewport.price_range = session.price_range;
        }
        ctx.chart.queue_draw();
    }

    fn close_index(self: &Rc<Self>, index: usize) {
        self.recent_tabs.borrow_mut().end_session();
        let was_active = {
            let set = self.set.borrow();
            if set.get(index).is_none() {
                return;
            }
            set.active_index() == index
        };
        if was_active {
            self.capture();
        }
        let removed = self.set.borrow_mut().remove(index);
        let Some(removed) = removed else {
            return;
        };
        self.pages.remove(&removed);
        self.closed.borrow_mut().insert(
            0,
            ClosedTab {
                index,
                kind: removed.kind,
                symbol: removed.symbol,
                session: removed.session,
                source: removed.source,
            },
        );
        self.closed.borrow_mut().truncate(MAX_CLOSED_TABS);
        if self.set.borrow().is_empty() {
            let tab = self.set.borrow_mut().new_tab(TabKind::Launcher);
            self.set.borrow_mut().push(tab);
        }
        self.rebuild_strip();
        // Removing an earlier tab shifts the active index even when the closed
        // tab was not focused, so always re-apply the current tab.
        self.apply_active();
        self.save();
    }

    fn reopen(self: &Rc<Self>) {
        let Some(closed) = self.closed.borrow_mut().pop() else {
            return;
        };
        if self.set.borrow().len() >= MAX_TABS {
            return;
        }
        let mut tab = self.set.borrow_mut().new_tab(closed.kind);
        tab.symbol = closed.symbol;
        tab.session = closed.session;
        tab.source = closed.source;
        let index = closed.index.min(self.set.borrow().len());
        self.set.borrow_mut().insert(index, tab);
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn close_kind(self: &Rc<Self>, kind: TabKind) {
        let indices: Vec<usize> = {
            let set = self.set.borrow();
            set.tabs()
                .iter()
                .enumerate()
                .filter(|(_, tab)| tab.kind == kind)
                .map(|(index, _)| index)
                .collect()
        };
        for index in indices.into_iter().rev() {
            self.close_index(index);
        }
    }

    fn remember_symbol(&self, symbol: &str) {
        let mut recent = self.recent.borrow_mut();
        recent.retain(|value| !value.eq_ignore_ascii_case(symbol));
        recent.insert(0, symbol.to_ascii_uppercase());
        recent.truncate(super::model::MAX_RECENT_SYMBOLS);
    }

    fn sync_title(self: &Rc<Self>) {
        let (index, kind) = {
            let set = self.set.borrow();
            let Some(tab) = set.active() else {
                return;
            };
            (set.active_index(), tab.kind)
        };
        let title = match kind {
            TabKind::Chart => {
                let (symbol, timeframe, view, offset, visible, price_range) = {
                    let state = self.ctx.state.borrow();
                    let saved = crate::gui::replay::workspace_view(&state);
                    (
                        state.selection.symbol.clone(),
                        state.selection.timeframe,
                        state.viewport.view,
                        chart_offset::relative(saved.offset, state.chart_prefs.candle_offset),
                        saved.visible,
                        saved.price_range,
                    )
                };
                if let Some(tab) = self.set.borrow_mut().active_mut() {
                    tab.symbol = symbol.clone();
                    tab.session = Some(ChartSession {
                        symbol: symbol.clone(),
                        timeframe,
                        view: ChartView::Chart,
                        offset,
                        visible,
                        price_range,
                    });
                }
                let _ = view;
                format!("{} · {}", symbol, short_timeframe(timeframe))
            }
            TabKind::Heatmap => {
                let view = self.pages.heatmap_view();
                let title = view
                    .as_ref()
                    .map(|view| view.tab_title())
                    .unwrap_or_else(|| "Heatmap".to_string());
                if let (Some(tab), Some(view)) = (self.set.borrow_mut().active_mut(), view) {
                    tab.source = view.source_id();
                }
                title
            }
            TabKind::Overview => self
                .set
                .borrow()
                .active()
                .map(|tab| tab.title())
                .unwrap_or_else(|| "Overview".to_string()),
            other => other.base_title().to_string(),
        };
        self.strip.update_title(index, &title);
    }

    fn start_title_timer(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_seconds_local(1, move || {
            let Some(host) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            host.sync_title();
            glib::ControlFlow::Continue
        });
    }
}

pub(crate) fn ensure_chart() {
    with_host(|host| {
        if host
            .set
            .borrow()
            .active()
            .is_some_and(|tab| tab.kind == TabKind::Chart)
        {
            return;
        }
        let target = chart_target(host);
        if let Some(index) = target {
            host.activate_index(index);
            return;
        }
        let symbol = host.ctx.state.borrow().selection.symbol.clone();
        host.open_chart(&symbol);
    });
}

pub(crate) fn open_launcher() {
    with_host(|host| host.open_launcher());
}

pub(crate) fn open_chart(symbol: &str) -> bool {
    let mut opened = false;
    with_host(|host| opened = host.open_chart(symbol));
    opened
}

pub(crate) fn open_account() {
    with_host(|host| host.open_singleton(TabKind::Account));
}

fn chart_target(host: &TabHost) -> Option<usize> {
    let set = host.set.borrow();
    if let Some(id) = host.last_chart.get() {
        if let Some(index) = set
            .tabs()
            .iter()
            .position(|tab| tab.id == id && tab.kind == TabKind::Chart)
        {
            return Some(index);
        }
    }
    set.last_chart(set.active_index())
}

/// Ctrl+E: switch between the active chart tab and the Account tab.
pub(crate) fn toggle_account() {
    with_host(|host| {
        let active = host.set.borrow().active().map(|tab| tab.kind);
        if active == Some(TabKind::Account) {
            let target = chart_target(host);
            if let Some(chart) = target {
                host.activate_index(chart);
                return;
            }
            let symbol = host.ctx.state.borrow().selection.symbol.clone();
            host.open_chart(&symbol);
        } else {
            host.open_singleton(TabKind::Account);
        }
    });
}

pub(crate) fn open_heatmap() {
    with_host(|host| host.open_singleton(TabKind::Heatmap));
}

pub(crate) fn open_screener() {
    with_host(|host| host.open_singleton(TabKind::Screener));
}

pub(crate) fn open_movers() {
    with_host(|host| host.open_singleton(TabKind::Movers));
}

pub(crate) fn open_calendar() {
    with_host(|host| host.open_singleton(TabKind::Calendar));
}

pub(crate) fn open_news() {
    with_host(|host| host.open_singleton(TabKind::News));
}

pub(crate) fn open_research() {
    with_host(|host| host.open_singleton(TabKind::Research));
}

/// Development-only snapshot of the tab strip.
pub(crate) fn tab_status() -> serde_json::Value {
    HOST.with(|slot| {
        let host = slot.borrow().clone();
        let Some(host) = host else {
            return serde_json::json!({
                "active_index": 0,
                "active_title": "",
                "tabs": [],
            });
        };
        let set = host.set.borrow();
        serde_json::json!({
            "active_index": set.active_index(),
            "active_title": set.active().map(|tab| tab.title()).unwrap_or_default(),
            "active_id": set.active().map(|tab| tab.id),
            "tabs": set.tabs().iter().map(|tab| tab.title()).collect::<Vec<_>>(),
            "tab_ids": set.tabs().iter().map(|tab| tab.id).collect::<Vec<_>>(),
            "recent_tab_switching": host.ctx.state.borrow().settings.recent_tab_switching,
            "recent_tabs": host.recent_tabs.borrow().status(),
            "tab_strip": host.strip.status(),
            "workspace_revision": host.workspace_revision.get(),
            "workspace_save_pending": host.workspace_save.borrow().is_some(),
            "workspace_save_error": host.strip.has_save_error(),
        })
    })
}

pub(crate) fn open_overview(symbol: &str) {
    with_host(|host| host.open_overview(symbol));
}

pub(crate) fn new_tab() {
    open_launcher();
}

pub(crate) fn close_active() {
    with_host(|host| {
        let index = host.set.borrow().active_index();
        host.close_index(index);
    });
}

pub(crate) fn activate_by_title(value: &str) -> bool {
    let mut found = None;
    with_host(|host| {
        if let Ok(index) = value.trim().parse::<usize>() {
            if index < host.set.borrow().len() {
                found = Some(index);
            }
        } else {
            let needle = value.trim().to_ascii_lowercase();
            found = host.set.borrow().tabs().iter().position(|tab| {
                tab.title().to_ascii_lowercase().contains(&needle) || tab.kind.id() == needle
            });
        }
        if let Some(index) = found {
            host.activate_index(index);
        }
    });
    found.is_some()
}

pub(crate) fn next_tab() {
    with_host(|host| host.cycle(1));
}

pub(crate) fn previous_tab() {
    with_host(|host| host.cycle(-1));
}

pub(crate) fn finish_recent() {
    with_host(|host| host.finish_recent());
}

pub(crate) fn cancel_recent() -> bool {
    let mut cancelled = false;
    with_host(|host| cancelled = host.cancel_recent());
    cancelled
}

pub(crate) fn reopen_closed() {
    with_host(|host| host.reopen());
}

pub(crate) fn close_heatmap() {
    with_host(|host| host.close_kind(TabKind::Heatmap));
}

pub(crate) fn close_overviews() {
    with_host(|host| host.close_kind(TabKind::Overview));
}

pub(crate) fn open_parameter(value: &str) -> bool {
    let (kind, argument) = match value.split_once(':') {
        Some((kind, argument)) => (kind, argument),
        None => (value, ""),
    };
    let Some(kind) = TabKind::parse(kind) else {
        return false;
    };
    match kind {
        TabKind::Chart => {
            if argument.trim().is_empty() {
                open_launcher();
            } else {
                open_chart(argument);
            }
            true
        }
        TabKind::Overview => {
            open_overview(argument);
            true
        }
        TabKind::Account => {
            open_account();
            true
        }
        TabKind::Heatmap => {
            open_heatmap();
            true
        }
        TabKind::Screener => {
            open_screener();
            true
        }
        TabKind::Movers => {
            open_movers();
            true
        }
        TabKind::Calendar => {
            open_calendar();
            true
        }
        TabKind::News => {
            open_news();
            true
        }
        TabKind::Research => {
            open_research();
            true
        }
        TabKind::Launcher => {
            open_launcher();
            true
        }
    }
}

pub(crate) fn heatmap_view() -> Option<Rc<heatmap::HeatmapWindow>> {
    HOST.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|host| host.pages.heatmap_view())
    })
}

pub(crate) fn search_activation(ctx: &WatchCtx) -> SearchActivation {
    SearchActivation {
        state: ctx.state.clone(),
        symbol_label: ctx.symbol_label.clone(),
        chart: ctx.chart.clone(),
        ensure_chart: ctx.ensure_chart.clone(),
        watches: ctx.watches.clone(),
        rows: ctx.rows.clone(),
        options: ctx.options.clone(),
    }
}

pub(crate) use persistence::flush_before_close;
