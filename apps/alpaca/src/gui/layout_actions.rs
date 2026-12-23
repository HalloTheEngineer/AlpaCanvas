//! Pane restore and toggle actions, kept out of the main layout module.

use super::*;

/// Persist pane geometry, including the final watchlist width at close.
pub(crate) fn install_persistence(
    window: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    commands: &async_channel::Sender<Command>,
    watch_panel: &gtk4::Box,
    watch_open: &Rc<StdCell<bool>>,
    restored: &Rc<StdCell<bool>>,
) {
    let commands = commands.clone();
    let close_options = options.clone();
    let close_state = state.clone();
    let close_panel = watch_panel.clone();
    let close_open = watch_open.clone();
    let close_restored = restored.clone();
    window.connect_close_request(move |window| {
        {
            let mut state = close_state.borrow_mut();
            if close_restored.get() && close_open.get() && close_panel.is_mapped() {
                let width = close_panel.width();
                if width > 0 {
                    state.layout.watch_width = width;
                }
            }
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
        persist(&close_options, &close_state);
        let _ = commands.try_send(Command::Stop);
        glib::Propagation::Proceed
    });
}

pub(crate) type RestoreActions = (Rc<dyn Fn()>, Rc<dyn Fn(bool)>, Rc<StdCell<bool>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TableVisibility {
    panel: bool,
    content: bool,
    detail: bool,
    tab_active: bool,
}

fn table_visibility(account_active: bool, table_open: bool, tradingview: bool) -> TableVisibility {
    if !account_active {
        return TableVisibility {
            panel: false,
            content: false,
            detail: false,
            tab_active: false,
        };
    }
    TableVisibility {
        panel: tradingview || table_open,
        content: !tradingview || table_open,
        detail: !tradingview || table_open,
        tab_active: table_open,
    }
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
    left_anim: &Rc<StdCell<u64>>,
    left_animating: &Rc<StdCell<bool>>,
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
) -> RestoreActions {
    let paned = outer_paned.clone();
    let inner = inner_paned.clone();
    let table = table_panel.clone();
    let stack = table_stack.clone();
    let detail = detail_button.clone();
    let header = table_header.clone();
    let watch = watch_panel.clone();
    let left_rail = positions_tab.parent();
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
    let token = left_anim.clone();
    let animating = left_animating.clone();
    let account_active = Rc::new(StdCell::new(false));

    let set_account_active: Rc<dyn Fn(bool)> = {
        let active_flag = account_active.clone();
        let paned = paned.clone();
        let table = table.clone();
        let stack = stack.clone();
        let detail = detail.clone();
        let header = header.clone();
        let left_rail = left_rail.clone();
        let positions = positions.clone();
        let orders = orders.clone();
        let tab = tab.clone();
        let table_open = table_open.clone();
        let left_w = left_w.clone();
        let bottom_h = bottom_h.clone();
        let positions_content = positions_content.clone();
        let orders_content = orders_content.clone();
        let token = token.clone();
        let animating = animating.clone();
        Rc::new(move |active| {
            active_flag.set(active);
            // Invalidate any open/close tween before applying the tab's state.
            token.set(token.get().wrapping_add(1));
            animating.set(false);
            paned.set_shrink_start_child(false);

            let visibility = table_visibility(active, table_open.get(), tradingview);
            if !tradingview {
                if let Some(rail) = &left_rail {
                    rail.set_visible(active);
                }
            }
            table.set_visible(visibility.panel);
            stack.set_visible(visibility.content);
            detail.set_visible(visibility.detail);
            positions.set_active(visibility.tab_active && tab.get() == TableTab::Positions);
            orders.set_active(visibility.tab_active && tab.get() == TableTab::Orders);

            if !active {
                paned.add_css_class("left-collapsed");
                paned.set_position(if tradingview { paned.height() } else { 0 });
                return;
            }

            if tradingview {
                paned.remove_css_class("left-collapsed");
                let target = if table_open.get() {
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
                paned.remove_css_class("left-collapsed");
                positions_content.set_width_request(left_w.get().max(1));
                orders_content.set_width_request(left_w.get().max(1));
                paned.set_position(left_w.get().max(1));
            } else {
                paned.add_css_class("left-collapsed");
                paned.set_position(0);
            }
        })
    };

    let restore_account = set_account_active.clone();
    let restore_active = account_active.clone();
    let restore = Rc::new(move || {
        restore_account(restore_active.get());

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
    });

    set_account_active(false);
    (restore, set_account_active, account_active)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TableToggle {
    Ignored,
    Open(TableTab),
    Close,
}

fn table_toggle(account_active: bool, is_open: bool, focused: bool, tab: TableTab) -> TableToggle {
    if !account_active {
        TableToggle::Ignored
    } else if is_open && focused {
        TableToggle::Close
    } else {
        TableToggle::Open(tab)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_toggle_table(
    window: &ApplicationWindow,
    positions_list: &ListBox,
    orders_list: &ListBox,
    positions_tab: &ToggleButton,
    orders_tab: &ToggleButton,
    table_tab: &Rc<StdCell<TableTab>>,
    account_active: &Rc<StdCell<bool>>,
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
    let account_active = account_active.clone();
    let window = window.clone();
    Rc::new(move || {
        let focus = gtk4::prelude::GtkWindowExt::focus(&window);
        let focused = positions_list.has_focus()
            || orders_list.has_focus()
            || focus.as_ref().is_some_and(|widget| {
                widget.is_ancestor(&positions_list) || widget.is_ancestor(&orders_list)
            });
        let tab = table_tab.get();
        match table_toggle(account_active.get(), is_open.get(), focused, tab) {
            TableToggle::Ignored => {}
            TableToggle::Close => {
                close();
                match tab {
                    TableTab::Positions => positions_tab.grab_focus(),
                    TableTab::Orders => orders_tab.grab_focus(),
                };
            }
            TableToggle::Open(tab) => {
                open(tab);
                let list = match tab {
                    TableTab::Positions => positions_list.clone(),
                    TableTab::Orders => orders_list.clone(),
                };
                glib::idle_add_local_once(move || {
                    list.grab_focus();
                });
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_hidden_outside_account_even_when_saved_open() {
        let hidden = TableVisibility {
            panel: false,
            content: false,
            detail: false,
            tab_active: false,
        };
        assert_eq!(table_visibility(false, true, false), hidden);
        assert_eq!(table_visibility(false, true, true), hidden);
        assert_eq!(table_visibility(false, false, false), hidden);
        assert_eq!(table_visibility(false, false, true), hidden);
    }

    #[test]
    fn table_shortcut_is_ignored_outside_account() {
        for open in [false, true] {
            for focused in [false, true] {
                assert_eq!(
                    table_toggle(false, open, focused, TableTab::Orders),
                    TableToggle::Ignored
                );
            }
        }
        assert_eq!(
            table_toggle(true, false, false, TableTab::Positions),
            TableToggle::Open(TableTab::Positions)
        );
        assert_eq!(
            table_toggle(true, true, false, TableTab::Orders),
            TableToggle::Open(TableTab::Orders)
        );
        assert_eq!(
            table_toggle(true, true, true, TableTab::Orders),
            TableToggle::Close
        );
    }

    #[test]
    fn account_table_visibility_preserves_look_and_open_state() {
        assert_eq!(
            table_visibility(true, false, false),
            TableVisibility {
                panel: false,
                content: true,
                detail: true,
                tab_active: false,
            }
        );
        assert_eq!(
            table_visibility(true, true, false),
            TableVisibility {
                panel: true,
                content: true,
                detail: true,
                tab_active: true,
            }
        );
        assert_eq!(
            table_visibility(true, false, true),
            TableVisibility {
                panel: true,
                content: false,
                detail: false,
                tab_active: false,
            }
        );
        assert_eq!(
            table_visibility(true, true, true),
            TableVisibility {
                panel: true,
                content: true,
                detail: true,
                tab_active: true,
            }
        );
    }
}
