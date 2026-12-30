//! Signals and gestures for the heatmap page.

use super::super::{
    activate_tile, activate_tile_in_new_tab, editor, refresh, reset_view, select_source, set_focus,
    set_metric, set_scale_mode, set_sector_groups, set_size, view, ColorScaleMode, HeatmapSize,
    HeatmapSource, HeatmapWindow, SCALES,
};
use super::{sidebar, update_detail};
use crate::gui::theme;
use alpa_domain::HeatmapMetric;
use gtk4::prelude::*;
use std::rc::Rc;

pub(super) fn wire(window: &Rc<HeatmapWindow>) {
    {
        let weak = Rc::downgrade(window);
        window.refresh_button.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                refresh(&window, true);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.save.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                editor::save_current(&window);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.metric.connect_selected_notify(move |dropdown| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let scan = window.state.borrow().source.is_scan();
            let metrics = if scan {
                HeatmapMetric::SCAN.as_slice()
            } else {
                HeatmapMetric::PORTFOLIO.as_slice()
            };
            if let Some(metric) = metrics.get(dropdown.selected() as usize) {
                set_metric(&window, *metric);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.size.connect_selected_notify(move |dropdown| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let size = if dropdown.selected() == 1 {
                HeatmapSize::Equal
            } else {
                HeatmapSize::MarketCap
            };
            set_size(&window, size);
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.scale.connect_selected_notify(move |dropdown| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let selected = dropdown.selected() as usize;
            let mode = if selected == 0 {
                ColorScaleMode::Auto
            } else {
                SCALES
                    .get(selected - 1)
                    .copied()
                    .map_or(ColorScaleMode::Auto, ColorScaleMode::Fixed)
            };
            set_scale_mode(&window, mode);
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.sectors.connect_toggled(move |button| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            set_sector_groups(&window, button.is_active());
        });
    }
    {
        let weak = Rc::downgrade(window);
        window
            .drawing
            .set_draw_func(move |area, cr, width, height| {
                if let Some(window) = weak.upgrade() {
                    cr.save().ok();
                    let (width, height) =
                        crate::gui::ui_scale::begin(cr, width, height, theme::ui_factor());
                    view::draw(&window, area, cr, width, height);
                    cr.restore().ok();
                }
            });
    }
    {
        let weak = Rc::downgrade(window);
        window.legend.set_draw_func(move |area, cr, width, height| {
            if let Some(window) = weak.upgrade() {
                cr.save().ok();
                let (width, height) =
                    crate::gui::ui_scale::begin(cr, width, height, theme::ui_factor());
                view::draw_legend(&window, area, cr, width, height);
                cr.restore().ok();
            }
        });
    }
    {
        let motion = gtk4::EventControllerMotion::new();
        let weak = Rc::downgrade(window);
        motion.connect_motion(move |_, x, y| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let (x, y) = crate::gui::ui_scale::logical_point(x, y, theme::ui_factor());
            window.pointer.set((x, y));
            let active =
                view::header_at(&window, x, y).is_some() || view::hit_test(&window, x, y).is_some();
            window
                .drawing
                .set_cursor_from_name(active.then_some("pointer"));
            if view::set_hover(&window, x, y) {
                view::redraw_map(&window);
                update_detail(&window);
            }
        });
        let weak = Rc::downgrade(window);
        motion.connect_leave(move |_| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if view::clear_hover(&window) {
                view::redraw_map(&window);
                update_detail(&window);
            }
        });
        window.drawing.add_controller(motion);
    }
    window.drawing.set_tooltip_text(Some(
        "Click a tile to show it on a Chart\nMiddle-click a tile to open a new Chart tab",
    ));
    let press_point = Rc::new(std::cell::Cell::new((0.0_f64, 0.0_f64)));
    let press_valid = Rc::new(std::cell::Cell::new(false));
    let dragged = Rc::new(std::cell::Cell::new(false));
    {
        let click = gtk4::GestureClick::new();
        click.set_button(1);
        let press_point_press = press_point.clone();
        let press_valid_press = press_valid.clone();
        let dragged_press = dragged.clone();
        click.connect_pressed(move |gesture, _, x, y| {
            let (x, y) = crate::gui::ui_scale::logical_point(x, y, theme::ui_factor());
            press_point_press.set((x, y));
            dragged_press.set(false);
            press_valid_press.set(
                !gesture
                    .current_event_state()
                    .contains(gtk4::gdk::ModifierType::CONTROL_MASK),
            );
        });
        let weak = Rc::downgrade(window);
        let press_point_release = press_point.clone();
        let press_valid_release = press_valid.clone();
        let dragged_release = dragged.clone();
        click.connect_released(move |gesture, presses, _, _| {
            if !press_valid_release.get()
                || dragged_release.get()
                || gesture
                    .current_event_state()
                    .contains(gtk4::gdk::ModifierType::CONTROL_MASK)
            {
                return;
            }
            let Some(window) = weak.upgrade() else {
                return;
            };
            let (x, y) = press_point_release.get();
            if let Some(sector) = view::header_at(&window, x, y) {
                let focused = window.state.borrow().focus.clone();
                let next = if focused.as_deref() == Some(sector.as_str()) {
                    None
                } else {
                    Some(sector)
                };
                set_focus(&window, next);
                return;
            }
            if presses == 1 {
                if let Some(index) = view::hit_test(&window, x, y) {
                    activate_tile(&window, index);
                }
            }
        });
        window.drawing.add_controller(click);
    }
    {
        let weak = Rc::downgrade(window);
        crate::gui::widgets::on_middle_click(&window.drawing, move |x, y| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let (x, y) = crate::gui::ui_scale::logical_point(x, y, theme::ui_factor());
            if let Some(index) = view::hit_test(&window, x, y) {
                activate_tile_in_new_tab(&window, index);
            }
        });
    }
    {
        let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        let weak = Rc::downgrade(window);
        scroll.connect_scroll(move |controller, _dx, dy| {
            let Some(window) = weak.upgrade() else {
                return gtk4::glib::Propagation::Proceed;
            };
            if let Some((x, y)) = controller
                .current_event()
                .and_then(|event| event.position())
            {
                window.pointer.set(crate::gui::ui_scale::logical_point(
                    x,
                    y,
                    theme::ui_factor(),
                ));
            }
            let (x, y) = window.pointer.get();
            let factor = if dy < 0.0 { 1.15 } else { 1.0 / 1.15 };
            if view::zoom_at(&window, x, y, factor) {
                view::redraw_map(&window);
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        });
        window.drawing.add_controller(scroll);
    }
    {
        let drag = gtk4::GestureDrag::new();
        drag.set_button(1);
        let last = Rc::new(std::cell::Cell::new((0.0_f64, 0.0_f64)));
        let panning = Rc::new(std::cell::Cell::new(false));
        {
            let panning = panning.clone();
            let last = last.clone();
            let dragged = dragged.clone();
            drag.connect_drag_begin(move |_, _, _| {
                panning.set(true);
                dragged.set(false);
                last.set((0.0, 0.0));
            });
        }
        {
            let panning = panning.clone();
            let last = last.clone();
            let dragged = dragged.clone();
            let weak = Rc::downgrade(window);
            drag.connect_drag_update(move |_, offset_x, offset_y| {
                let factor = theme::ui_factor();
                let offset_x = offset_x / factor;
                let offset_y = offset_y / factor;
                if offset_x.abs() + offset_y.abs() > 4.0 {
                    dragged.set(true);
                }
                if !panning.get() {
                    return;
                }
                let Some(window) = weak.upgrade() else {
                    return;
                };
                let (last_x, last_y) = last.get();
                let changed = view::pan_by(&window, offset_x - last_x, offset_y - last_y);
                last.set((offset_x, offset_y));
                if changed {
                    view::redraw_map(&window);
                }
            });
        }
        {
            let panning = panning.clone();
            drag.connect_drag_end(move |_, _, _| panning.set(false));
        }
        window.drawing.add_controller(drag);
    }
    {
        let key = gtk4::EventControllerKey::new();
        let weak = Rc::downgrade(window);
        key.connect_key_pressed(move |_, keyval, _, _| {
            if keyval != gtk4::gdk::Key::Escape {
                return gtk4::glib::Propagation::Proceed;
            }
            let Some(window) = weak.upgrade() else {
                return gtk4::glib::Propagation::Proceed;
            };
            if !window.active.get() {
                return gtk4::glib::Propagation::Proceed;
            }
            let busy = window.state.borrow().focus.is_some() || window.zoom.get() > 1.001;
            if busy {
                reset_view(&window);
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        });
        window.page.add_controller(key);
    }
    {
        let weak = Rc::downgrade(window);
        window.sidebar.connect_row_selected(move |_, row| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let Some(row) = row else {
                return;
            };
            let id = row.widget_name().to_string();
            if id.is_empty() {
                return;
            }
            let source = {
                let store = window.store.borrow();
                HeatmapSource::parse(&id, &store)
            };
            if let Some(source) = source {
                select_source(&window, source);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.sidebar_filter.connect_changed(move |_| {
            if let Some(window) = weak.upgrade() {
                sidebar::apply_filter(&window);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.focus_back.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                reset_view(&window);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.new_button.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                editor::open_editor(&window, None);
            }
        });
    }
}
