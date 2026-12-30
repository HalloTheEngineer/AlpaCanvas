//! Session state and commands for chart Volume Profile.

use crate::gui::state as ui_state;
use crate::gui::{chart_series, chart_style, chart_widget, replay, AppState};
use alpa_domain::Bar;
use gtk4::prelude::*;
use gtk4::DrawingArea;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) mod controls;

use super::chart_style::{VolumeProfileRangeMode, VolumeProfileStyle};
use alpa_chart::{compute_fixed_volume_profile, compute_volume_profile, VolumeProfile};
use chrono::{DateTime, Utc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FixedRange {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

impl FixedRange {
    pub fn new(first: DateTime<Utc>, second: DateTime<Utc>) -> Self {
        if first <= second {
            Self {
                start: first,
                end: second,
            }
        } else {
            Self {
                start: second,
                end: first,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct VolumeProfileSession {
    pub armed: bool,
    pub anchor: Option<DateTime<Utc>>,
    pub fixed: Option<FixedRange>,
}

/// Whether the active fixed range extends beyond the replay display prefix.
pub(crate) fn replay_blocked(state: &AppState) -> bool {
    state.chart_prefs.style.volume_profile.range == VolumeProfileRangeMode::Fixed
        && state.viewport.volume_profile.fixed.is_some_and(|fixed| {
            state
                .replay
                .session
                .as_ref()
                .is_some_and(|replay| fixed.end > replay.cursor_bar().time)
        })
}

/// Calculate the active profile for a rendered or diagnostic viewport.
pub(crate) fn calculate(
    state: &AppState,
    all: &[Bar],
    start: usize,
    data_len: usize,
    low: f64,
    high: f64,
) -> Option<VolumeProfile> {
    let prefs = state.chart_prefs.style.volume_profile;
    if !prefs.enabled {
        return None;
    }
    let rows = usize::from(prefs.rows);
    let value_area = f64::from(prefs.value_area);
    match prefs.range {
        VolumeProfileRangeMode::Visible => {
            let end = start.checked_add(data_len)?.min(all.len());
            let bars = all.get(start..end)?;
            compute_volume_profile(bars, rows, low, high, value_area)
        }
        VolumeProfileRangeMode::Fixed => {
            let fixed = state.viewport.volume_profile.fixed?;
            if replay_blocked(state) {
                return None;
            }
            compute_fixed_volume_profile(all, fixed.start, fixed.end, rows, value_area)
        }
    }
}

pub(crate) fn selection_text(state: &AppState) -> String {
    if !state.viewport.volume_profile.armed {
        return String::new();
    }
    if state.viewport.volume_profile.anchor.is_some() {
        "VP · click second loaded bar · Esc to cancel".to_string()
    } else {
        "VP · click first loaded bar · Esc to cancel".to_string()
    }
}

fn stop_selection(state: &mut AppState) {
    state.viewport.volume_profile.armed = false;
    state.viewport.volume_profile.anchor = None;
}

pub(crate) fn clear_context(state: &mut AppState) {
    let had_profile = state.viewport.volume_profile != VolumeProfileSession::default()
        || state.status.starts_with("VP");
    state.viewport.volume_profile = VolumeProfileSession::default();
    if had_profile {
        state.status = format!(
            "Live · {} · {}",
            state.selection.symbol,
            state.selection.timeframe.as_api()
        );
    }
}

pub(crate) fn cancel_armed(state: &mut AppState) -> bool {
    if !state.viewport.volume_profile.armed {
        return false;
    }
    stop_selection(state);
    state.status = "VP · selection cancelled".to_string();
    true
}

/// Arm or cancel fixed-range selection. Selection is session-only.
pub(crate) fn arm(state: &mut AppState) -> bool {
    if state.viewport.volume_profile.armed {
        return cancel_armed(state);
    }
    if state.viewport.view != ui_state::ChartView::Chart {
        return false;
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    if chart_series::series(state, &key).is_none_or(|bars| bars.is_empty()) {
        state.status = "VP · loaded chart bars are required".to_string();
        return false;
    }
    state.replay.armed = false;
    state.chart_prefs.style.volume_profile.enabled = true;
    state.chart_prefs.style.volume_profile.range = VolumeProfileRangeMode::Fixed;
    state.viewport.volume_profile.armed = true;
    state.viewport.volume_profile.anchor = None;
    let status = selection_text(state);
    state.status = status;
    replay::controls::sync(state);
    true
}

fn bar_time_at(state: &AppState, width: f64, height: f64, x: f64, y: f64) -> Option<DateTime<Utc>> {
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = chart_series::series(state, &key)?;
    let (_, layout) = chart_widget::chart_view(state, all, width, height)?;
    if !chart_widget::drawing_bounds(&layout).contains(x, y) {
        return None;
    }
    let index = usize::try_from(layout.global_bar_index_at(x)?).ok()?;
    all.get(index).map(|bar| bar.time)
}

/// Handle a chart click only while fixed-range selection is armed.
pub(crate) fn click(
    state: &Rc<RefCell<AppState>>,
    area: &DrawingArea,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> bool {
    if !state.borrow().viewport.volume_profile.armed {
        return false;
    }
    let time = {
        let state = state.borrow();
        bar_time_at(&state, width, height, x, y)
    };
    {
        let mut state = state.borrow_mut();
        if let Some(time) = time {
            if let Some(first) = state.viewport.volume_profile.anchor {
                state.viewport.volume_profile.fixed = Some(FixedRange::new(first, time));
                stop_selection(&mut state);
                state.status = "VP · fixed range selected".to_string();
            } else {
                state.viewport.volume_profile.anchor = Some(time);
                let status = selection_text(&state);
                state.status = status;
            }
        } else {
            state.status = "VP · selection requires a loaded bar".to_string();
        }
    }
    controls::sync(&state.borrow());
    area.queue_draw();
    true
}

fn set_fixed_indices(state: &mut AppState, first: usize, second: usize) -> bool {
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let Some(bars) = chart_series::series(state, &key) else {
        return false;
    };
    let (Some(first), Some(second)) = (bars.get(first), bars.get(second)) else {
        return false;
    };
    state.viewport.volume_profile.fixed = Some(FixedRange::new(first.time, second.time));
    stop_selection(state);
    state.chart_prefs.style.volume_profile.enabled = true;
    state.chart_prefs.style.volume_profile.range = VolumeProfileRangeMode::Fixed;
    state.status = "VP · fixed range selected".to_string();
    true
}

/// Execute a toolbar or developer command.
pub(crate) fn command(state: &mut AppState, raw: &str) -> bool {
    let raw = raw.trim();
    match raw {
        "on" => {
            state.chart_prefs.style.volume_profile.enabled = true;
            state.status = "VP · enabled".to_string();
            return true;
        }
        "off" => {
            state.chart_prefs.style.volume_profile.enabled = false;
            stop_selection(state);
            state.status = "VP · disabled".to_string();
            return true;
        }
        "visible" | "fixed" => {
            state.chart_prefs.style.volume_profile.range = if raw == "visible" {
                VolumeProfileRangeMode::Visible
            } else {
                VolumeProfileRangeMode::Fixed
            };
            stop_selection(state);
            state.status = if raw == "visible" {
                "VP · visible range".to_string()
            } else if state.viewport.volume_profile.fixed.is_some() {
                "VP · fixed range".to_string()
            } else {
                "VP · choose fixed range".to_string()
            };
            return true;
        }
        "arm" => return arm(state),
        "cancel" => return cancel_armed(state),
        "clear" => {
            state.viewport.volume_profile.fixed = None;
            stop_selection(state);
            state.status = "VP · fixed range cleared".to_string();
            return true;
        }
        "split:on" | "split:off" => {
            state.chart_prefs.style.volume_profile.split = raw == "split:on";
            return true;
        }
        _ => {}
    }
    if let Some(value) = raw.strip_prefix("rows:") {
        let Ok(rows) = value.parse::<u8>() else {
            return false;
        };
        if !VolumeProfileStyle::ROWS.contains(&rows) {
            return false;
        }
        state.chart_prefs.style.volume_profile.rows = rows;
        return true;
    }
    if let Some(value) = raw.strip_prefix("value-area:") {
        let Ok(value_area) = value.parse::<u8>() else {
            return false;
        };
        if !VolumeProfileStyle::VALUE_AREAS.contains(&value_area) {
            return false;
        }
        state.chart_prefs.style.volume_profile.value_area = value_area;
        return true;
    }
    if let Some(value) = raw.strip_prefix("opacity:") {
        let Ok(opacity) = value.parse::<u8>() else {
            return false;
        };
        if !chart_style::ChartStyle::OPACITIES.contains(&opacity) {
            return false;
        }
        state.chart_prefs.style.volume_profile.opacity = opacity;
        return true;
    }
    if let Some(value) = raw.strip_prefix("width:") {
        let Ok(width) = value.parse::<u8>() else {
            return false;
        };
        if !VolumeProfileStyle::WIDTHS.contains(&width) {
            return false;
        }
        state.chart_prefs.style.volume_profile.width = width;
        return true;
    }
    if let Some(value) = raw.strip_prefix("range:") {
        let Some((first, second)) = value.split_once(':') else {
            return false;
        };
        let (Ok(first), Ok(second)) = (first.parse::<usize>(), second.parse::<usize>()) else {
            return false;
        };
        return set_fixed_indices(state, first, second);
    }
    false
}

pub(crate) fn dev_status(state: &AppState) -> serde_json::Value {
    let prefs = state.chart_prefs.style.volume_profile;
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let profile = chart_series::series(state, &key).and_then(|all| {
        let (view, layout) = chart_widget::chart_view(state, all, 800.0, 600.0)?;
        calculate(state, all, view.start, view.data_len, layout.lo, layout.hi)
    });
    let row_volumes = profile
        .as_ref()
        .map(|profile| {
            profile
                .rows
                .iter()
                .map(|row| row.volume)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    serde_json::json!({
        "enabled": prefs.enabled,
        "range": prefs.range.as_id(),
        "rows": prefs.rows,
        "value_area": prefs.value_area,
        "split": prefs.split,
        "opacity": prefs.opacity,
        "width": prefs.width,
        "armed": state.viewport.volume_profile.armed,
        "anchor": state.viewport.volume_profile.anchor.map(|time| time.to_rfc3339()),
        "fixed": state.viewport.volume_profile.fixed.map(|fixed| serde_json::json!({
            "start": fixed.start.to_rfc3339(),
            "end": fixed.end.to_rfc3339(),
        })),
        "replay_blocked": replay_blocked(state),
        "calculated": profile.is_some(),
        "computed_rows": profile.as_ref().map(|profile| profile.rows.len()),
        "total_volume": profile.as_ref().map(|profile| profile.total_volume),
        "poc_price": profile.as_ref().map(|profile| profile.poc_price()),
        "value_area_low": profile.as_ref().map(|profile| profile.value_area_low()),
        "value_area_high": profile.as_ref().map(|profile| profile.value_area_high()),
        "row_volumes": row_volumes,
    })
}
