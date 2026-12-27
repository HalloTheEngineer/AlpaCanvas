//! watchlist.

use super::watchlist_dialogs::{confirm_delete_watchlist, prompt_watchlist_name};
use super::watchlist_row::{add_watch_row, watchlist_color};
use super::watchlist_rows::install_new_tab_middle_click;
use super::*;

#[derive(Clone)]
pub(crate) struct WatchCtx {
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    pub(crate) rows: WatchRows,
    pub(crate) watch_body: gtk4::Stack,
    pub(crate) rail_entries: gtk4::Box,
    pub(crate) selector_mode: bool,
    pub(crate) options: ResolveOptions,
    pub(crate) status: Label,
    pub(crate) window: ApplicationWindow,
    pub(crate) next_id: Rc<StdCell<u64>>,
    pub(crate) selected: Rc<StdCell<u64>>,
    pub(crate) selecting_list: Rc<StdCell<bool>>,
    pub(crate) dragging: Rc<StdCell<bool>>,
    pub(crate) list_drag: Rc<RefCell<watchlist_order::DragState>>,
    pub(crate) header_dot: Label,
    pub(crate) header_label: Label,
    pub(crate) header_name: Label,
    pub(crate) picker: gtk4::MenuButton,
    pub(crate) add_ticker: Button,
    pub(crate) column_header: WatchColumnHeader,
    pub(crate) sort_controls: watch_sort_ui::WatchSortControls,
    pub(crate) symbol_label: Label,
    pub(crate) chart: DrawingArea,
    pub(crate) ensure_chart: Rc<dyn Fn()>,
    pub(crate) open_right: Rc<dyn Fn()>,
    pub(crate) close_right: Rc<dyn Fn()>,
    pub(crate) right_open: Rc<StdCell<bool>>,
}

impl WatchCtx {
    pub(crate) fn sync(&self) {
        sync_watchlist(&self.state);
        watch_sort_data::request(
            &self.state,
            &self.options,
            &self.watches,
            &self.sort_controls,
            false,
        );
        watch_earnings::request(&self.state, &self.rows, &self.watches, false);
    }

    pub(crate) fn save(&self) {
        persist(&self.options, &self.state);
    }

    pub(crate) fn focus_first(&self) {
        let selected = self.selected.get();
        let id = {
            let state = self.state.borrow();
            state
                .watchlists
                .iter()
                .find(|list| list.id == selected)
                .or_else(|| state.watchlists.first())
                .map(|list| list.id)
        };
        if let Some(id) = id {
            if let Some(ui) = self.watches.borrow().get(&id) {
                ui.list_box.grab_focus();
            }
        }
    }

    pub(crate) fn add_row(&self, list_id: u64, symbol: &str) {
        let Some(list_box) = self
            .watches
            .borrow()
            .get(&list_id)
            .map(|ui| ui.list_box.clone())
        else {
            return;
        };
        let on_remove: RemoveWatch = Rc::new({
            let ctx = self.clone();
            move |id, symbol| ctx.remove(id, symbol)
        });
        let on_move: MoveWatch = Rc::new({
            let ctx = self.clone();
            move |id, from, to| ctx.move_row(id, from, to)
        });
        let on_drag: WatchDrag = Rc::new({
            let ctx = self.clone();
            move |active| {
                ctx.dragging.set(active);
                if active {
                    watchlist_motion::cancel_all(&ctx.watches, &ctx.watch_body);
                } else {
                    ctx.restore_manual();
                }
            }
        });
        let on_overview: Rc<dyn Fn(&str)> = Rc::new({
            let ctx = self.clone();
            move |symbol| overview::open(&ctx.window, &ctx.state, &ctx.options, symbol)
        });
        let columns = self.state.borrow().watch_columns.clone();
        let entry = add_watch_row(
            &list_box,
            list_id,
            symbol,
            columns,
            &on_remove,
            &on_move,
            &on_drag,
            &on_overview,
        );
        self.rows
            .borrow_mut()
            .insert((list_id, symbol.to_string()), entry);
        self.sync_symbol_group();
        if let Some(ui) = self.watches.borrow().get(&list_id) {
            ui.empty_label.set_visible(false);
        }
        if let Some(quote) = self.state.borrow().quotes.get(symbol).copied() {
            let (daily, extended, phase, feed) = {
                let state = self.state.borrow();
                let (daily, extended, phase) =
                    quote.percentages(symbol, chrono::Utc::now(), state.clock);
                (daily, extended, phase, state.feed)
            };
            set_watch_quote(
                &self.rows,
                symbol,
                Some(quote.price),
                daily,
                extended,
                WatchQuoteMeta {
                    phase,
                    baseline: quote.last_close_date,
                    feed,
                },
            );
        }
    }

