//! Window key handling. Extracted from the shell so tab actions stay together.

use crate::gui::app::refresh_now;
use crate::gui::drawing_actions::{
    delete_selected_drawing, redo_drawing, save_drawings_now, undo_drawing,
};
use crate::gui::drawings::DrawingTool;
use crate::gui::settings::open_settings;
use crate::gui::{
    alerts_ui, chart_widget, developer, keybinds, replay, tabs, volume_profile, AppState,
};
use alpa_client::ResolveOptions;
use alpa_domain::{PortfolioRange, Timeframe};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, DrawingArea, Stack, ToggleButton};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) struct Handles {
    pub(crate) window: ApplicationWindow,
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) options: ResolveOptions,
    pub(crate) open_search: Rc<dyn Fn()>,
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
        open_search,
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
    // Clicking anything outside the focused field drops focus, so global
    // shortcuts and chart interaction apply again.
    super::chrome::install_focus_release(window.upcast_ref());

    // Escape leaves a text field. This runs in the bubble phase so widgets
    // that handle Escape themselves (the search overlay, dialogs) win first.
    let blur_keys = gtk4::EventControllerKey::new();
    let blur_window = window.clone();
    blur_keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk4::gdk::Key::Escape && super::chrome::blur_text_input(blur_window.upcast_ref())
        {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(blur_keys);

    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let key_window = window.clone();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if key == gtk4::gdk::Key::Escape && tabs::cancel_recent() {
            return glib::Propagation::Stop;
        }
        let text_focus = keybinds::text_focus(&key_window);
        let action = {
            let state = state.borrow();
            keybinds::resolve(
                &state.settings.keybinds,
                key,
                modifiers,
                text_focus,
                state.viewport.view,
            )
        };
        let Some(action) = action else {
            return glib::Propagation::Proceed;
        };
        match action {
            keybinds::Action::Search => {
                open_search();
                glib::Propagation::Stop
            }
            keybinds::Action::Settings => {
                open_settings(&key_window, &state, &options);
                glib::Propagation::Stop
            }
            keybinds::Action::Refresh => {
                refresh_now(
                    &state,
                    &[&chart, &equity_chart],
                    &refresh_stack,
                    &refresh_spinner,
                );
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
                if volume_profile::cancel_armed(&mut state) {
                    volume_profile::controls::sync(&state);
                    drop(state);
                    chart.queue_draw();
                    equity_chart.queue_draw();
                    return glib::Propagation::Stop;
                }
                if replay::exit(&mut state) {
                    drop(state);
                    chart.queue_draw();
                    equity_chart.queue_draw();
                    return glib::Propagation::Stop;
                }
                let draft = state.drawings.draft.take().is_some();
                let measure = state.viewport.measure.take().is_some();
                let selection = state.drawings.selected.take().is_some();
                let tool_changed = state.drawings.tool != DrawingTool::Cursor;
                if tool_changed {
                    state.drawings.tool = DrawingTool::Cursor;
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
            keybinds::Action::ReplayToggle
            | keybinds::Action::ReplayBackward
            | keybinds::Action::ReplayForward => {
                let command = match action {
                    keybinds::Action::ReplayToggle => "toggle",
                    keybinds::Action::ReplayBackward => "backward",
                    _ => "forward",
                };
                let changed = {
                    let mut state = state.borrow_mut();
                    replay::command(&mut state, command)
                };
                replay::controls::sync(&state.borrow());
                if changed {
                    chart.queue_draw();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
            keybinds::Action::FitChart => {
                chart_widget::fit(&state);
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
    keys.connect_key_released(move |_, key, _, _| {
        if matches!(key, gtk4::gdk::Key::Control_L | gtk4::gdk::Key::Control_R) {
            tabs::finish_recent();
        }
    });
    window.add_controller(keys);
}
