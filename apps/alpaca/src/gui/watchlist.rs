//! watchlist.

use super::watchlist_dialogs::{confirm_delete_watchlist, prompt_watchlist_name};
use super::*;
use crate::gui::theme;

pub(crate) fn watchlist_color(id: u64) -> String {
    theme::series_hex(id as usize)
}

pub(crate) fn add_watch_row(
    list: &ListBox,
    list_id: u64,
    symbol: &str,
    on_remove: &RemoveWatch,
    on_move: &MoveWatch,
) -> WatchRow {
    let row = ListBoxRow::new();
    row.set_widget_name(symbol);
    row.add_css_class("watch-row");

    let grid = gtk4::Grid::new();
    grid.set_column_spacing(8);
    grid.set_row_spacing(1);
    grid.set_hexpand(true);
    grid.set_margin_top(6);
    grid.set_margin_bottom(6);
    grid.set_margin_start(10);
    grid.set_margin_end(8);

    let logo = logos::widget(symbol, 22);
    logo.set_valign(gtk4::Align::Center);

    let symbol_label = Label::new(Some(symbol));
    symbol_label.set_xalign(0.0);
    symbol_label.set_valign(gtk4::Align::Center);
    symbol_label.add_css_class("watch-symbol");
    symbol_label.set_ellipsize(pango::EllipsizeMode::End);
    symbol_label.set_max_width_chars(8);

    let price = Label::new(Some("—"));
    price.set_xalign(1.0);
    price.set_hexpand(true);
    price.add_css_class("watch-price");
    price.set_ellipsize(pango::EllipsizeMode::End);
    price.set_max_width_chars(10);

    let change = Label::new(None);
    change.set_xalign(1.0);
    change.add_css_class("watch-change");
    change.set_ellipsize(pango::EllipsizeMode::End);
    change.set_max_width_chars(18);

    grid.attach(&logo, 0, 0, 1, 2);
    grid.attach(&symbol_label, 1, 0, 1, 2);
    grid.attach(&price, 2, 0, 1, 1);
    grid.attach(&change, 2, 1, 1, 1);

    row.set_child(Some(&grid));
    list.append(&row);

    {
        let popover = gtk4::Popover::new();
        popover.set_parent(&row);
        popover.add_css_class("context-menu");
        let content = gtk4::Box::new(Orientation::Vertical, 2);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(6);
        content.set_margin_end(6);
        let remove = Button::with_label(&format!("Remove {symbol}"));
        remove.add_css_class("flat");
        remove.set_halign(gtk4::Align::Fill);
        let on_remove = on_remove.clone();
        let symbol_owned = symbol.to_string();
        let popover_for_click = popover.clone();
        remove.connect_clicked(move |_| {
            popover_for_click.popdown();
            on_remove(list_id, &symbol_owned);
        });
        content.append(&remove);
        popover.set_child(Some(&content));

        let gesture = gtk4::GestureClick::new();
        gesture.set_button(3);
        let popover_for_menu = popover.clone();
        gesture.connect_pressed(move |gesture, _, x, y| {
            if gesture.current_button() == 3 {
                popover_for_menu
                    .set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                popover_for_menu.popup();
            }
        });
        row.add_controller(gesture);
    }

    {
        let source = gtk4::DragSource::new();
        source.set_actions(gtk4::gdk::DragAction::MOVE);
        let drag_symbol = symbol.to_string();
        source.connect_prepare(move |_, _, _| {
            Some(gtk4::gdk::ContentProvider::for_value(
                &drag_symbol.to_value(),
            ))
        });
        row.add_controller(source);

        let target = gtk4::DropTarget::new(String::static_type(), gtk4::gdk::DragAction::MOVE);
        let target_symbol = symbol.to_string();
        let on_move = on_move.clone();
        let row_for_enter = row.clone();
        target.connect_enter(move |_, _, _| {
            row_for_enter.add_css_class("drop-target");
            gtk4::gdk::DragAction::MOVE
        });
        let row_for_leave = row.clone();
        target.connect_leave(move |_| {
            row_for_leave.remove_css_class("drop-target");
        });
        target.connect_drop(move |_, value, _, _| {
            if let Ok(source) = value.get::<String>() {
                if source != target_symbol {
                    on_move(list_id, &source, &target_symbol);
                    return true;
                }
            }
            false
        });
        row.add_controller(target);
    }

    WatchRow {
        row,
        symbol: symbol.to_string(),
        price,
        change,
    }
}

#[derive(Clone)]
pub(crate) struct WatchCtx {
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    pub(crate) rows: WatchRows,
    pub(crate) watch_body: gtk4::Box,
    pub(crate) rail_entries: gtk4::Box,
    pub(crate) options: ResolveOptions,
    pub(crate) status: Label,
    pub(crate) window: ApplicationWindow,
    pub(crate) next_id: Rc<StdCell<u64>>,
    pub(crate) selected: Rc<StdCell<u64>>,
    pub(crate) header_dot: Label,
    pub(crate) header_label: Label,
    pub(crate) add_ticker: Button,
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
        let entry = add_watch_row(&list_box, list_id, symbol, &on_remove, &on_move);
        self.rows
            .borrow_mut()
            .insert((list_id, symbol.to_string()), entry);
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