    pub(crate) fn add_section(&self, list: &ui_state::Watchlist) {
        let list_box = ListBox::new();
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.set_activate_on_single_click(true);
        list_box.add_css_class("navigation-sidebar");
        list_box.add_css_class("watch-list");
        watch_sort_ui::install_sorter(&list_box, &self.state, list.id);

        let empty_label = Label::new(Some("No symbols"));
        empty_label.add_css_class("watch-empty");
        empty_label.set_xalign(0.0);
        empty_label.set_visible(list.symbols.is_empty());

        let section = gtk4::Box::new(Orientation::Vertical, 0);
        section.add_css_class("watch-section");
        section.append(&empty_label);
        section.append(&list_box);
        let selected = self.selected.get();
        self.watch_body
            .add_named(&section, Some(&list.id.to_string()));

        let color = watchlist_color(list.id);
        let dot = Label::new(None);
        dot.set_markup(&format!(
            "<span foreground=\"{color}\" size=\"large\">●</span>"
        ));
        let rail_button = ToggleButton::new();
        rail_button.add_css_class("rail-button");
        rail_button.add_css_class("watch-rail-button");
        let check = self.selector_mode.then(|| {
            let check = Image::from_icon_name("object-select-symbolic");
            check.add_css_class("watch-rail-check");
            check.set_opacity(if list.id == selected { 1.0 } else { 0.0 });
            check
        });
        if self.selector_mode {
            let row = gtk4::Box::new(Orientation::Horizontal, 8);
            row.set_valign(gtk4::Align::Center);
            let dot_slot = gtk4::Box::new(Orientation::Horizontal, 0);
            crate::gui::ui_scale::size_request(&dot_slot, 18, -1);
            dot_slot.set_halign(gtk4::Align::Center);
            dot_slot.append(&dot);
            row.append(&dot_slot);
            let name = Label::new(Some(&list.name));
            name.add_css_class("watch-rail-name");
            name.set_xalign(0.0);
            name.set_hexpand(true);
            row.append(&name);
            if let Some(check) = check.as_ref() {
                row.append(check);
            }
            rail_button.set_child(Some(&row));
        } else {
            rail_button.set_child(Some(&dot));
        }
        if !self.selector_mode {
            rail_button.set_tooltip_text(Some(&list.name));
        }
        rail_button.set_active(list.id == selected);
        {
            let ctx = self.clone();
            let id = list.id;
            rail_button.connect_clicked(move |_| {
                if !watchlist_order::click_suppressed(&ctx) {
                    ctx.toggle_list(id);
                }
            });
        }
        {
            let popover = gtk4::Popover::new();
            popover.set_parent(&rail_button);
            popover.add_css_class("context-menu");
            let menu_box = gtk4::Box::new(Orientation::Vertical, 2);
            menu_box.set_margin_top(6);
            menu_box.set_margin_bottom(6);
            menu_box.set_margin_start(6);
            menu_box.set_margin_end(6);
            let rename = Button::with_label("Rename…");
            rename.add_css_class("flat");
            rename.set_halign(gtk4::Align::Fill);
            {
                let ctx = self.clone();
                let popover = popover.clone();
                let id = list.id;
                rename.connect_clicked(move |_| {
                    popover.popdown();
                    ctx.rename_dialog(id);
                });
            }
            let delete = Button::with_label("Delete list");
            delete.add_css_class("flat");
            delete.set_halign(gtk4::Align::Fill);
            {
                let ctx = self.clone();
                let popover = popover.clone();
                let id = list.id;
                delete.connect_clicked(move |_| {
                    popover.popdown();
                    ctx.delete_dialog(id);
                });
            }
            menu_box.append(&rename);
            menu_box.append(&delete);
            popover.set_child(Some(&menu_box));
            let ctx = self.clone();
            let id = list.id;
            let popover_for_menu = popover.clone();
            let gesture = gtk4::GestureClick::new();
            gesture.set_button(3);
            gesture.connect_pressed(move |gesture, _, x, y| {
                if gesture.current_button() != 3 {
                    return;
                }
                ctx.select_list(id, false);
                popover_for_menu
                    .set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                popover_for_menu.popup();
            });
            rail_button.add_controller(gesture);
        }
        watchlist_order::install(self, &rail_button, list.id);
        self.rail_entries.append(&rail_button);

        self.watches.borrow_mut().insert(
            list.id,
            WatchListUi {
                list_box: list_box.clone(),
                motion: watchlist_motion::ListMotion::default(),
                dragging: self.dragging.clone(),
                section,
                empty_label,
                rail_button,
                check,
            },
        );

        for symbol in &list.symbols {
            self.add_row(list.id, symbol);
        }

        {
            let ctx = self.clone();
            list_box.connect_row_selected(move |_, row| {
                if ctx.selecting_list.get() {
                    return;
                }
                let Some(row) = row else {
                    return;
                };
                let symbol = row.widget_name().to_string();
                if symbol.is_empty() {
                    return;
                }
                activate_symbol(
                    &symbol,
                    &ctx.state,
                    &ctx.symbol_label,
                    &ctx.chart,
                    &ctx.ensure_chart,
                    &ctx.watches,
                    &ctx.rows,
                    &ctx.options,
                );
            });
        }
        install_new_tab_middle_click(&list_box, &self.watches, &self.rows);

        {
            let ctx = self.clone();
            let id = list.id;
            let keys = gtk4::EventControllerKey::new();
            keys.connect_key_pressed(move |_, key, _, modifiers| {
                ctx.row_delete(id, key, modifiers)
            });
            list_box.add_controller(keys);
        }
    }
}

