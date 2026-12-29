//! Price/equity chart toolbar controls and their event wiring.

use super::*;
use crate::gui::chart_offset;

pub(super) struct ChartControls {
    pub symbol_label: Label,
    pub view_box: gtk4::Box,
    pub price_controls: gtk4::Box,
    pub equity_controls: gtk4::Box,
    pub hint: Label,
    pub spacer: gtk4::Box,
    pub tf_buttons: Vec<(Timeframe, ToggleButton)>,
    pub range_buttons: Vec<(PortfolioRange, ToggleButton)>,
    pub chart_view: ToggleButton,
    pub equity_view: ToggleButton,
    pub draw_toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>,
    pub draw_rail_toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>,
    pub draw_menu: gtk4::MenuButton,
    pub draw_rail: gtk4::Box,
}

/// Switch the chart to another timeframe.
///
/// The state edits and the selection command live here so the segmented buttons
/// and the developer action that drives the same buttons in tests take exactly
/// the same path. Returns whether the timeframe changed.
pub(crate) fn select_timeframe(state: &Rc<RefCell<AppState>>, timeframe: Timeframe) -> bool {
    let mut st = state.borrow_mut();
    if st.selection.timeframe == timeframe {
        return false;
    }
    super::replay::exit_context(&mut st);
    let symbol = st.selection.symbol.clone();
    st.chart_events.cancel_pending(&symbol);
    st.selection.timeframe = timeframe;
    st.viewport.offset = chart_offset::latest(st.chart_prefs.candle_offset);
    chart_widget::cancel_motion(&mut st);
    st.viewport.price_range = None;
    st.viewport.measure = None;
    st.drawings.draft = None;
    st.drawings.selected = None;
    st.drawings.undo.clear();
    st.drawings.redo.clear();
    st.loading = true;
    super::watchlist_rows::select_chart_series(&mut st, false);
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_chart_controls(
    state: Rc<RefCell<AppState>>,
    chart: DrawingArea,
    equity_chart: DrawingArea,
    options: ResolveOptions,
    performance: PerformanceWidgets,
    chart_stack: Stack,
    window: ApplicationWindow,
    initial_symbol: &str,
    initial_timeframe: Timeframe,
    initial_view: ui_state::ChartView,
    initial_range: EquityRange,
) -> ChartControls {
    let symbol_label = Label::new(Some(initial_symbol));
    symbol_label.add_css_class("title-3");
    symbol_label.add_css_class("chart-symbol");
    symbol_label.set_xalign(0.0);
    symbol_label.set_ellipsize(pango::EllipsizeMode::End);
    symbol_label.set_max_width_chars(8);
    symbol_label.set_tooltip_text(Some(initial_symbol));

    let timeframes = [
        Timeframe::Min1,
        Timeframe::Min5,
        Timeframe::Min15,
        Timeframe::Hour1,
        Timeframe::Day1,
    ];
    let labels = timeframes.map(short_timeframe);
    let group = components::segmented(&labels, "linked", "flat tf", false);
    let tf_box = group.container;
    if let Some(first) = group.buttons.first() {
        first.set_active(true);
    }
    let mut tf_buttons: Vec<(Timeframe, ToggleButton)> = Vec::new();

    for (timeframe, button) in timeframes.into_iter().zip(group.buttons) {
        button.set_tooltip_text(Some(timeframe.as_api()));

        let st = state.clone();
        let chart_for_tf = chart.clone();
        let options_for_tf = options.clone();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            if !select_timeframe(&st, timeframe) {
                return;
            }
            chart_for_tf.queue_draw();
            persist(&options_for_tf, &st);
        });
        tf_buttons.push((timeframe, button.clone()));
    }

    if let Some((_, button)) = tf_buttons
        .iter()
        .find(|(timeframe, _)| *timeframe == initial_timeframe)
    {
        button.set_active(true);
    }

    let equity_label = Label::new(Some("ACCOUNT EQUITY"));
    equity_label.add_css_class("equity-symbol");
    equity_label.set_xalign(0.0);

    let custom_label = Label::new(None);
    custom_label.add_css_class("caption");
    custom_label.add_css_class("dim-label");
    custom_label.set_ellipsize(pango::EllipsizeMode::End);
    custom_label.set_max_width_chars(24);
    if initial_range.is_custom() {
        custom_label.set_text(&initial_range.description());
    } else {
        custom_label.set_visible(false);
    }

    let ranges = PortfolioRange::all();
    let range_labels: Vec<&str> = ranges.iter().map(|range| range.label()).collect();
    let group = components::segmented(&range_labels, "linked", "flat tf", false);
    let range_box = group.container;
    let mut range_buttons: Vec<(PortfolioRange, ToggleButton)> = Vec::new();
    for (range, button) in ranges.iter().copied().zip(group.buttons) {
        let st = state.clone();
        let options_for_range = options.clone();
        let custom_label_for_range = custom_label.clone();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            let next = EquityRange::preset(range);
            if state.equity_view.range == next {
                return;
            }
            state.equity_view.range = next;
            state.account.equity = None;
            state.viewport.measure = None;
            state.account.benchmark = None;
            state.account.benchmark_loading = false;
            state.account.benchmark_error = None;
            state.equity_view.error = None;
            state.equity_view.loading = true;
            let visible = state.viewport.view == ui_state::ChartView::Equity;
            let reporting = equity_reporting(state.equity_view.extended_hours);
            let benchmark = state.equity_view.benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible,
                range: next,
                reporting,
                benchmark,
            });
            drop(state);
            custom_label_for_range.set_visible(false);
            persist(&options_for_range, &st);
        });
        range_buttons.push((range, button.clone()));
    }
    if let EquityRange::Preset {
        range: initial_preset,
    } = initial_range
    {
        if let Some((_, button)) = range_buttons
            .iter()
            .find(|(range, _)| *range == initial_preset)
        {
            button.set_active(true);
        }
    }

    let equity_menu = gtk4::MenuButton::new();
    equity_menu.set_icon_name("view-more-symbolic");
    equity_menu.set_tooltip_text(Some("Equity options"));
    equity_menu.add_css_class("flat");
    equity_menu.add_css_class("tf");

    let menu_popover = gtk4::Popover::new();
    menu_popover.add_css_class("context-menu");
    let menu_box = gtk4::Box::new(Orientation::Vertical, 6);
    menu_box.set_margin_top(8);
    menu_box.set_margin_bottom(8);
    menu_box.set_margin_start(8);
    menu_box.set_margin_end(8);

    let adjust_check = gtk4::CheckButton::with_label("Exclude cashflows");
    adjust_check.set_active(state.borrow().equity_view.adjust_cashflows);
    {
        let st = state.clone();
        let options = options.clone();
        let chart = equity_chart.clone();
        let widgets = performance.clone();
        adjust_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_view.adjust_cashflows == check.is_active() {
                return;
            }
            state.equity_view.adjust_cashflows = check.is_active();
            drop(state);
            chart.queue_draw();
            widgets.populate(&st.borrow());
            persist(&options, &st);
        });
    }

    let extended_check = gtk4::CheckButton::with_label("Extended hours");
    extended_check.set_active(state.borrow().equity_view.extended_hours);
    {
        let st = state.clone();
        let options = options.clone();
        let chart = equity_chart.clone();
        let widgets = performance.clone();
        extended_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_view.extended_hours == check.is_active() {
                return;
            }
            state.equity_view.extended_hours = check.is_active();
            state.account.equity = None;
            state.account.benchmark = None;
            state.account.benchmark_loading = false;
            state.account.benchmark_error = None;
            state.equity_view.error = None;
            let visible = state.viewport.view == ui_state::ChartView::Equity;
            state.equity_view.loading = visible;
            let range = state.equity_view.range;
            let reporting = equity_reporting(state.equity_view.extended_hours);
            let benchmark = state.equity_view.benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            chart.queue_draw();
            widgets.populate(&st.borrow());
            persist(&options, &st);
        });
    }

    let benchmark_check = gtk4::CheckButton::with_label("Compare to SPY");
    benchmark_check.set_active(state.borrow().equity_view.benchmark);
    {
        let st = state.clone();
        let options = options.clone();
        let chart = equity_chart.clone();
        let widgets = performance.clone();
        benchmark_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_view.benchmark == check.is_active() {
                return;
            }
            state.equity_view.benchmark = check.is_active();
            if !state.equity_view.benchmark {
                state.account.benchmark = None;
                state.account.benchmark_loading = false;
                state.account.benchmark_error = None;
            } else {
                state.account.benchmark_loading =
                    state.viewport.view == ui_state::ChartView::Equity;
            }
            let visible = state.viewport.view == ui_state::ChartView::Equity;
            let range = state.equity_view.range;
            let reporting = equity_reporting(state.equity_view.extended_hours);
            let benchmark = state.equity_view.benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            chart.queue_draw();
            widgets.populate(&st.borrow());
            persist(&options, &st);
        });
    }

    let percent_check = gtk4::CheckButton::with_label("Percent return");
    percent_check.set_active(state.borrow().equity_view.percent_view);
    {
        let st = state.clone();
        let options = options.clone();
        let chart = equity_chart.clone();
        percent_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_view.percent_view == check.is_active() {
                return;
            }
            state.equity_view.percent_view = check.is_active();
            drop(state);
            chart.queue_draw();
            persist(&options, &st);
        });
    }

    let custom_button = Button::with_label("Custom range…");
    custom_button.add_css_class("flat");
    custom_button.set_halign(gtk4::Align::Fill);
    {
        let st = state.clone();
        let options = options.clone();
        let parent = window.clone();
        let buttons = range_buttons.clone();
        let label = custom_label.clone();
        let popover = menu_popover.clone();
        custom_button.connect_clicked(move |_| {
            popover.popdown();
            open_custom_range(&parent, &st, &options, &buttons, &label);
        });
    }

    menu_box.append(&adjust_check);
    menu_box.append(&extended_check);
    menu_box.append(&benchmark_check);
    menu_box.append(&percent_check);
    menu_box.append(&gtk4::Separator::new(Orientation::Horizontal));
    menu_box.append(&custom_button);
    menu_popover.set_child(Some(&menu_box));
    equity_menu.set_popover(Some(&menu_popover));

    let stats_button = ToggleButton::with_label("Stats");
    stats_button.add_css_class("flat");
    stats_button.add_css_class("tf");
    stats_button.set_tooltip_text(Some("Show performance details"));
    stats_button.set_active(state.borrow().equity_view.show_stats);
    {
        let st = state.clone();
        let options = options.clone();
        let widgets = performance.clone();
        stats_button.connect_toggled(move |button| {
            let mut state = st.borrow_mut();
            if state.equity_view.show_stats == button.is_active() {
                return;
            }
            state.equity_view.show_stats = button.is_active();
            let show =
                state.equity_view.show_stats && state.viewport.view == ui_state::ChartView::Equity;
            drop(state);
            widgets.panel.set_visible(show);
            if show {
                widgets.populate(&st.borrow());
            }
            persist(&options, &st);
        });
    }

    let group = components::segmented(&["Chart", "Equity"], "linked", "flat tf", false);
    let view_box = group.container;
    let chart_view = group.buttons[0].clone();
    let equity_view = group.buttons[1].clone();
    if initial_view == ui_state::ChartView::Equity {
        equity_view.set_active(true);
    } else {
        chart_view.set_active(true);
    }

    let draw_menu = gtk4::MenuButton::new();
    draw_menu.set_icon_name("document-edit-symbolic");
    draw_menu.set_tooltip_text(Some("Drawing tools (D)"));
    draw_menu.add_css_class("flat");
    draw_menu.add_css_class("tf");
    let draw_popover = gtk4::Popover::new();
    draw_popover.add_css_class("context-menu");
    let draw_box = gtk4::Box::new(Orientation::Vertical, 4);
    draw_box.set_margin_top(8);
    draw_box.set_margin_bottom(8);
    draw_box.set_margin_start(8);
    draw_box.set_margin_end(8);
    let mut draw_group: Option<ToggleButton> = None;
    let draw_toggles = Rc::new(RefCell::new(HashMap::new()));
    let draw_rail_toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>> =
        Rc::new(RefCell::new(HashMap::new()));
    for tool in DrawingTool::ALL {
        let button = ToggleButton::with_label(tool.label());
        button.add_css_class("flat");
        let shortcut = match tool {
            DrawingTool::Cursor => "V",
            DrawingTool::Horizontal => "H",
            DrawingTool::Trend => "T",
            DrawingTool::Rectangle => "R",
            DrawingTool::Fibonacci => "B",
        };
        button.set_tooltip_text(Some(&format!("{} ({shortcut})", tool.label())));
        if let Some(first) = &draw_group {
            button.set_group(Some(first));
        } else {
            draw_group = Some(button.clone());
        }
        draw_toggles.borrow_mut().insert(tool, button.clone());
        if state.borrow().drawings.tool == tool {
            button.set_active(true);
        }
        {
            let st = state.clone();
            let chart = chart.clone();
            let popover = draw_popover.clone();
            let rail_toggles = draw_rail_toggles.clone();
            button.connect_toggled(move |button| {
                if !button.is_active() {
                    return;
                }
                let mut state = st.borrow_mut();
                state.drawings.tool = tool;
                state.drawings.draft = None;
                state.drawings.selected = None;
                drop(state);
                tracing::debug!(tool = tool.label(), "drawing tool selected");
                chart.set_cursor_from_name(Some(tool.cursor_name()));
                chart.queue_draw();
                if let Some(rail) = rail_toggles.borrow().get(&tool) {
                    if !rail.is_active() {
                        rail.set_active(true);
                    }
                }
                popover.popdown();
            });
        }
        draw_box.append(&button);
    }
    draw_box.append(&gtk4::Separator::new(Orientation::Horizontal));
    let style_title = Label::new(Some("SELECTED STYLE"));
    style_title.add_css_class("settings-section");
    style_title.set_xalign(0.0);
    draw_box.append(&style_title);
    let style_hint = Label::new(Some("Select a drawing, then pick a color or line style."));
    style_hint.add_css_class("caption");
    style_hint.add_css_class("dim-label");
    style_hint.set_xalign(0.0);
    style_hint.set_wrap(true);
    style_hint.set_max_width_chars(30);
    draw_box.append(&style_hint);

    let swatches = gtk4::Box::new(Orientation::Horizontal, 4);
    for index in 0..drawings::PALETTE_LEN {
        let hex = drawings::palette_hex(index);
        let button = Button::new();
        button.add_css_class("drawing-swatch");
        button.set_tooltip_text(Some("Set drawing color"));
        let dot = Label::new(None);
        dot.set_markup(&format!(
            "<span foreground=\"{hex}\" size=\"large\">●</span>"
        ));
        button.set_child(Some(&dot));
        let st = state.clone();
        let chart = chart.clone();
        let options = options.clone();
        button.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            if style_selected_drawing(&mut state, Some(index as u8), None, None) {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
        swatches.append(&button);
    }
    draw_box.append(&swatches);

    let width_row = gtk4::Box::new(Orientation::Horizontal, 4);
    for (label, width) in [("Thin", 1_u8), ("Normal", 2), ("Bold", 3)] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        let st = state.clone();
        let chart = chart.clone();
        let options = options.clone();
        button.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            if style_selected_drawing(&mut state, None, None, Some(width)) {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
        width_row.append(&button);
    }
    draw_box.append(&width_row);

    let dashed = Button::with_label("Toggle dashed");
    dashed.add_css_class("flat");
    dashed.set_halign(gtk4::Align::Fill);
    {
        let st = state.clone();
        let chart = chart.clone();
        let options = options.clone();
        dashed.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            let current = state
                .drawings
                .selected
                .and_then(|index| {
                    state
                        .drawings
                        .store
                        .get(&state.selection.symbol, state.selection.timeframe)
                        .get(index)
                })
                .map(|drawing| drawing.style.dashed)
                .unwrap_or(false);
            if style_selected_drawing(&mut state, None, Some(!current), None) {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
    }
    draw_box.append(&dashed);
    draw_box.append(&gtk4::Separator::new(Orientation::Horizontal));
    for (label, action) in [
        ("Undo", 0_u8),
        ("Redo", 1),
        ("Delete selected", 2),
        ("Clear all", 3),
    ] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        button.set_halign(gtk4::Align::Fill);
        let st = state.clone();
        let chart = chart.clone();
        let options = options.clone();
        button.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            let changed = match action {
                0 => undo_drawing(&mut state),
                1 => redo_drawing(&mut state),
                2 => delete_selected_drawing(&mut state),
                _ => clear_drawings(&mut state),
            };
            if changed {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
        draw_box.append(&button);
    }
    draw_popover.set_child(Some(&draw_box));
    draw_menu.set_popover(Some(&draw_popover));

    let (draw_rail, draw_rail_toggles) =
        draw_rail::build(&state, &chart, &draw_popover, draw_toggles.clone());

    let positions_button = ToggleButton::with_label("Levels");
    positions_button.add_css_class("flat");
    positions_button.add_css_class("tf");
    positions_button.set_tooltip_text(Some(
        "Show the average entry and open-order price levels for this symbol",
    ));
    positions_button.set_active(state.borrow().account.positions_visible);
    {
        let st = state.clone();
        let chart = chart.clone();
        positions_button.connect_toggled(move |button| {
            st.borrow_mut().account.positions_visible = button.is_active();
            chart.queue_draw();
        });
    }

    let auto_scale = ToggleButton::with_label("Auto");
    auto_scale.add_css_class("flat");
    auto_scale.add_css_class("tf");
    super::chart_widget::register_auto_scale(&auto_scale);
    auto_scale.set_tooltip_text(Some(
        "Auto fits the Y axis to visible data. Auto off preserves an exact manual range during X zoom and pan. Ctrl/Cmd or Y gestures turn Auto off; F refits.",
    ));
    auto_scale.set_active(state.borrow().chart_prefs.auto_scale);
    {
        let st = state.clone();
        let chart = chart.clone();
        let options = options.clone();
        auto_scale.connect_toggled(move |button| {
            let mut state = st.borrow_mut();
            if state.chart_prefs.auto_scale == button.is_active() {
                return;
            }
            let active = button.is_active();
            // Capture the currently painted range before leaving Auto mode so
            // an in-flight automatic blend cannot change the manual handoff.
            let price_range = if active {
                None
            } else {
                chart_widget::current_price_range(&state)
            };
            state.chart_prefs.auto_scale = active;
            state.viewport.price_range = price_range;
            state.chart_prefs.range_blend = None;
            if !active {
                if let (Some(anim), Some(range)) = (state.viewport.view_anim.as_mut(), price_range)
                {
                    anim.range = Some(range);
                    anim.target_range = Some(range);
                    anim.range_zoom = None;
                }
            }
            drop(state);
            chart_widget::blend_auto_range(&st);
            chart.queue_draw();
            persist(&options, &st);
        });
    }

    let extended_hours = ToggleButton::with_label("Ext");
    extended_hours.add_css_class("flat");
    extended_hours.add_css_class("tf");
    extended_hours.set_tooltip_text(Some(
        "Show pre-market and after-hours bars for intraday timeframes",
    ));
    extended_hours.set_active(state.borrow().chart_prefs.extended_hours);
    {
        let st = state.clone();
        let chart = chart.clone();
        let options = options.clone();
        extended_hours.connect_toggled(move |button| {
            let mut state = st.borrow_mut();
            if state.chart_prefs.extended_hours == button.is_active() {
                return;
            }
            super::replay::exit_context(&mut state);
            state.chart_prefs.extended_hours = button.is_active();
            state.viewport.offset = chart_offset::latest(state.chart_prefs.candle_offset);
            super::chart_series::rebuild(&mut state);
            let _ = state.commands.try_send(Command::SetChartExtended {
                extended: button.is_active(),
            });
            drop(state);
            chart.queue_draw();
            persist(&options, &st);
        });
    }

    let indicators_button = Button::from_icon_name("view-statistics-symbolic");
    indicators_button.add_css_class("flat");
    indicators_button.add_css_class("tf");
    indicators_button.set_tooltip_text(Some("Chart indicators"));
    {
        let window = window.clone();
        let st = state.clone();
        let options = options.clone();
        indicators_button.connect_clicked(move |_| {
            super::indicators_ui::open(&window, &st, &options);
        });
    }

    let price_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    price_controls.append(&symbol_label);
    price_controls.append(&tf_box);
    price_controls.append(&draw_menu);
    price_controls.append(&positions_button);
    price_controls.append(&auto_scale);
    price_controls.append(&extended_hours);
    price_controls.append(&indicators_button);

    let equity_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    equity_controls.append(&equity_label);
    equity_controls.append(&range_box);
    equity_controls.append(&equity_menu);
    equity_controls.append(&stats_button);
    equity_controls.append(&custom_label);
    equity_controls.set_visible(initial_view == ui_state::ChartView::Equity);
    price_controls.set_visible(initial_view == ui_state::ChartView::Chart);

    let hint = Label::new(Some(if initial_view == ui_state::ChartView::Equity {
        "shift-click: measure   hover: inspect"
    } else {
        "shift-click: measure · scroll: X zoom · shift+scroll: pan · ctrl+scroll: XY zoom · alt+scroll: Y zoom · F: fit"
    }));
    hint.add_css_class("caption");
    hint.add_css_class("dim-label");
    hint.set_ellipsize(pango::EllipsizeMode::End);
    hint.set_width_chars(12);
    hint.set_max_width_chars(60);
    hint.set_hexpand(true);
    hint.set_xalign(1.0);

    let spacer = gtk4::Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    {
        let st = state.clone();
        let stack = chart_stack.clone();
        let price = price_controls.clone();
        let equity = equity_controls.clone();
        let hint_for_view = hint.clone();
        let chart_for_view = chart.clone();
        let options = options.clone();
        let performance_for_view = performance.clone();
        chart_view.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            if state.viewport.view == ui_state::ChartView::Chart {
                return;
            }
            state.viewport.view = ui_state::ChartView::Chart;
            state.viewport.measure = None;
            state.drawings.draft = None;
            state.drawings.selected = None;
            let range = state.equity_view.range;
            let reporting = equity_reporting(state.equity_view.extended_hours);
            let benchmark = state.equity_view.benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible: false,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            stack.set_visible_child_name("price");
            price.set_visible(true);
            equity.set_visible(false);
            performance_for_view.panel.set_visible(false);
            hint_for_view.set_text(
                "shift-click: measure · scroll: X zoom · shift+scroll: pan · ctrl+scroll: XY zoom · alt+scroll: Y zoom · F: fit",
            );
            chart_for_view.queue_draw();
            persist(&options, &st);
        });
    }
    {
        let st = state.clone();
        let stack = chart_stack.clone();
        let price = price_controls.clone();
        let equity = equity_controls.clone();
        let hint_for_view = hint.clone();
        let equity_for_view = equity_chart.clone();
        let options = options.clone();
        let performance_for_view = performance.clone();
        equity_view.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            if state.viewport.view == ui_state::ChartView::Equity {
                return;
            }
            state.viewport.view = ui_state::ChartView::Equity;
            state.viewport.measure = None;
            state.drawings.draft = None;
            state.drawings.selected = None;
            state.equity_view.loading = state.account.equity.is_none();
            state.account.benchmark_loading =
                state.equity_view.benchmark && state.account.benchmark.is_none();
            let show_stats = state.equity_view.show_stats;
            let range = state.equity_view.range;
            let reporting = equity_reporting(state.equity_view.extended_hours);
            let benchmark = state.equity_view.benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible: true,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            stack.set_visible_child_name("equity");
            price.set_visible(false);
            equity.set_visible(true);
            performance_for_view.panel.set_visible(show_stats);
            if show_stats {
                performance_for_view.populate(&st.borrow());
            }
            hint_for_view.set_text("shift-click: measure   hover: inspect");
            equity_for_view.queue_draw();
            persist(&options, &st);
        });
    }

    ChartControls {
        symbol_label,
        view_box,
        price_controls,
        equity_controls,
        hint,
        spacer,
        tf_buttons,
        range_buttons,
        chart_view,
        equity_view,
        draw_toggles,
        draw_rail_toggles,
        draw_menu,
        draw_rail,
    }
}
