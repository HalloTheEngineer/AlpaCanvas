//! Window key handling. Extracted from the shell so tab actions stay together.

use super::*;

pub(crate) struct Handles {
    pub(crate) window: ApplicationWindow,
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) options: ResolveOptions,
    pub(crate) search: Entry,
    pub(crate) timeframe_buttons: Vec<(Timeframe, ToggleButton)>,
    pub(crate) range_buttons: Vec<(PortfolioRange, ToggleButton)>,
    pub(crate) chart: DrawingArea,
    pub(crate) equity_chart: DrawingArea,
    pub(crate) draw_toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>,
    pub(crate) draw_rail_toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>,
    pub(crate) draw_menu: gtk4::MenuButton,
    pub(crate) refresh_stack: Stack,
    pub(crate) refresh_spinner: gtk4::Spinner,
    pub(crate) toggle_table: Rc<dyn Fn() -> glib::Propagation>,
    pub(crate) toggle_watchlist: Rc<dyn Fn() -> glib::Propagation>,
}

pub(crate) fn install(handles: Handles) {
    let Handles {
        window,
        state,
        options,
        search,
        timeframe_buttons,
        range_buttons,
        chart,
        equity_chart,
        draw_toggles,
        draw_rail_toggles,
        draw_menu,
        refresh_stack,
        refresh_spinner,
        toggle_table,
        toggle_watchlist,
    } = handles;
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let key_window = window.clone();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let text_focus = keybinds::text_focus(&key_window);
        let action = {
            let state = state.borrow();
            keybinds::resolve(&state.keybinds, key, modifiers, text_focus, state.view)
        };
        let Some(action) = action else {
            return glib::Propagation::Proceed;
        };
        match action {
            keybinds::Action::Search => {
                search.grab_focus();
                glib::Propagation::Stop
            }
            keybinds::Action::Settings => {
                open_settings(&key_window, &state, &options);
                glib::Propagation::Stop
            }
            keybinds::Action::Refresh => {
                spin_refresh(&refresh_stack, &refresh_spinner);
                let mut state = state.borrow_mut();
                state.loading = true;
                let _ = state.commands.try_send(Command::Refresh);
                glib::Propagation::Stop
            }
            keybinds::Action::ToggleView => {
                tabs::toggle_account();
                glib::Propagation::Stop
            }
            keybinds::Action::NewTab => {
                tabs::new_tab();
                glib::Propagation::Stop
            }
            keybinds::Action::CloseTab => {
                tabs::close_active();
                glib::Propagation::Stop
            }
            keybinds::Action::NextTab => {
                tabs::next_tab();
                glib::Propagation::Stop
            }
            keybinds::Action::PreviousTab => {
                tabs::previous_tab();
                glib::Propagation::Stop
            }
            keybinds::Action::ReopenTab => {
                tabs::reopen_closed();
                glib::Propagation::Stop
            }
            keybinds::Action::Developer => {
                developer::open(&key_window, &state);
                glib::Propagation::Stop
            }
            keybinds::Action::Alerts => {
                alerts_ui::open(&key_window, &state, &options);
                glib::Propagation::Stop
            }
            keybinds::Action::DrawMenu => {
                draw_menu.popup();
                glib::Propagation::Stop
            }
            keybinds::Action::ToolCursor
            | keybinds::Action::ToolHorizontal
            | keybinds::Action::ToolTrend
            | keybinds::Action::ToolRectangle
            | keybinds::Action::ToolFibonacci => {
                let tool = match action {
                    keybinds::Action::ToolHorizontal => DrawingTool::Horizontal,
                    keybinds::Action::ToolTrend => DrawingTool::Trend,
                    keybinds::Action::ToolRectangle => DrawingTool::Rectangle,
                    keybinds::Action::ToolFibonacci => DrawingTool::Fibonacci,
                    _ => DrawingTool::Cursor,
                };
                if let Some(button) = draw_toggles.borrow().get(&tool) {
                    button.set_active(true);
                }
                if let Some(button) = draw_rail_toggles.borrow().get(&tool) {
                    button.set_active(true);
                }
                glib::Propagation::Stop
            }
            keybinds::Action::Undo => {
                let mut state = state.borrow_mut();
                if undo_drawing(&mut state) {
                    save_drawings_now(&options, &state);
                }
                drop(state);
                chart.queue_draw();
                glib::Propagation::Stop
            }
            keybinds::Action::Redo => {
                let mut state = state.borrow_mut();
                if redo_drawing(&mut state) {
                    save_drawings_now(&options, &state);
                }
                drop(state);
                chart.queue_draw();
                glib::Propagation::Stop
            }
            keybinds::Action::DeleteDrawing => {
                tracing::debug!("window delete key");
                let mut state = state.borrow_mut();
                if delete_selected_drawing(&mut state) {
                    save_drawings_now(&options, &state);
                    drop(state);
                    chart.queue_draw();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
            keybinds::Action::ClearInteraction => {
                let mut state = state.borrow_mut();
                let draft = state.drawing_draft.take().is_some();
                let measure = state.measure.take().is_some();
                let selection = state.selected_drawing.take().is_some();
                let tool_changed = state.drawing_tool != DrawingTool::Cursor;
                if tool_changed {
                    state.drawing_tool = DrawingTool::Cursor;
                }
                drop(state);
                if tool_changed {
                    if let Some(button) = draw_toggles.borrow().get(&DrawingTool::Cursor) {
                        button.set_active(true);
                    }
                    if let Some(button) = draw_rail_toggles.borrow().get(&DrawingTool::Cursor) {
                        button.set_active(true);
                    }
                    chart.set_cursor_from_name(Some("default"));
                }
                let changed = draft || measure || selection || tool_changed;
                if changed {
                    chart.queue_draw();
                    equity_chart.queue_draw();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
            keybinds::Action::FitChart => {
                let mut state = state.borrow_mut();
                let bars_key = (state.selected.clone(), state.timeframe);
                let len = chart_series::series(&state, &bars_key)
                    .map(|bars| bars.len())
                    .unwrap_or(0);
                if len > 0 {
                    state.visible = chart_widget::fit_window(len);
                    state.offset = 0;
                    state.price_range = None;
                }
                drop(state);
                chart.queue_draw();
                glib::Propagation::Stop
            }
            keybinds::Action::PaneToggleTable => toggle_table(),
            keybinds::Action::PaneToggleWatchlist => toggle_watchlist(),
            _ if action.timeframe().is_some() => {
                if let Some(timeframe) = action.timeframe() {
                    if let Some((_, button)) = timeframe_buttons
                        .iter()
                        .find(|(value, _)| *value == timeframe)
                    {
                        button.set_active(true);
                    }
                }
                glib::Propagation::Stop
            }
            _ if action.portfolio_range().is_some() => {
                if let Some(range) = action.portfolio_range() {
                    if let Some((_, button)) =
                        range_buttons.iter().find(|(value, _)| *value == range)
                    {
                        button.set_active(true);
                    }
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    window.add_controller(keys);
}
