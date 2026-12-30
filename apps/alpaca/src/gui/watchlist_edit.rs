//! Creating, renaming, and deleting saved watchlists.

use crate::gui::app::{NameAccept, NameValidator};
use crate::gui::state as ui_state;
use gtk4::prelude::*;
use std::rc::Rc;

use super::watchlist::WatchCtx;
use super::watchlist_dialogs::{confirm_delete_watchlist, prompt_watchlist_name};

impl WatchCtx {
    pub(crate) fn create_list(&self) {
        let existing = self
            .state
            .borrow()
            .watchlist
            .lists
            .iter()
            .map(|list| list.name.clone())
            .collect::<Vec<_>>();
        if existing.len() >= ui_state::MAX_WATCHLISTS {
            self.status.set_text(&format!(
                "At most {} watchlists are supported.",
                ui_state::MAX_WATCHLISTS
            ));
            return;
        }
        let mut number = existing.len() + 1;
        let mut suggested = format!("List {number}");
        while existing
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&suggested))
        {
            number += 1;
            suggested = format!("List {number}");
        }
        let ctx = self.clone();
        let validate: NameValidator = Rc::new(move |name| {
            let name = name.trim();
            if name.is_empty() {
                return Err("Enter a list name.".to_string());
            }
            if name.chars().count() > 40 {
                return Err("Keep the name to 40 characters.".to_string());
            }
            if ctx.name_taken(name, None) {
                return Err("That name is already in use.".to_string());
            }
            Ok(name.to_string())
        });
        let ctx = self.clone();
        let accept: NameAccept = Rc::new(move |name| {
            if ctx.name_taken(&name, None) {
                return;
            }
            let id = ctx.next_id.get();
            ctx.next_id.set(id + 1);
            let list = ui_state::Watchlist::new(id, name.clone(), Vec::new());
            ctx.state.borrow_mut().watchlist.lists.push(list.clone());
            ctx.add_section(&list);
            ctx.select_list(id, true);
            ctx.save();
            ctx.status.set_text(&format!("Created {name}"));
        });
        prompt_watchlist_name(&self.window, "New watchlist", &suggested, validate, accept);
    }

    pub(crate) fn rename_dialog(&self, id: u64) {
        let Some(current) = self
            .state
            .borrow()
            .watchlist
            .lists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
        else {
            return;
        };
        let ctx = self.clone();
        let validate: NameValidator = Rc::new(move |name| {
            let name = name.trim();
            if name.is_empty() {
                return Err("Enter a list name.".to_string());
            }
            if name.chars().count() > 40 {
                return Err("Keep the name to 40 characters.".to_string());
            }
            if ctx.name_taken(name, Some(id)) {
                return Err("That name is already in use.".to_string());
            }
            Ok(name.to_string())
        });
        let ctx = self.clone();
        let accept: NameAccept = Rc::new(move |name| {
            if ctx.name_taken(&name, Some(id)) {
                return;
            }
            {
                let mut state = ctx.state.borrow_mut();
                if let Some(list) = state.watchlist.lists.iter_mut().find(|list| list.id == id) {
                    list.name = name.clone();
                }
            }
            if let Some(ui) = ctx.watches.borrow().get(&id) {
                ui.rail_button.set_tooltip_text(Some(&name));
            }
            if ctx.selected.get() == id {
                ctx.select_list(id, false);
            }
            ctx.save();
            ctx.status.set_text(&format!("Renamed watchlist to {name}"));
        });
        prompt_watchlist_name(&self.window, "Rename watchlist", &current, validate, accept);
    }

    pub(crate) fn delete_dialog(&self, id: u64) {
        let Some(name) = self
            .state
            .borrow()
            .watchlist
            .lists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
        else {
            return;
        };
        let ctx = self.clone();
        confirm_delete_watchlist(&self.window, &name, Rc::new(move || ctx.delete(id)));
    }
}