        let empty_label = Label::new(Some("No symbols"));
        empty_label.add_css_class("watch-empty");
        empty_label.set_xalign(0.0);
        empty_label.set_visible(list.symbols.is_empty());

        let section = gtk4::Box::new(Orientation::Vertical, 0);
        section.add_css_class("watch-section");
        section.append(&empty_label);
        section.append(&list_box);
        let selected = self.selected.get();
        section.set_visible(list.id == selected);
        self.watch_body.append(&section);

        let color = watchlist_color(list.id);
        let dot = Label::new(None);
        dot.set_markup(&format!(
            "<span foreground=\"{color}\" size=\"large\">●</span>"
        ));
        let rail_button = ToggleButton::new();
        rail_button.add_css_class("rail-button");
        rail_button.add_css_class("watch-rail-button");
        rail_button.set_child(Some(&dot));
        rail_button.set_tooltip_text(Some(&list.name));
        rail_button.set_active(list.id == selected);
        {
            let ctx = self.clone();
            let id = list.id;
            rail_button.connect_clicked(move |_| ctx.toggle_list(id));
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
        self.rail_entries.append(&rail_button);

        self.watches.borrow_mut().insert(
            list.id,
            WatchListUi {
                list_box: list_box.clone(),
                section,
                empty_label,
                rail_button,
            },
        );

        for symbol in &list.symbols {
            self.add_row(list.id, symbol);
        }

        {
            let ctx = self.clone();
            list_box.connect_row_selected(move |_, row| {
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

        {
            let ctx = self.clone();
            let id = list.id;
            let keys = gtk4::EventControllerKey::new();
            keys.connect_key_pressed(move |_, key, _, modifiers| {
                let text_focus = keybinds::text_focus(&ctx.window);
                let bound = !text_focus
                    && ctx.state.borrow().keybinds.matches(
                        keybinds::Action::WatchlistDeleteSymbol,
                        key,
                        modifiers,
                    );
                if bound {
                    if ctx.state.borrow().selected_drawing.is_some() {
                        tracing::debug!("watchlist delete deferred to drawing");
                        return glib::Propagation::Proceed;
                    }
                    let selected = ctx
                        .watches
                        .borrow()
                        .get(&id)
                        .and_then(|ui| ui.list_box.selected_row());
                    if let Some(row) = selected {
                        let symbol = row.widget_name().to_string();
                        if !symbol.is_empty() {
                            ctx.remove(id, &symbol);
                        }
                        return glib::Propagation::Stop;
                    }
                }
                glib::Propagation::Proceed
            });
            list_box.add_controller(keys);
        }
    }

    pub(crate) fn toggle_list(&self, id: u64) {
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
        self.selected.set(id);
        let color = watchlist_color(id);
        self.header_dot.set_markup(&format!(
            "<span foreground=\"{color}\" size=\"large\">●</span>"
        ));
        self.header_label.set_text(&format!("Watchlists - {name}"));
        self.add_ticker
            .set_tooltip_text(Some(&format!("Add the current chart symbol to {name}")));
        for (watch_id, ui) in self.watches.borrow().iter() {
            let active = *watch_id == id;
            ui.section.set_visible(active);
            ui.rail_button.set_active(active);
        }
        if open {
            (self.open_right)();
        }
        let commands = self.state.borrow().commands.clone();
        let _ = commands.try_send(Command::RefreshQuotes);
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
            if let Some(ui) = self.watches.borrow().get(&list_id) {
                ui.list_box.remove(&entry.row);
            }
        }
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

    pub(crate) fn move_row(&self, list_id: u64, from: &str, to: &str) {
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

pub(crate) use super::watchlist_rows::{select_symbol_rows, watchlist_union};

pub(crate) fn apply_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    options: &ResolveOptions,
) {
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    ensure_chart();
    let mut st = state.borrow_mut();
    if st.selected == symbol {
        return;
    }
    st.selected = symbol.clone();
    st.offset = 0;
    st.price_range = None;
    st.measure = None;
    st.drawing_draft = None;
    st.selected_drawing = None;
    st.drawing_undo.clear();
    st.drawing_redo.clear();
    st.loading = true;
    let timeframe = st.timeframe;
    let _ = st.commands.try_send(Command::Select {
        symbol: symbol.clone(),
        timeframe,
    });
    drop(st);
    sync_watchlist(state);
    symbol_label.set_text(&symbol);
    symbol_label.set_tooltip_text(Some(&symbol));
    chart.queue_draw();
    persist(options, state);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn activate_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
    options: &ResolveOptions,
) {
    apply_symbol(symbol, state, symbol_label, chart, ensure_chart, options);
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    select_symbol_rows(&symbol, watches, rows);
}
