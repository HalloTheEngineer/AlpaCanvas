//! GTK tab strip, page stack, and tab lifecycle.

use super::model::{ChartSession, TabKind, TabSet, MAX_CLOSED_TABS, MAX_TABS};
use super::pages::TabPages;
use super::strip::TabStrip;
use super::workspace::{saved_tab, session_from_saved, WorkspaceFile};
use crate::gui::heatmap;
use crate::gui::search::SearchActivation;
use crate::gui::state::{self as ui_state, ChartView};
use crate::gui::table_tab::short_timeframe;
use crate::gui::watchlist::{apply_symbol, WatchCtx};
use alpa_domain::Timeframe;
use gtk4::prelude::*;
use gtk4::{glib, Box as GtkBox, Button, Stack, ToggleButton};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tracing::warn;

thread_local! {
    static HOST: RefCell<Option<Rc<TabHost>>> = const { RefCell::new(None) };
}

/// Handles the tabs need from the main window.
pub(crate) struct Shell {
    pub(crate) ctx: WatchCtx,
    pub(crate) stack: Stack,
    pub(crate) strip_slot: GtkBox,
    pub(crate) chart_view: ToggleButton,
    pub(crate) equity_view: ToggleButton,
    pub(crate) timeframe_buttons: Vec<(Timeframe, ToggleButton)>,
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
    stack: Stack,
    chart_view: ToggleButton,
    equity_view: ToggleButton,
    timeframe_buttons: Vec<(Timeframe, ToggleButton)>,
    set: RefCell<TabSet>,
    closed: RefCell<Vec<ClosedTab>>,
    recent: RefCell<Vec<String>>,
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
        stack: shell.stack,
        chart_view: shell.chart_view,
        equity_view: shell.equity_view,
        timeframe_buttons: shell.timeframe_buttons,
        set: RefCell::new(TabSet::new()),
        closed: RefCell::new(Vec::new()),
        recent: RefCell::new(Vec::new()),
        last_chart: Cell::new(None),
        strip,
        pages,
    });
    HOST.with(|slot| *slot.borrow_mut() = Some(host.clone()));
    host.mount_strip();
    host.restore();
    host.start_title_timer();

    let weak = Rc::downgrade(&host);
    host.ctx.window.connect_close_request(move |_| {
        if let Some(host) = weak.upgrade() {
            host.save();
        }
        glib::Propagation::Proceed
    });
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
    fn mount_strip(self: &Rc<Self>) {
        let plus = Button::from_icon_name("list-add-symbolic");
        plus.add_css_class("flat");
        plus.add_css_class("tab-plus");
        plus.set_tooltip_text(Some("New tab (Ctrl+T)"));
        let weak = Rc::downgrade(self);
        plus.connect_clicked(move |_| {
            if let Some(host) = weak.upgrade() {
                host.open_launcher();
            }
        });
        self.strip.slot().append(&plus);
    }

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
        *self.set.borrow_mut() = set;
        self.rebuild_strip();
        self.apply_active();
    }

    fn current_session(&self) -> ChartSession {
        let state = self.ctx.state.borrow();
        ChartSession {
            symbol: state.selected.clone(),
            timeframe: state.timeframe,
            view: ChartView::Chart,
            offset: state.offset,
            visible: state.visible,
            price_range: state.price_range,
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
        self.strip.rebuild(&tabs, active, &activate, &close);
    }

    fn apply_active(self: &Rc<Self>) {
        let (kind, symbol, session, id) = {
            let set = self.set.borrow();
            let Some(tab) = set.active() else {
                return;
            };
            (tab.kind, tab.symbol.clone(), tab.session.clone(), tab.id)
        };
        if kind == TabKind::Chart {
            self.last_chart.set(Some(id));
        }
        match kind {
            TabKind::Chart => {
                self.stack.set_visible_child_name("workspace");
                if let Some(session) = session {
                    self.apply_session(&session);
                }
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
            TabKind::News => {
                let page = self.pages.news_page();
                self.stack.set_visible_child(&page);
            }
            TabKind::Overview => {
                let page = self.pages.overview_page(id, &symbol);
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

    fn apply_session(&self, session: &ChartSession) {
        let ctx = &self.ctx;
        let current = {
            let state = ctx.state.borrow();
            (state.selected.clone(), state.timeframe, state.view)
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
            state.offset = session.offset;
            state.visible = session.visible.max(1);
            state.price_range = session.price_range;
        }
        ctx.chart.queue_draw();
    }

    fn activate_index(self: &Rc<Self>, index: usize) {
        let previous = {
            let set = self.set.borrow();
            if index >= set.len() || index == set.active_index() {
                return;
            }
            set.active().map(|tab| tab.kind)
        };
        self.capture();
        if previous == Some(TabKind::Heatmap) {
            if let Some(view) = self.pages.heatmap_view() {
                view.set_active(false);
            }
        }
        if !self.set.borrow_mut().set_active(index) {
            return;
        }
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn cycle(self: &Rc<Self>, delta: isize) {
        let previous = self.set.borrow().active().map(|tab| tab.kind);
        self.capture();
        if previous == Some(TabKind::Heatmap) {
            if let Some(view) = self.pages.heatmap_view() {
                view.set_active(false);
            }
        }
        let changed = self.set.borrow_mut().cycle(delta);
        if !changed {
            return;
        }
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn open_launcher(self: &Rc<Self>) {
        let existing = self.set.borrow().find_singleton(TabKind::Launcher);
        if let Some(index) = existing {
            if self.set.borrow().active_index() == index {
                self.pages.focus_launcher();
                return;
            }
            self.activate_index(index);
            return;
        }
        if self.set.borrow().len() >= MAX_TABS {
            return;
        }
        let tab = self.set.borrow_mut().new_tab(TabKind::Launcher);
        self.set.borrow_mut().insert_after_active(tab);
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn open_singleton(self: &Rc<Self>, kind: TabKind) {
        let existing = self.set.borrow().find_singleton(kind);
        if let Some(index) = existing {
            self.activate_index(index);
            return;
        }
        if self.set.borrow().len() >= MAX_TABS {
            return;
        }
        let tab = self.set.borrow_mut().new_tab(kind);
        self.set.borrow_mut().insert_after_active(tab);
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn open_chart(self: &Rc<Self>, raw_symbol: &str) {
        let Some(symbol) = ui_state::clean_symbol(raw_symbol) else {
            return;
        };
        let converted = {
            let mut set = self.set.borrow_mut();
            let Some(tab) = set.active_mut() else {
                return;
            };
            if tab.kind == TabKind::Launcher {
                let mut session = self.current_session();
                session.symbol = symbol.clone();
                session.offset = 0;
                session.price_range = None;
                session.view = ChartView::Chart;
                tab.kind = TabKind::Chart;
                tab.symbol = symbol.clone();
                tab.session = Some(session);
                true
            } else {
                false
            }
        };
        if converted {
            self.remember_symbol(&symbol);
            self.rebuild_strip();
            self.apply_active();
            self.save();
            return;
        }
        if self.set.borrow().len() >= MAX_TABS {
            return;
        }
        let mut tab = self.set.borrow_mut().new_tab(TabKind::Chart);
        let mut session = self.current_session();
        session.symbol = symbol.clone();
        session.offset = 0;
        session.visible = 140;
        session.price_range = None;
        session.view = ChartView::Chart;
        tab.symbol = symbol.clone();
        tab.session = Some(session);
        self.set.borrow_mut().insert_after_active(tab);
        self.remember_symbol(&symbol);
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn open_overview(self: &Rc<Self>, raw_symbol: &str) {
        let Some(symbol) = ui_state::clean_symbol(raw_symbol) else {
            return;
        };
        let existing = self.set.borrow().find_overview(&symbol);
        if let Some(index) = existing {
            self.activate_index(index);
            return;
        }
        if self.set.borrow().len() >= MAX_TABS {
            return;
        }
        let mut tab = self.set.borrow_mut().new_tab(TabKind::Overview);
        tab.symbol = symbol;
        self.set.borrow_mut().insert_after_active(tab);
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    fn close_index(self: &Rc<Self>, index: usize) {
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
                    (
                        state.selected.clone(),
                        state.timeframe,
                        state.view,
                        state.offset,
                        state.visible,
                        state.price_range,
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

    fn save(&self) {
        self.capture();
        let (tabs, active, recent) = {
            let set = self.set.borrow();
            let tabs = set.tabs().iter().map(saved_tab).collect::<Vec<_>>();
            (tabs, set.active_index(), self.recent.borrow().clone())
        };
        let file = WorkspaceFile {
            tabs,
            active,
            recent_symbols: recent,
        };
        if let Err(error) = file.save(&self.ctx.options) {
            warn!(%error, "could not save workspace");
        }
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
        let symbol = host.ctx.state.borrow().selected.clone();
        host.open_chart(&symbol);
    });
}

pub(crate) fn open_launcher() {
    with_host(|host| host.open_launcher());
}

pub(crate) fn open_chart(symbol: &str) {
    with_host(|host| host.open_chart(symbol));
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
            let symbol = host.ctx.state.borrow().selected.clone();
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

pub(crate) fn open_news() {
    with_host(|host| host.open_singleton(TabKind::News));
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
        TabKind::News => {
            open_news();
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
