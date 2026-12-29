//! Vertical drawing-tool rail used by the TradingView-style shell.

use crate::gui::drawings::DrawingTool;
use crate::gui::AppState;
use gtk4::prelude::*;
use gtk4::{DrawingArea, Orientation, ToggleButton};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    chart: &DrawingArea,
    popover: &gtk4::Popover,
    toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>,
) -> (gtk4::Box, Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>) {
    let rail = gtk4::Box::new(Orientation::Vertical, 2);
    rail.add_css_class("tv-draw-rail");
    let rail_toggles: Rc<RefCell<HashMap<DrawingTool, ToggleButton>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let mut group: Option<ToggleButton> = None;
    for tool in DrawingTool::ALL {
        let button = ToggleButton::with_label(glyph(tool));
        button.add_css_class("tv-tool");
        button.set_tooltip_text(Some(tool.label()));
        if let Some(first) = &group {
            button.set_group(Some(first));
        } else {
            group = Some(button.clone());
        }
        button.set_active(state.borrow().drawings.tool == tool);
        rail_toggles.borrow_mut().insert(tool, button.clone());
        {
            let st = state.clone();
            let chart = chart.clone();
            let popover = popover.clone();
            let popover_toggles = toggles.clone();
            button.connect_toggled(move |button| {
                if !button.is_active() {
                    return;
                }
                let mut state = st.borrow_mut();
                state.drawings.tool = tool;
                state.drawings.draft = None;
                state.drawings.selected = None;
                drop(state);
                chart.set_cursor_from_name(Some(tool.cursor_name()));
                chart.queue_draw();
                if let Some(toggle) = popover_toggles.borrow().get(&tool) {
                    if !toggle.is_active() {
                        toggle.set_active(true);
                    }
                }
                popover.popdown();
            });
        }
        rail.append(&button);
    }
    (rail, rail_toggles)
}

fn glyph(tool: DrawingTool) -> &'static str {
    match tool {
        DrawingTool::Cursor => "↖",
        DrawingTool::Trend => "╱",
        DrawingTool::Horizontal => "―",
        DrawingTool::Rectangle => "▭",
        DrawingTool::Fibonacci => "F",
    }
}
