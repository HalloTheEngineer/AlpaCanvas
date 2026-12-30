//! Drawing toolbar controls: tool buttons, style actions, and the side rail.

use crate::gui::draw_rail;
use crate::gui::drawing_actions::{
    clear_drawings, delete_selected_drawing, redo_drawing, save_drawings_now,
    style_selected_drawing, undo_drawing,
};
use crate::gui::drawings::{self, DrawingTool};
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{Button, DrawingArea, Label, Orientation, ToggleButton};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type DrawToggles = Rc<RefCell<HashMap<DrawingTool, ToggleButton>>>;

pub(super) fn build_draw_controls(
    state: &Rc<RefCell<AppState>>,
    chart: &DrawingArea,
    options: &ResolveOptions,
) -> (gtk4::MenuButton, gtk4::Box, DrawToggles, DrawToggles) {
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
        draw_rail::build(state, chart, &draw_popover, draw_toggles.clone());
    (draw_menu, draw_rail, draw_toggles, draw_rail_toggles)
}