impl WatchCtx {
    /// Remapped delete for the selected row. Returns `Stop` when the row was
    /// removed, and `Proceed` when another handler should see the key.
    fn row_delete(
        &self,
        id: u64,
        key: gtk4::gdk::Key,
        modifiers: gtk4::gdk::ModifierType,
    ) -> glib::Propagation {
        let text_focus = keybinds::text_focus(&self.window);
        let bound = !text_focus
            && self.state.borrow().keybinds.matches(
                keybinds::Action::WatchlistDeleteSymbol,
                key,
                modifiers,
            );
        if bound {
            if self.state.borrow().selected_drawing.is_some() {
                tracing::debug!("watchlist delete deferred to drawing");
                return glib::Propagation::Proceed;
            }
            let selected = self
                .watches
                .borrow()
                .get(&id)
                .and_then(|ui| ui.list_box.selected_row());
            if let Some(row) = selected {
                let symbol = row.widget_name().to_string();
                if !symbol.is_empty() {
                    self.remove(id, &symbol);
                }
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    }

    pub(crate) fn toggle_list(&self, id: u64) {
        if self.selector_mode {
            self.select_list(id, true);
            return;
        }
        if self.selected.get() == id && self.right_open.get() {
            (self.close_right)();
            if let Some(ui) = self.watches.borrow().get(&id) {
                ui.rail_button.set_active(false);
            }
        } else {
            self.select_list(id, true);
        }
    }

    pub(crate) fn select_list(&self, id: u64, open: bool) {
        let found = {
            let state = self.state.borrow();
            state
                .watchlists
                .iter()
                .find(|list| list.id == id)
                .or_else(|| state.watchlists.first())
                .map(|list| (list.id, list.name.clone()))
        };
        let Some((id, name)) = found else {
            return;
        };
        let previous_id = self.selected.get();
        let previous_child = self.watch_body.visible_child();
        let target = self.watches.borrow().get(&id).map(|ui| ui.section.clone());
        let target_changed = match (&previous_child, &target) {
            (Some(current), Some(target)) => current != target.upcast_ref::<gtk4::Widget>(),
            _ => false,
        };
        let transition = if previous_id != id
            && target_changed
            && !self.dragging.get()
            && watchlist_motion::enabled(&self.state.borrow())
        {
            gtk4::StackTransitionType::SlideLeftRight
        } else {
            gtk4::StackTransitionType::None
        };
        self.selected.set(id);
        self.state.borrow_mut().layout.selected_list = name.clone();
        persist::schedule(&self.options, &self.state);
        let color = watchlist_color(id);
        self.header_dot.set_markup(&format!(
            "<span foreground=\"{color}\" size=\"large\">●</span>"
        ));
        if self.selector_mode {
            self.header_name.set_text(&name);
            self.picker.set_tooltip_text(Some(&format!(
                "Switch watchlist ({name})
Scroll to cycle lists"
            )));
        } else {
            self.header_label.set_text(&format!("Watchlists - {name}"));
        }
        self.add_ticker
            .set_tooltip_text(Some(&format!("Add the current chart symbol to {name}")));
        for (watch_id, ui) in self.watches.borrow().iter() {
            let active = *watch_id == id;
            ui.rail_button.set_active(active);
            if let Some(check) = ui.check.as_ref() {
                check.set_opacity(if active { 1.0 } else { 0.0 });
            }
        }
        self.selecting_list.set(true);
        if target.is_some() {
            self.watch_body
                .set_visible_child_full(&id.to_string(), transition);
        }
        let selected_symbol = self.state.borrow().selected.clone();
        select_symbol_rows(&selected_symbol, &self.watches, &self.rows);
        self.selecting_list.set(false);
        self.sync_symbol_group();
        if open {
            (self.open_right)();
        }
    }

    pub(crate) fn add_current(&self, list_id: u64) {
        let symbol = self.state.borrow().selected.clone();
        if symbol.is_empty() {
            return;
        }
        let (name, already) = {
            let mut state = self.state.borrow_mut();
            let Some(list) = state.watchlists.iter_mut().find(|list| list.id == list_id) else {
                return;
            };
            let already = list.symbols.iter().any(|value| value == &symbol);
            if !already {
                if list.symbols.len() >= ui_state::MAX_SYMBOLS_PER_LIST {
                    self.status.set_text(&format!(
                        "{} already has the maximum {} symbols.",
                        list.name,
                        ui_state::MAX_SYMBOLS_PER_LIST
                    ));
                    return;
                }
                list.symbols.push(symbol.clone());
            }
            (list.name.clone(), already)
        };
        if already {
            self.status
                .set_text(&format!("{symbol} is already in {name}"));
            return;
        }
        self.add_row(list_id, &symbol);
        self.sync();
        self.save();
        self.status.set_text(&format!("Added {symbol} to {name}"));
    }

    pub(crate) fn remove(&self, list_id: u64, symbol: &str) {
        let removed = self
            .rows
            .borrow_mut()
            .remove(&(list_id, symbol.to_string()));
        if let Some(entry) = removed {
            self.column_header
                .set_symbol_grouped(&entry.symbol_label, false);
            if let Some(ui) = self.watches.borrow().get(&list_id) {
                ui.list_box.remove(&entry.row);
            }
        }
        self.sync_symbol_group();
        let (name, empty) = {
            let mut state = self.state.borrow_mut();
            let Some(list) = state.watchlists.iter_mut().find(|list| list.id == list_id) else {
                return;
            };
            list.symbols.retain(|value| value != symbol);
            (list.name.clone(), list.symbols.is_empty())
        };
        if let Some(ui) = self.watches.borrow().get(&list_id) {
            ui.empty_label.set_visible(empty);
        }
        self.sync();
        self.save();
        self.status
            .set_text(&format!("Removed {symbol} from {name}"));
    }

    fn restore_manual(&self) {
        let manual = watch_sort::WatchSort {
            field: watch_sort::WatchSortField::Manual,
            descending: self.state.borrow().watch_sort.descending,
        };
        watch_sort_ui::set_sort_immediate(self, manual);
    }

    pub(crate) fn move_row(&self, list_id: u64, from: &str, to: &str) {
        self.restore_manual();
        if from == to {
            return;
        }
        let position = {
            let mut state = self.state.borrow_mut();
            let Some(list) = state.watchlists.iter_mut().find(|list| list.id == list_id) else {
                return;
            };
            if !reorder_symbols(&mut list.symbols, from, to) {
                return;
            }
            list.symbols
                .iter()
                .position(|value| value == from)
                .unwrap_or(0)
        };
        let removed = self.rows.borrow_mut().remove(&(list_id, from.to_string()));
        let Some(entry) = removed else {
            return;
        };
        let was_selected = entry.row.is_selected();
        if let Some(ui) = self.watches.borrow().get(&list_id) {
            ui.list_box.remove(&entry.row);
            ui.list_box.insert(&entry.row, position as i32);
            if was_selected {
                ui.list_box.select_row(Some(&entry.row));
            }
        }
        self.rows
            .borrow_mut()
            .insert((list_id, from.to_string()), entry);
        watch_sort_ui::invalidate(&self.watches);
        self.sync();
        self.save();
    }

    pub(crate) fn name_taken(&self, name: &str, except: Option<u64>) -> bool {
        self.state
            .borrow()
            .watchlists
            .iter()
            .any(|list| Some(list.id) != except && list.name.eq_ignore_ascii_case(name))
    }

    /// The "New watchlist" button used by the side rail and the selector menu.
    pub(crate) fn new_list_button(&self, selector: bool) -> Button {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("rail-button");
        button.set_tooltip_text(Some("New watchlist"));
        if selector {
            button.add_css_class("tv-new-list");
            let row = gtk4::Box::new(Orientation::Horizontal, 8);
            row.set_valign(gtk4::Align::Center);
            let icon = Image::from_icon_name("list-add-symbolic");
            icon.add_css_class("watch-new-icon");
            crate::gui::ui_scale::pixel_size(&icon, 14);
            let icon_slot = gtk4::Box::new(Orientation::Horizontal, 0);
            crate::gui::ui_scale::size_request(&icon_slot, 18, -1);
            icon_slot.set_halign(gtk4::Align::Center);
            icon_slot.append(&icon);
            let label = Label::new(Some("New watchlist"));
            label.set_xalign(0.0);
            row.append(&icon_slot);
            row.append(&label);
            button.set_child(Some(&row));
        } else {
            button.set_icon_name("list-add-symbolic");
        }
        let ctx = self.clone();
        button.connect_clicked(move |_| ctx.create_list());
        button
    }

    pub(crate) fn create_list(&self) {
        let existing = self
            .state
            .borrow()
            .watchlists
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
            ctx.state.borrow_mut().watchlists.push(list.clone());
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
            .watchlists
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
                if let Some(list) = state.watchlists.iter_mut().find(|list| list.id == id) {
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
            .watchlists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
        else {
            return;
        };
        let ctx = self.clone();
        confirm_delete_watchlist(&self.window, &name, Rc::new(move || ctx.delete(id)));
    }

    pub(crate) fn delete(&self, id: u64) {
        let name = self
            .state
            .borrow()
            .watchlists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
            .unwrap_or_default();
        let keys = self
            .rows
            .borrow()
            .keys()
            .filter(|(list_id, _)| *list_id == id)
            .cloned()
            .collect::<Vec<_>>();
        for ((list_id, _), entry) in self.rows.borrow().iter() {
            if *list_id == id {
                self.column_header
                    .set_symbol_grouped(&entry.symbol_label, false);
            }
        }
        {
            let mut rows = self.rows.borrow_mut();
            for key in keys {
                rows.remove(&key);
            }
        }
        if let Some(ui) = self.watches.borrow_mut().remove(&id) {
            self.watch_body.remove(&ui.section);
            self.rail_entries.remove(&ui.rail_button);
        }
        self.sync_symbol_group();
        let mut fresh = None;
        {
            let mut state = self.state.borrow_mut();
            state.watchlists.retain(|list| list.id != id);
            if state.watchlists.is_empty() {
                let fresh_id = self.next_id.get();
                self.next_id.set(fresh_id + 1);
                let list = ui_state::Watchlist::new(fresh_id, "Main", Vec::new());
                state.watchlists.push(list.clone());
                fresh = Some(list);
            }
        }
        if let Some(list) = fresh {
            self.add_section(&list);
        }
        let next = {
            let selected = self.selected.get();
            let state = self.state.borrow();
            state
                .watchlists
                .iter()
                .find(|list| list.id == selected)
                .or_else(|| state.watchlists.first())
                .map(|list| list.id)
        };
        if let Some(next) = next {
            self.select_list(next, false);
        }
        self.sync();
        self.save();
        self.status.set_text(&format!("Deleted watchlist {name}"));
    }
}

pub(crate) fn sync_watchlist(state: &Rc<RefCell<AppState>>) {
    let (mut symbols, selected, commands) = {
        let state = state.borrow();
        (
            watchlist_union(&state.watchlists),
            state.selected.clone(),
            state.commands.clone(),
        )
    };
    // The chart symbol may not be on a watchlist, but the chart still needs
    // its snapshot price for the extended-hours line and the watchlist bases.
    if !symbols.contains(&selected) {
        symbols.push(selected);
    }
    let _ = commands.try_send(Command::SetWatchlist { symbols });
}

pub(crate) use super::watchlist_rows::{
    activate_symbol, apply_symbol, select_symbol_rows, watchlist_union,
};
