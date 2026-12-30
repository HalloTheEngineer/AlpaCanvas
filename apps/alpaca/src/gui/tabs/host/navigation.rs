//! Direct, tab-order, and recently-used tab navigation.

use super::super::model::TabKind;
use super::TabHost;
use gtk4::prelude::*;
use std::rc::Rc;

impl TabHost {
    pub(super) fn mount_recent(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.ctx
            .window
            .connect_notify_local(Some("is-active"), move |window, _| {
                if window.is_active() {
                    return;
                }
                if let Some(host) = weak.upgrade() {
                    host.cancel_recent();
                }
            });
    }

    /// Switch pages without saving or changing MRU history.
    fn switch_to(self: &Rc<Self>, index: usize) -> bool {
        let previous = {
            let set = self.set.borrow();
            if index >= set.len() || index == set.active_index() {
                return false;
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
            return false;
        }
        self.rebuild_strip();
        self.apply_active();
        true
    }

    pub(super) fn activate_index(self: &Rc<Self>, index: usize) {
        // Mouse, wheel, and explicit activation commit the resulting tab rather
        // than restoring the original tab from an interrupted MRU preview.
        let interrupted = self.recent_tabs.borrow_mut().end_session();
        if !self.switch_to(index) {
            if interrupted {
                self.save();
            }
            return;
        }
        self.save();
    }

    pub(super) fn cycle(self: &Rc<Self>, delta: isize) {
        if self.ctx.state.borrow().settings.recent_tab_switching {
            self.cycle_recent(delta);
            return;
        }
        self.recent_tabs.borrow_mut().end_session();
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

    fn cycle_recent(self: &Rc<Self>, delta: isize) {
        let target = {
            let set = self.set.borrow();
            self.recent_tabs.borrow_mut().step(&set, delta)
        };
        let Some(target) = target else {
            return;
        };
        let index = self
            .set
            .borrow()
            .tabs()
            .iter()
            .position(|tab| tab.id == target);
        let Some(index) = index else {
            self.recent_tabs.borrow_mut().end_session();
            return;
        };
        self.switch_to(index);
    }

    pub(super) fn finish_recent(self: &Rc<Self>) {
        if self.recent_tabs.borrow_mut().commit().is_some() {
            // The only workspace write for a held-Ctrl navigation session.
            self.save();
        }
    }

    pub(super) fn cancel_recent(self: &Rc<Self>) -> bool {
        let Some(original) = self.recent_tabs.borrow_mut().cancel() else {
            return false;
        };
        let index = self
            .set
            .borrow()
            .tabs()
            .iter()
            .position(|tab| tab.id == original);
        if let Some(index) = index {
            self.switch_to(index);
        }
        true
    }
}
