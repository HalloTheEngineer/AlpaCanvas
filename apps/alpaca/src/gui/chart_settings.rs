//! Chart style settings: candles, grid, and volume.

use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::Orientation;
use std::cell::RefCell;
use std::rc::Rc;

use crate::gui::chart_style::{CandleStyle, ChartStyle, GridStyle};
use crate::gui::persist::persist;
use crate::gui::settings::{section_label, settings_row};
use crate::gui::theme;

fn candle_offset_input(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> gtk4::SpinButton {
    let spin = gtk4::SpinButton::with_range(0.0, i64::MAX as f64, 1.0);
    spin.set_digits(0);
    spin.set_numeric(true);
    spin.set_alignment(0.5);
    spin.set_width_chars(12);
    spin.set_valign(gtk4::Align::Center);
    spin.set_value(state.borrow().chart_prefs.candle_offset as f64);

    let state = state.clone();
    let options = options.clone();
    spin.connect_value_changed(move |spin| {
        // Float-to-int conversion saturates at the representation limits.
        let value = spin.value().max(0.0) as i64;
        let changed = {
            let mut state = state.borrow_mut();
            super::chart_widget::set_candle_offset(&mut state, value)
        };
        if !changed {
            return;
        }
        persist(&options, &state);
        super::chart_widget::blend_auto_range(&state);
        super::chart_widget::queue_chart_redraw();
    });
    spin
}

pub(crate) fn appearance(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.append(&section_label("PRICE SERIES & GRID"));

    let current = state.borrow().chart_prefs.style;

    // Candle style
    let labels = CandleStyle::ALL
        .iter()
        .map(|style| style.label())
        .collect::<Vec<_>>();
    let candle = crate::gui::widgets::custom_drop_down(&labels);
    candle.set_valign(gtk4::Align::Center);
    candle.set_selected(
        CandleStyle::ALL
            .iter()
            .position(|style| *style == current.candle)
            .unwrap_or(0) as u32,
    );
    {
        let state = state.clone();
        let options = options.clone();
        candle.connect_selected_notify(move |dropdown| {
            let Some(style) = CandleStyle::ALL.get(dropdown.selected() as usize).copied() else {
                return;
            };
            if state.borrow().chart_prefs.style.candle == style {
                return;
            }
            state.borrow_mut().chart_prefs.style.candle = style;
            persist(&options, &state);
            super::chart_widget::blend_auto_range(&state);
            super::chart_widget::queue_chart_redraw();
        });
    }
    body.append(&settings_row(
        "Chart style",
        "Filled, hollow, OHLC, Heikin Ashi, close line, or close area. Indicators and volume stay raw.",
        &candle,
    ));

    // Wick width
    let widths = ChartStyle::WICK_WIDTHS
        .iter()
        .map(|width| format!("{width} px"))
        .collect::<Vec<_>>();
    let width_refs = widths.iter().map(String::as_str).collect::<Vec<_>>();
    let wick = crate::gui::widgets::custom_drop_down(&width_refs);
    wick.set_valign(gtk4::Align::Center);
    wick.set_selected(
        ChartStyle::WICK_WIDTHS
            .iter()
            .position(|width| *width == current.wick_width)
            .unwrap_or(0) as u32,
    );
    {
        let state = state.clone();
        let options = options.clone();
        wick.connect_selected_notify(move |dropdown| {
            let Some(width) = ChartStyle::WICK_WIDTHS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if state.borrow().chart_prefs.style.wick_width == width {
                return;
            }
            state.borrow_mut().chart_prefs.style.wick_width = width;
            persist(&options, &state);
            theme::queue_redraw();
        });
    }
    body.append(&settings_row(
        "Series width",
        "Stroke width for wicks, OHLC bars, and line/area series.",
        &wick,
    ));

    // Grid style
    let labels = GridStyle::ALL
        .iter()
        .map(|style| style.label())
        .collect::<Vec<_>>();
    let grid = crate::gui::widgets::custom_drop_down(&labels);
    grid.set_valign(gtk4::Align::Center);
    grid.set_selected(
        GridStyle::ALL
            .iter()
            .position(|style| *style == current.grid)
            .unwrap_or(0) as u32,
    );
    {
        let state = state.clone();
        let options = options.clone();
        grid.connect_selected_notify(move |dropdown| {
            let Some(style) = GridStyle::ALL.get(dropdown.selected() as usize).copied() else {
                return;
            };
            if state.borrow().chart_prefs.style.grid == style {
                return;
            }
            state.borrow_mut().chart_prefs.style.grid = style;
            persist(&options, &state);
            theme::queue_redraw();
        });
    }
    body.append(&settings_row(
        "Grid",
        "Solid, dashed, or dotted price and time lines. Session breaks stay solid.",
        &grid,
    ));

    body.append(&section_label("PRICE SCALE"));

    // Logarithmic price axis
    let log_scale = crate::gui::widgets::switch();
    log_scale.set_valign(gtk4::Align::Center);
    log_scale.set_active(state.borrow().chart_prefs.log_scale);
    {
        let state = state.clone();
        let options = options.clone();
        log_scale.connect_active_notify(move |switch| {
            let active = switch.is_active();
            {
                let mut state = state.borrow_mut();
                if state.chart_prefs.log_scale == active {
                    return;
                }
                state.chart_prefs.log_scale = active;
            }
            persist(&options, &state);
            super::chart_widget::blend_auto_range(&state);
            super::chart_widget::queue_chart_redraw();
        });
    }
    body.append(&settings_row(
        "Logarithmic price scale",
        "Space prices by percentage change instead of dollars. Non-positive ranges fall back to linear.",
        &log_scale,
    ));

    body.append(&section_label("CHART LAYOUT"));
    body.append(&settings_row(
        "Candle offset",
        "Blank slots right of the latest bar. Manual pan positions stay relative to this default.",
        &candle_offset_input(state, options),
    ));

    body.append(&section_label("VOLUME"));

    // Volume
    let volume = crate::gui::widgets::switch();
    volume.set_valign(gtk4::Align::Center);
    volume.set_active(current.volume);
    {
        let state = state.clone();
        let options = options.clone();
        volume.connect_active_notify(move |switch| {
            let active = switch.is_active();
            if state.borrow().chart_prefs.style.volume == active {
                return;
            }
            state.borrow_mut().chart_prefs.style.volume = active;
            persist(&options, &state);
            theme::queue_redraw();
        });
    }
    body.append(&settings_row(
        "Volume",
        "Show the volume strip below the candles. Hiding it gives the price pane the full height.",
        &volume,
    ));

    // Volume opacity
    let labels = ChartStyle::OPACITIES
        .iter()
        .map(|opacity| format!("{opacity}%"))
        .collect::<Vec<_>>();
    let label_refs = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let opacity = crate::gui::widgets::custom_drop_down(&label_refs);
    opacity.set_valign(gtk4::Align::Center);
    opacity.set_selected(
        ChartStyle::OPACITIES
            .iter()
            .position(|value| *value == current.volume_opacity)
            .unwrap_or(0) as u32,
    );
    {
        let state = state.clone();
        let options = options.clone();
        opacity.connect_selected_notify(move |dropdown| {
            let Some(value) = ChartStyle::OPACITIES
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if state.borrow().chart_prefs.style.volume_opacity == value {
                return;
            }
            state.borrow_mut().chart_prefs.style.volume_opacity = value;
            persist(&options, &state);
            theme::queue_redraw();
        });
    }
    body.append(&settings_row(
        "Volume opacity",
        "Scales the theme's volume colors. The theme still sets the base color.",
        &opacity,
    ));

    // Extended-hours dimming
    let labels = ChartStyle::EXTENDED_OPACITIES
        .iter()
        .map(|opacity| format!("{opacity}%"))
        .collect::<Vec<_>>();
    let label_refs = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let extended = crate::gui::widgets::custom_drop_down(&label_refs);
    extended.set_valign(gtk4::Align::Center);
    extended.set_selected(
        ChartStyle::EXTENDED_OPACITIES
            .iter()
            .position(|value| *value == current.extended_opacity)
            .unwrap_or(1) as u32,
    );
    {
        let state = state.clone();
        let options = options.clone();
        extended.connect_selected_notify(move |dropdown| {
            let Some(value) = ChartStyle::EXTENDED_OPACITIES
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if state.borrow().chart_prefs.style.extended_opacity == value {
                return;
            }
            state.borrow_mut().chart_prefs.style.extended_opacity = value;
            persist(&options, &state);
            theme::queue_redraw();
        });
    }
    body.append(&settings_row(
        "Extended-hours dimming",
        "Opacity of pre- and post-market candles when Ext is on.",
        &extended,
    ));

    body
}
