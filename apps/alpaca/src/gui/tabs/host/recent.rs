//! Session-only recently-used tab history and held-modifier navigation.

use super::super::model::TabSet;

#[derive(Clone, Copy, Debug)]
struct Navigation {
    original: u64,
    cursor: usize,
    target: u64,
}

#[derive(Default)]
pub(super) struct RecentTabs {
    history: Vec<u64>,
    session: Option<Navigation>,
}

impl RecentTabs {
    pub(super) fn restore(&mut self, set: &TabSet) {
        self.session = None;
        self.history.clear();
        if let Some(active) = set.active().map(|tab| tab.id) {
            self.synchronize(set, active);
        }
    }

    /// Record a direct activation and end any preview session.
    pub(super) fn record(&mut self, set: &TabSet) {
        self.session = None;
        if let Some(active) = set.active().map(|tab| tab.id) {
            self.synchronize(set, active);
        }
    }

    /// Advance a held-modifier session without changing history order.
    pub(super) fn step(&mut self, set: &TabSet, delta: isize) -> Option<u64> {
        let active = set.active().map(|tab| tab.id)?;
        if set.len() < 2 {
            self.session = None;
            return None;
        }
        let ids = set.tabs().iter().map(|tab| tab.id).collect::<Vec<_>>();
        if self.session.is_some_and(|session| {
            !ids.contains(&session.original) || !ids.contains(&session.target)
        }) {
            self.session = None;
        }
        if self.session.is_none() {
            self.synchronize(set, active);
            self.session = Some(Navigation {
                original: active,
                cursor: 0,
                target: active,
            });
        } else {
            self.history.retain(|id| ids.contains(id));
        }
        let session = self.session.as_mut()?;
        let len = self.history.len();
        if len < 2 {
            self.session = None;
            return None;
        }
        session.cursor = (session.cursor as isize + delta).rem_euclid(len as isize) as usize;
        session.target = self.history[session.cursor];
        Some(session.target)
    }

    /// Commit only the final preview target to the front of the MRU history.
    pub(super) fn commit(&mut self) -> Option<u64> {
        let session = self.session.take()?;
        self.move_front(session.target);
        Some(session.target)
    }

    pub(super) fn cancel(&mut self) -> Option<u64> {
        self.session.take().map(|session| session.original)
    }

    /// End a session for a direct action without changing history order.
    pub(super) fn end_session(&mut self) -> bool {
        self.session.take().is_some()
    }

    fn synchronize(&mut self, set: &TabSet, active: u64) {
        let ids = set.tabs().iter().map(|tab| tab.id).collect::<Vec<_>>();
        self.history.retain(|id| ids.contains(id));
        for id in ids {
            if !self.history.contains(&id) {
                self.history.push(id);
            }
        }
        self.move_front(active);
    }

    fn move_front(&mut self, id: u64) {
        let Some(index) = self.history.iter().position(|candidate| *candidate == id) else {
            return;
        };
        if index != 0 {
            let id = self.history.remove(index);
            self.history.insert(0, id);
        }
    }

    pub(super) fn status(&self) -> serde_json::Value {
        serde_json::json!({
            "history": self.history,
            "navigating": self.session.is_some(),
            "original": self.session.map(|session| session.original),
            "target": self.session.map(|session| session.target),
            "cursor": self.session.map(|session| session.cursor),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::tabs::model::TabKind;

    fn tabs(len: usize) -> TabSet {
        let mut set = TabSet::new();
        for _ in 0..len {
            let tab = set.new_tab(TabKind::Chart);
            set.push(tab);
        }
        set
    }

    fn activate(set: &mut TabSet, recent: &mut RecentTabs, index: usize) {
        assert!(set.set_active(index));
        recent.record(set);
    }

    #[test]
    fn restore_puts_active_first_then_tab_bar_order() {
        let mut set = tabs(4);
        set.set_active(2);
        let mut recent = RecentTabs::default();
        recent.restore(&set);
        assert_eq!(recent.history, vec![3, 1, 2, 4]);
        assert!(!recent.status()["navigating"].as_bool().unwrap());
    }

    #[test]
    fn repeated_steps_wrap_without_reordering_history() {
        let mut set = tabs(4);
        let mut recent = RecentTabs::default();
        recent.restore(&set);
        activate(&mut set, &mut recent, 0);
        activate(&mut set, &mut recent, 1);
        activate(&mut set, &mut recent, 2);
        assert_eq!(recent.history, vec![3, 2, 1, 4]);

        assert_eq!(recent.step(&set, 1), Some(2));
        assert_eq!(recent.step(&set, 1), Some(1));
        assert_eq!(recent.step(&set, 1), Some(4));
        assert_eq!(recent.step(&set, 1), Some(3));
        assert_eq!(recent.history, vec![3, 2, 1, 4]);
        assert_eq!(recent.status()["cursor"], 0);
    }

    #[test]
    fn commit_moves_only_the_final_target() {
        let mut set = tabs(4);
        let mut recent = RecentTabs::default();
        recent.restore(&set);
        activate(&mut set, &mut recent, 0);
        activate(&mut set, &mut recent, 1);
        activate(&mut set, &mut recent, 2);
        assert_eq!(recent.step(&set, 1), Some(2));
        assert_eq!(recent.step(&set, 1), Some(1));
        assert_eq!(recent.commit(), Some(1));
        assert_eq!(recent.history, vec![1, 3, 2, 4]);
        assert!(recent.session.is_none());
    }

    #[test]
    fn reverse_and_cancel_preserve_history() {
        let mut set = tabs(4);
        let mut recent = RecentTabs::default();
        recent.restore(&set);
        activate(&mut set, &mut recent, 0);
        activate(&mut set, &mut recent, 1);
        activate(&mut set, &mut recent, 2);
        assert_eq!(recent.step(&set, -1), Some(4));
        assert_eq!(recent.step(&set, -1), Some(1));
        assert_eq!(recent.cancel(), Some(3));
        assert_eq!(recent.history, vec![3, 2, 1, 4]);
        assert!(recent.session.is_none());
    }

    #[test]
    fn direct_record_prunes_closed_tabs_and_ends_session() {
        let mut set = tabs(4);
        let mut recent = RecentTabs::default();
        recent.restore(&set);
        activate(&mut set, &mut recent, 0);
        activate(&mut set, &mut recent, 1);
        activate(&mut set, &mut recent, 2);
        assert_eq!(recent.step(&set, 1), Some(2));
        assert!(recent.end_session());
        assert!(!recent.end_session());

        set.set_active(3);
        set.remove(1);
        recent.record(&set);
        assert_eq!(recent.history, vec![4, 3, 1]);
        assert!(!recent.history.contains(&2));
    }

    #[test]
    fn single_tab_does_not_start_a_session() {
        let set = tabs(1);
        let mut recent = RecentTabs::default();
        recent.restore(&set);
        assert_eq!(recent.step(&set, 1), None);
        assert!(recent.session.is_none());
    }
}
