//! Main chart/table panes, side rails, shell, and error page.

use super::*;

pub(crate) struct LayoutParts {
    pub(crate) stack: Stack,
    pub(crate) error_body: Label,
    pub(crate) positions_list: ListBox,
    pub(crate) orders_list: ListBox,
    pub(crate) positions_tab: ToggleButton,
    pub(crate) orders_tab: ToggleButton,
    pub(crate) table_title: Label,
    pub(crate) table_tab: Rc<StdCell<TableTab>>,
    pub(crate) refresh_search: Rc<dyn Fn()>,
    pub(crate) toggle_table: Rc<dyn Fn() -> glib::Propagation>,
    pub(crate) toggle_watchlist: Rc<dyn Fn() -> glib::Propagation>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_layout(
    state: &Rc<RefCell<AppState>>,
    window: &ApplicationWindow,
    borderless: bool,
    chart_stack: &Stack,
    performance: &PerformanceWidgets,
    view_box: &gtk4::Box,
    price_controls: &gtk4::Box,
    equity_controls: &gtk4::Box,
    spacer: &gtk4::Box,
    hint: &Label,
    watch_panel: &gtk4::Box,
    watch_rail_entries: &gtk4::Box,
    watch_selector: &gtk4::MenuButton,
    watch_selector_body: &gtk4::Box,
    draw_rail: &gtk4::Box,
    look: ui_state::Look,
    right_open: &Rc<StdCell<bool>>,
    open_right_slot: &OpenRightSlot,
    close_right_slot: &OpenRightSlot,
    watch_ctx: &WatchCtx,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    selected_watch_id: &Rc<StdCell<u64>>,
    status: &Label,
    strip: &gtk4::Box,
    ensure_chart: &Rc<dyn Fn()>,
    symbol_label: &Label,
    chart: &DrawingArea,
    options: &ResolveOptions,
    rows: &WatchRows,
    focus_watch: &Rc<dyn Fn()>,
    refresh_stack: &Stack,
    refresh_spinner: &gtk4::Spinner,
    refresh: &Button,
    topbar: &gtk4::Box,
    search: &gtk4::Entry,
    sign_in: &Button,
    settings_button: &Button,
    devtools_button: &Button,
) -> LayoutParts {
    let chart_stack = chart_stack.clone();
    let view_box = view_box.clone();
    let price_controls = price_controls.clone();
    let equity_controls = equity_controls.clone();
    let spacer = spacer.clone();
    let hint = hint.clone();
    let watch_panel = watch_panel.clone();
    let watch_rail_entries = watch_rail_entries.clone();
    let watch_selector = watch_selector.clone();
    let watch_selector_body = watch_selector_body.clone();
    let draw_rail = draw_rail.clone();
    let status = status.clone();
    let strip = strip.clone();
    let symbol_label = symbol_label.clone();
    let chart = chart.clone();
    let refresh_stack = refresh_stack.clone();
    let refresh_spinner = refresh_spinner.clone();
    let refresh = refresh.clone();
    let topbar = topbar.clone();
    let search = search.clone();
    let sign_in = sign_in.clone();
    let settings_button = settings_button.clone();
    let devtools_button = devtools_button.clone();
    let tradingview = look == ui_state::Look::TradingView;

    let toolbar = gtk4::Box::new(Orientation::Horizontal, 6);
    toolbar.set_margin_top(8);
    toolbar.set_margin_bottom(4);
    toolbar.set_margin_start(8);
    toolbar.set_margin_end(8);
    toolbar.append(&view_box);
    toolbar.append(&price_controls);
    toolbar.append(&equity_controls);
    toolbar.append(&spacer);
    toolbar.append(&hint);

    let chart_panel = gtk4::Box::new(Orientation::Vertical, 0);
    chart_panel.add_css_class("chart-panel");
    toolbar.add_css_class("chart-toolbar");
    hint.add_css_class("chart-hint");
    chart_panel.append(&toolbar);
    chart_panel.append(&chart_stack);
    chart_panel.append(&performance.panel);

    let table_pane::TablePane {
        panel: table_panel,
        stack: table_stack,
        header: table_header,
        title: table_title,
        positions_tab,
        orders_tab,
        detail_button,
        positions_list,
        orders_list,
        positions_content,
        orders_content,
    } = table_pane::build(state, window, tradingview);

    let table_tab = Rc::new(StdCell::new(TableTab::Positions));

    let left_width = Rc::new(StdCell::new(LEFT_PANEL_DEFAULT));
    let right_width = Rc::new(StdCell::new(RIGHT_PANEL_DEFAULT));
    let bottom_height = Rc::new(StdCell::new(BOTTOM_PANEL_DEFAULT));
    let left_anim = Rc::new(StdCell::new(0u64));
    let right_anim = Rc::new(StdCell::new(0u64));
    let left_animating = Rc::new(StdCell::new(false));
    let right_animating = Rc::new(StdCell::new(false));
    let left_open = Rc::new(StdCell::new(false));

    chart_panel.set_hexpand(true);
    chart_panel.set_size_request(CHART_MIN_WIDTH, -1);

    let inner_paned = Paned::new(Orientation::Horizontal);
    inner_paned.add_css_class("content-paned");
    inner_paned.set_start_child(Some(&chart_panel));
    inner_paned.set_end_child(Some(&watch_panel));
    inner_paned.set_resize_start_child(true);
    inner_paned.set_resize_end_child(false);
    inner_paned.set_shrink_start_child(false);
    inner_paned.set_shrink_end_child(false);
    inner_paned.set_vexpand(true);
    inner_paned.set_hexpand(true);

    let outer_paned = Paned::new(if tradingview {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    });
    outer_paned.add_css_class("content-paned");
    if tradingview {
        outer_paned.set_start_child(Some(&inner_paned));
        outer_paned.set_end_child(Some(&table_panel));
        outer_paned.set_position(500);
        outer_paned.set_resize_start_child(true);
        outer_paned.set_resize_end_child(false);
        outer_paned.set_shrink_start_child(false);
        outer_paned.set_shrink_end_child(true);
        table_panel.add_css_class("tv-bottom-panel");
        table_panel.set_visible(true);
        left_open.set(true);
    } else {
        outer_paned.set_start_child(Some(&table_panel));
        outer_paned.set_end_child(Some(&inner_paned));
        outer_paned.set_position(0);
        outer_paned.set_resize_start_child(false);
        outer_paned.set_resize_end_child(true);
        outer_paned.set_shrink_start_child(false);
        outer_paned.set_shrink_end_child(false);
        table_panel.set_visible(false);
        outer_paned.add_css_class("left-collapsed");
    }
    outer_paned.set_vexpand(true);
    outer_paned.set_hexpand(true);

    watch_panel.set_visible(tradingview);
    if tradingview {
        inner_paned.remove_css_class("right-collapsed");
    } else {
        inner_paned.add_css_class("right-collapsed");
    }

    {
        let open = right_open.clone();
        let animating = right_animating.clone();
        inner_paned.connect_max_position_notify(move |paned| {
            if !open.get() && !animating.get() {
                paned.set_position(paned.width());
            }
        });
    }
    {
        let open = right_open.clone();
        inner_paned.connect_map(move |paned| {
            if !open.get() {
                paned.set_position(paned.width());
            }
        });
    }
    {
        let open = left_open.clone();
        let animating = left_animating.clone();
        let pane = table_panel.clone();
        let width = left_width.clone();
        let height = bottom_height.clone();
        let positions = positions_content.clone();
        let orders = orders_content.clone();
        outer_paned.connect_position_notify(move |paned| {
            if open.get() && !animating.get() && pane.is_visible() {
                if tradingview {
                    let table = paned.height().saturating_sub(paned.position()).max(1);
                    height.set(table);
                } else {
                    let value = paned.position().max(1);
                    width.set(value);
                    positions.set_width_request(value);
                    orders.set_width_request(value);
                }
            }
        });
    }
    if tradingview {
        let open = left_open.clone();
        let height = bottom_height.clone();
        let header = table_header.clone();
        outer_paned.connect_max_position_notify(move |paned| {
            let target = if open.get() {
                paned
                    .height()
                    .saturating_sub(height.get().max(1))
                    .max(220)
                    .min(paned.height())
            } else {
                paned.height().saturating_sub(header.height().max(1))
            };
            paned.set_position(target);
        });
    }
    {
        let open = right_open.clone();
        let animating = right_animating.clone();
        let pane = watch_panel.clone();
        let width = right_width.clone();
        inner_paned.connect_position_notify(move |paned| {
            if open.get() && !animating.get() && pane.is_visible() {
                let _ = &paned;
                let pane = pane.clone();
                let width = width.clone();
                glib::idle_add_local_once(move || {
                    if pane.is_visible() {
                        let actual = pane.width();
                        if actual > 0 {
                            width.set(actual);
                        }
                    }
                });
            }
        });
    }

    let set_table_tab: Rc<dyn Fn(TableTab)> = Rc::new({
        let stack = table_stack.clone();
        let tab = table_tab.clone();
        let title = table_title.clone();
        let state = state.clone();
        move |next| {
            tab.set(next);
            stack.set_visible_child_name(next.page());
            let count = {
                let state = state.borrow();
                match next {
                    TableTab::Positions => state.positions.len(),
                    TableTab::Orders => state.orders.len(),
                }
            };
            title.set_text(&format!("{} ({count})", next.title()));
        }
    });

    let close_left: Rc<dyn Fn()> = Rc::new({
        let paned = outer_paned.clone();
        let pane = table_panel.clone();
        let token = left_anim.clone();
        let open = left_open.clone();
        let animating = left_animating.clone();
        let positions = positions_tab.clone();
        let orders = orders_tab.clone();
        let stack = table_stack.clone();
        let detail = detail_button.clone();
        let header = table_header.clone();
        move || {
            if !open.get() {
                return;
            }
            open.set(false);
            positions.set_active(false);
            orders.set_active(false);
            if tradingview {
                stack.set_visible(false);
                detail.set_visible(false);
                paned.remove_css_class("left-collapsed");
                let target = paned.height().saturating_sub(header.height().max(1));
                paned.set_position(target);
                return;
            }
            animating.set(true);
            paned.remove_css_class("left-collapsed");
            paned.set_shrink_start_child(true);
            let from = paned.position();
            let paned_done = paned.clone();
            let pane = pane.clone();
            let animating = animating.clone();
            animate_paned_position(&paned, &token, from, 0, move || {
                pane.set_visible(false);
                paned_done.add_css_class("left-collapsed");
                paned_done.set_shrink_start_child(false);
                paned_done.set_position(0);
                animating.set(false);
            });
        }
    });

    let open_left: Rc<dyn Fn(TableTab)> = Rc::new({
        let paned = outer_paned.clone();
        let pane = table_panel.clone();
        let token = left_anim.clone();
        let open = left_open.clone();
        let animating = left_animating.clone();
        let width = left_width.clone();
        let height = bottom_height.clone();
        let positions = positions_tab.clone();
        let orders = orders_tab.clone();
        let positions_content = positions_content.clone();
        let orders_content = orders_content.clone();
        let stack = table_stack.clone();
        let detail = detail_button.clone();
        move |tab| {
            if !open.get() {
                open.set(true);
                if tradingview {
                    pane.set_visible(true);
                    stack.set_visible(true);
                    detail.set_visible(true);
                    paned.remove_css_class("left-collapsed");
                    let target = paned
                        .height()
                        .saturating_sub(height.get().max(1))
                        .max(220)
                        .min(paned.height());
                    paned.set_position(target);
                } else {
                    animating.set(true);
                    pane.set_visible(true);
                    paned.remove_css_class("left-collapsed");
                    paned.set_shrink_start_child(true);
                    paned.set_position(0);
                    let target = width.get().max(1);
                    positions_content.set_width_request(target);
                    orders_content.set_width_request(target);
                    let paned_done = paned.clone();
                    let animating = animating.clone();
                    animate_paned_position(&paned, &token, 0, target, move || {
                        paned_done.set_shrink_start_child(false);
                        animating.set(false);
                    });
                }
            }
            positions.set_active(tab == TableTab::Positions);
            orders.set_active(tab == TableTab::Orders);
        }
    });

    let toggle_left: Rc<dyn Fn(TableTab)> = Rc::new({
        let open = left_open.clone();
        let current = table_tab.clone();
        let set_tab = set_table_tab.clone();
        let open_left = open_left.clone();
        let close_left = close_left.clone();
        let positions = positions_tab.clone();
        let orders = orders_tab.clone();
        let positions_list = positions_list.clone();
        let orders_list = orders_list.clone();
        move |next| {
            if open.get() && current.get() == next {
                close_left();
                if next == TableTab::Positions {
                    positions.grab_focus();
                } else {
                    orders.grab_focus();
                }
                return;
            }
            set_tab(next);
            open_left(next);
            let list = if next == TableTab::Positions {
                positions_list.clone()
            } else {
                orders_list.clone()
            };
            glib::idle_add_local_once(move || {
                list.grab_focus();
            });
        }
    });
    {
        let toggle = toggle_left.clone();
        positions_tab.connect_clicked(move |_| toggle(TableTab::Positions));
    }
    {
        let toggle = toggle_left.clone();
        orders_tab.connect_clicked(move |_| toggle(TableTab::Orders));
    }

    let focus_first_watch: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let watches = watches.clone();
        let selected = selected_watch_id.clone();
        move || {
            let id = {
                let state = state.borrow();
                let wanted = selected.get();
                state
                    .watchlists
                    .iter()
                    .find(|list| list.id == wanted)
                    .or_else(|| state.watchlists.first())
                    .map(|list| list.id)
            };
            if let Some(id) = id {
                if let Some(ui) = watches.borrow().get(&id) {
                    ui.list_box.grab_focus();
                }
            }
        }
    });

    let close_right: Rc<dyn Fn()> = Rc::new({
        let paned = inner_paned.clone();
        let pane = watch_panel.clone();
        let token = right_anim.clone();
        let open = right_open.clone();
        let animating = right_animating.clone();
        let width = right_width.clone();
        move || {
            if !open.get() {
                return;
            }
            let actual = pane.width().max(width.get()).max(1);
            width.set(actual);
            open.set(false);
            animating.set(true);
            paned.remove_css_class("right-collapsed");
            paned.set_shrink_end_child(true);
            let paned_done = paned.clone();
            let pane = pane.clone();
            let animating = animating.clone();
            animate_pane_width(&paned, &token, actual, 0, move || {
                pane.set_visible(false);
                paned_done.add_css_class("right-collapsed");
                paned_done.set_shrink_end_child(false);
                paned_done.set_position(paned_done.width());
                animating.set(false);
            });
        }
    });

    let open_right: Rc<dyn Fn()> = Rc::new({
        let paned = inner_paned.clone();
        let pane = watch_panel.clone();
        let token = right_anim.clone();
        let open = right_open.clone();
        let animating = right_animating.clone();
        let width = right_width.clone();
        move || {
            if open.get() {
                let focus = focus_first_watch.clone();
                glib::idle_add_local_once(move || focus());
                return;
            }
            open.set(true);
            animating.set(true);
            pane.set_visible(true);
            paned.remove_css_class("right-collapsed");
            paned.set_shrink_end_child(true);
            paned.set_position((paned.width() - PANED_HANDLE_WIDTH).max(0));
            let target = width.get().max(1);
            let paned_done = paned.clone();
            let pane = pane.clone();
            let animating = animating.clone();
            let width = width.clone();
            animate_pane_width(&paned, &token, 0, target, move || {
                paned_done.set_shrink_end_child(false);
                let actual = pane.width();
                if actual > 0 {
                    width.set(actual);
                }
                animating.set(false);
            });
            let focus = focus_first_watch.clone();
            glib::idle_add_local_once(move || focus());
        }
    });

    *open_right_slot.borrow_mut() = Some(open_right.clone());
    *close_right_slot.borrow_mut() = Some(close_right.clone());

    if tradingview {
        let selector = watch_selector.clone();
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(1);
        gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
        gesture.connect_released(move |_, _, _, _| {
            let selector = selector.clone();
            glib::idle_add_local_once(move || selector.popdown());
        });
        watch_selector_body.add_controller(gesture);
    }

    let new_list = if tradingview {
        Button::with_label("+  New watchlist")
    } else {
        Button::from_icon_name("list-add-symbolic")
    };
    new_list.add_css_class("flat");
    new_list.add_css_class("rail-button");
    if tradingview {
        new_list.add_css_class("tv-new-list");
    }
    new_list.set_tooltip_text(Some("New watchlist"));
    {
        let ctx = watch_ctx.clone();
        new_list.connect_clicked(move |_| ctx.create_list());
    }

    let shell = gtk4::Box::new(Orientation::Horizontal, 0);
    shell.set_vexpand(true);
    if tradingview {
        shell.add_css_class("tv-shell");
        draw_rail.set_width_request(36);
        watch_selector.set_visible(true);
        watch_selector_body.append(&watch_rail_entries);
        watch_selector_body.append(&new_list);
        shell.append(&draw_rail);
        shell.append(&outer_paned);
    } else {
        shell.add_css_class("main-shell");
        let left_rail = gtk4::Box::new(Orientation::Vertical, 6);
        left_rail.add_css_class("side-rail");
        left_rail.add_css_class("side-rail-left");
        left_rail.set_width_request(RAIL_WIDTH);
        left_rail.set_vexpand(true);
        left_rail.append(&positions_tab);
        left_rail.append(&orders_tab);
        let rail_entries_scroll = gtk4::ScrolledWindow::new();
        rail_entries_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        rail_entries_scroll.set_child(Some(&watch_rail_entries));
        rail_entries_scroll.set_vexpand(true);
        let right_rail = gtk4::Box::new(Orientation::Vertical, 6);
        right_rail.add_css_class("side-rail");
        right_rail.add_css_class("side-rail-right");
        right_rail.set_width_request(RAIL_WIDTH);
        right_rail.set_vexpand(true);
        right_rail.append(&rail_entries_scroll);
        right_rail.append(&new_list);
        shell.append(&left_rail);
        shell.append(&outer_paned);
        shell.append(&right_rail);
    }
    let chrome = layout_chrome::build(state, &shell, &strip, &status, tradingview);
    let stack = chrome.stack;
    let overlay = chrome.overlay;
    let error_body = chrome.error_body;
    let error_sign_in = chrome.error_sign_in;
    let retry = chrome.retry;

    {
        let st = state.clone();
        let ensure_chart_for_positions = ensure_chart.clone();
        let symbol_for_positions = symbol_label.clone();
        let chart_for_positions = chart.clone();
        let options_for_positions = options.clone();
        let watches_for_positions = watches.clone();
        let rows_for_positions = rows.clone();
        positions_list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            activate_symbol(
                &symbol,
                &st,
                &symbol_for_positions,
                &chart_for_positions,
                &ensure_chart_for_positions,
                &watches_for_positions,
                &rows_for_positions,
                &options_for_positions,
            );
        });
    }

    {
        let st = state.clone();
        let ensure_chart_for_orders = ensure_chart.clone();
        let symbol_for_orders = symbol_label.clone();
        let chart_for_orders = chart.clone();
        let options_for_orders = options.clone();
        let watches_for_orders = watches.clone();
        let rows_for_orders = rows.clone();
        orders_list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            activate_symbol(
                &symbol,
                &st,
                &symbol_for_orders,
                &chart_for_orders,
                &ensure_chart_for_orders,
                &watches_for_orders,
                &rows_for_orders,
                &options_for_orders,
            );
        });
    }

    let refresh_search = search_ui::build_search_ui(
        &overlay,
        &search,
        state,
        options,
        &chart,
        &symbol_label,
        ensure_chart,
        watches,
        rows,
        window,
        focus_watch,
    );
    {
        let st = state.clone();
        let stack = refresh_stack.clone();
        let spinner = refresh_spinner.clone();
        refresh.connect_clicked(move |_| {
            spin_refresh(&stack, &spinner);
            let mut state = st.borrow_mut();
            state.loading = true;
            let _ = state.commands.try_send(Command::Refresh);
        });
    }

    {
        let st = state.clone();
        let stack_for_retry = stack.clone();
        let status_for_retry = status.clone();
        retry.connect_clicked(move |_| {
            let _ = st.borrow().commands.try_send(Command::Retry);
            stack_for_retry.set_visible_child_name("main");
            status_for_retry.set_text("Retrying…");
        });
    }

    let root = gtk4::Box::new(Orientation::Vertical, 0);
    root.add_css_class("app-root");
    root.append(&topbar);
    root.append(&overlay);
    if borderless {
        // Keep the resize edge outside the content so scrollbars remain usable.
        root.set_margin_top(6);
        root.set_margin_bottom(6);
        root.set_margin_start(6);
        root.set_margin_end(6);
    }
    window.set_child(Some(&root));
    if borderless {
        chrome::install_resize(window.upcast_ref::<gtk4::Window>());
    }

    {
        let open_login: Rc<dyn Fn()> = Rc::new({
            let window = window.clone();
            let options = options.clone();
            let commands = state.borrow().commands.clone();
            move || login::open(&window, options.clone(), commands.clone())
        });
        let open_for_header = open_login.clone();
        sign_in.connect_clicked(move |_| open_for_header());
        let open_for_error = open_login.clone();
        error_sign_in.connect_clicked(move |_| open_for_error());
    }

    {
        let st = state.clone();
        let options = options.clone();
        let parent = window.clone();
        settings_button.connect_clicked(move |_| {
            open_settings(&parent, &st, &options);
        });
    }
    {
        let st = state.clone();
        let parent = window.clone();
        devtools_button.connect_clicked(move |_| {
            developer::open(&parent, &st);
        });
    }

    {
        let commands = state.borrow().commands.clone();
        let options = options.clone();
        let st = state.clone();
        window.connect_close_request(move |_| {
            persist(&options, &st);
            let _ = commands.try_send(Command::Stop);
            glib::Propagation::Proceed
        });
    }

    let toggle_table: Rc<dyn Fn() -> glib::Propagation> = {
        let positions_list = positions_list.clone();
        let orders_list = orders_list.clone();
        let positions_tab = positions_tab.clone();
        let orders_tab = orders_tab.clone();
        let table_tab = table_tab.clone();
        let open = open_left.clone();
        let close = close_left.clone();
        let is_open = left_open.clone();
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
    };

    let toggle_watchlist: Rc<dyn Fn() -> glib::Propagation> = {
        let window = window.clone();
        let watch_panel = watch_panel.clone();
        let right_open = right_open.clone();
        let open = open_right.clone();
        let close = close_right.clone();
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
    };

    if tradingview {
        positions_tab.set_active(true);
        let open = open_right.clone();
        glib::idle_add_local_once(move || open());
    }

    LayoutParts {
        stack,
        error_body,
        positions_list,
        orders_list,
        positions_tab,
        orders_tab,
        table_title,
        table_tab,
        refresh_search,
        toggle_table,
        toggle_watchlist,
    }
}
