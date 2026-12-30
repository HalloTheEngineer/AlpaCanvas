//! Opening tabs from the launcher and from explicit view requests.

use super::super::model::{TabKind, MAX_TABS};
use super::TabHost;
use crate::gui::state::{self as ui_state, ChartView};
use std::rc::Rc;

impl TabHost {
    fn launcher_index(&self) -> Option<usize> {
        let set = self.set.borrow();
        let index = set.active_index();
        set.get(index)
            .filter(|tab| tab.kind == TabKind::Launcher)
            .map(|_| index)
    }

    /// Turn the active launcher tab into the requested view.
    fn adopt_launcher(&self, kind: TabKind, symbol: &str) -> bool {
        let mut set = self.set.borrow_mut();
        let Some(tab) = set.active_mut() else {
            return false;
        };
        if tab.kind != TabKind::Launcher {
            return false;
        }
        tab.kind = kind;
        tab.symbol = symbol.to_string();
        tab.session = None;
        tab.source = None;
        true
    }

    fn find_view(&self, kind: TabKind, symbol: &str) -> Option<usize> {
        if kind == TabKind::Overview {
            self.set.borrow().find_overview(symbol)
        } else {
            self.set.borrow().find_singleton(kind)
        }
    }

    /// Open a singleton view or a per-symbol overview. The current launcher
    /// tab is reused instead of leaving a blank tab behind it.
    fn open_view(self: &Rc<Self>, kind: TabKind, symbol: &str) {
        if let Some(index) = self.find_view(kind, symbol) {
            if let Some(active) = self.launcher_index() {
                if active != index {
                    self.close_index(active);
                }
            }
            if let Some(index) = self.find_view(kind, symbol) {
                self.activate_index(index);
            }
            return;
        }
        let launcher = self.launcher_index();
        if launcher.is_none() && self.set.borrow().len() >= MAX_TABS {
            return;
        }
        if self.adopt_launcher(kind, symbol) {
            self.rebuild_strip();
            self.apply_active();
            self.save();
            return;
        }
        let mut tab = self.set.borrow_mut().new_tab(kind);
        tab.symbol = symbol.to_string();
        self.set.borrow_mut().insert_after_active(tab);
        self.rebuild_strip();
        self.apply_active();
        self.save();
    }

    pub(super) fn open_launcher(self: &Rc<Self>) {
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

    pub(super) fn open_singleton(self: &Rc<Self>, kind: TabKind) {
        self.open_view(kind, "");
    }

    pub(super) fn open_chart(self: &Rc<Self>, raw_symbol: &str) -> bool {
        let Some(symbol) = ui_state::clean_symbol(raw_symbol) else {
            return false;
        };
        // Inserting activates the new tab, so preserve the current chart first.
        self.capture();
        let converted = {
            let mut set = self.set.borrow_mut();
            let Some(tab) = set.active_mut() else {
                return false;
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
            return true;
        }
        if self.set.borrow().len() >= MAX_TABS {
            return false;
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
        true
    }

    pub(super) fn open_overview(self: &Rc<Self>, raw_symbol: &str) {
        let Some(symbol) = ui_state::clean_symbol(raw_symbol) else {
            return;
        };
        self.open_view(TabKind::Overview, &symbol);
    }
}
