//! Pane restore and toggle actions, kept out of the main layout module.

use super::*;

/// Remember the window geometry when the user closes it.
pub(crate) fn install_close_capture(
    window: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    commands: &async_channel::Sender<Command>,
) {
    let commands = commands.clone();
    let options = options.clone();
    let st = state.clone();
    window.connect_close_request(move |window| {
        {
            let mut state = st.borrow_mut();
            state.layout.window_maximized = window.is_maximized();
            if !window.is_maximized() && !window.is_fullscreen() {
                // The surface size matches what the window was restored with;
                // GtkWindow::width() can differ by the frame.
                match window.surface() {
                    Some(surface) => {
                        state.layout.window_width = surface.width();
                        state.layout.window_height = surface.height();
                    }
                    None => {
                        state.layout.window_width = window.width();
                        state.layout.window_height = window.height();
                    }
                }
            }
        }
        persist::cancel_scheduled();
        persist(&options, &st);
        let _ = commands.try_send(Command::Stop);
        glib::Propagation::Proceed
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_restore(
    tradingview: bool,
    outer_paned: &gtk4::Paned,
    inner_paned: &gtk4::Paned,
    table_panel: &gtk4::Box,
    table_stack: &Stack,
    detail_button: &Button,
    table_header: &gtk4::Box,
    table_tab: &Rc<StdCell<TableTab>>,
    left_open: &Rc<StdCell<bool>>,
    right_open: &Rc<StdCell<bool>>,
    left_width: &Rc<StdCell<i32>>,
    right_width: &Rc<StdCell<i32>>,
    bottom_height: &Rc<StdCell<i32>>,
    positions_tab: &ToggleButton,
    orders_tab: &ToggleButton,
    positions_content: &gtk4::Box,
    orders_content: &gtk4::Box,
    watch_panel: &gtk4::Box,
    watch_scroll: &gtk4::ScrolledWindow,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    selected_watch_id: &Rc<StdCell<u64>>,
    restored: &Rc<StdCell<bool>>,
    saved_scroll: i32,
) -> Rc<dyn Fn()> {
    let paned = outer_paned.clone();
    let inner = inner_paned.clone();
    let table = table_panel.clone();
    let stack = table_stack.clone();
    let detail = detail_button.clone();
    let header = table_header.clone();
    let watch = watch_panel.clone();
    let positions = positions_tab.clone();
    let orders = orders_tab.clone();
    let tab = table_tab.clone();
    let table_open = left_open.clone();
    let watch_open = right_open.clone();
    let left_w = left_width.clone();
    let right_w = right_width.clone();
    let bottom_h = bottom_height.clone();
    let positions_content = positions_content.clone();
    let orders_content = orders_content.clone();
    let scroll = watch_scroll.clone();
    let watches = watches.clone();
    let selected = selected_watch_id.clone();
    let live = restored.clone();
    Rc::new(move || {
        if tradingview {
            let open = table_open.get();
            stack.set_visible(open);
            detail.set_visible(open);
            positions.set_active(open && tab.get() == TableTab::Positions);
            orders.set_active(open && tab.get() == TableTab::Orders);
            let target = if open {
                paned
                    .height()
                    .saturating_sub(bottom_h.get().max(1))
                    .max(220)
                    .min(paned.height())
            } else {
                paned.height().saturating_sub(header.height().max(1))
            };
            paned.set_position(target);
        } else if table_open.get() {
            table.set_visible(true);
            paned.remove_css_class("left-collapsed");
            positions_content.set_width_request(left_w.get().max(1));
            orders_content.set_width_request(left_w.get().max(1));
            paned.set_position(left_w.get().max(1));
            positions.set_active(tab.get() == TableTab::Positions);
            orders.set_active(tab.get() == TableTab::Orders);
        } else {
            table.set_visible(false);
            paned.add_css_class("left-collapsed");
            positions.set_active(false);
            orders.set_active(false);
            paned.set_position(0);
        }

        if watch_open.get() {
            watch.set_visible(true);
            inner.remove_css_class("right-collapsed");
            let base = (inner.width() - PANED_HANDLE_WIDTH).max(0);
            inner.set_position((base - right_w.get().max(1)).max(0));
        } else {
            watch.set_visible(false);
            inner.add_css_class("right-collapsed");
            inner.set_position(inner.width());
        }

        let apply_scroll: Rc<dyn Fn() -> bool> = {
            let scroll = scroll.clone();
            let watches = watches.clone();
            let selected = selected.clone();
            Rc::new(move || {
                let adjustment = scroll.vadjustment();
                let page = adjustment.page_size();
                if page <= 0.0 || adjustment.upper() <= page {
                    return false;
                }
                let max = (adjustment.upper() - page).max(adjustment.lower());
                let mut value = f64::from(saved_scroll).clamp(adjustment.lower(), max);
                if let (Some(row), Some(body)) = (
                    watches
                        .borrow()
                        .get(&selected.get())
                        .and_then(|ui| ui.list_box.selected_row()),
                    scroll.child(),
                ) {
                    if let Some(bounds) = row.compute_bounds(&body) {
                        let top = f64::from(bounds.y());
                        let bottom = top + f64::from(bounds.height());
                        if top < value || bottom > value + page {
                            value = (top - 4.0).clamp(adjustment.lower(), max);
                        }
                    }
                }
                adjustment.set_value(value);
                true
            })
        };
        if !apply_scroll() {
            glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                apply_scroll();
            });
        }
        live.set(true);
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_toggle_table(
    window: &ApplicationWindow,
    positions_list: &ListBox,
    orders_list: &ListBox,
    positions_tab: &ToggleButton,
    orders_tab: &ToggleButton,
    table_tab: &Rc<StdCell<TableTab>>,
    is_open: &Rc<StdCell<bool>>,
    open: &Rc<dyn Fn(TableTab)>,
    close: &Rc<dyn Fn()>,
) -> Rc<dyn Fn() -> glib::Propagation> {
    let positions_list = positions_list.clone();
    let orders_list = orders_list.clone();
    let positions_tab = positions_tab.clone();
    let orders_tab = orders_tab.clone();
    let table_tab = table_tab.clone();
    let open = open.clone();
    let close = close.clone();
    let is_open = is_open.clone();
    let window = window.clone();
    Rc::new(move || {
        let focus = gtk4::prelude::GtkWindowExt::focus(&window);
        let focused = positions_list.has_focus()
            || orders_list.has_focus()
            || focus.as_ref().is_some_and(|widget| {
                widget.is_ancestor(&positions_list) || widget.is_ancestor(&orders_list)
            });
        if is_open.get() && focused {
            close();
            match table_tab.get() {
                TableTab::Positions => positions_tab.grab_focus(),
                TableTab::Orders => orders_tab.grab_focus(),
            };
        } else {
            let tab = table_tab.get();
            open(tab);
            let list = match tab {
                TableTab::Positions => positions_list.clone(),
                TableTab::Orders => orders_list.clone(),
            };
            glib::idle_add_local_once(move || {
                list.grab_focus();
            });
        }
        glib::Propagation::Stop
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_toggle_watchlist(
    window: &ApplicationWindow,
    watch_panel: &gtk4::Box,
    right_open: &Rc<StdCell<bool>>,
    open: &Rc<dyn Fn()>,
    close: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    selected_watch_id: &Rc<StdCell<u64>>,
) -> Rc<dyn Fn() -> glib::Propagation> {
    let window = window.clone();
    let watch_panel = watch_panel.clone();
    let right_open = right_open.clone();
    let open = open.clone();
    let close = close.clone();
    let watches = watches.clone();
    let selected = selected_watch_id.clone();
    Rc::new(move || {
        let focused = watch_panel.has_focus()
            || gtk4::prelude::GtkWindowExt::focus(&window)
                .is_some_and(|widget| widget.is_ancestor(&watch_panel));
        if right_open.get() && focused {
            close();
            if let Some(ui) = watches.borrow().get(&selected.get()) {
                ui.rail_button.grab_focus();
            }
        } else {
            open();
        }
        glib::Propagation::Stop
    })
}
