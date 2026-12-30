//! Session-only Bar Replay for the active price chart.

use crate::gui::state as ui_state;
use crate::gui::{chart_series, chart_widget, AppState};
use gtk4::prelude::*;
use gtk4::DrawingArea;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) mod controls;
mod model;

pub(crate) use model::{ReplaySession, ReplayView};

use crate::gui::chart_offset;
use alpa_chart::{entry_offset_with_default, ReplaySpeed};
use std::time::Instant;

fn capture_view(state: &AppState) -> ReplayView {
    ReplayView {
        offset: state.viewport.offset,
        visible: state.viewport.visible,
        price_range: state.viewport.price_range,
    }
}

/// View that tab persistence should save while a temporary replay is active.
pub(crate) fn workspace_view(state: &AppState) -> ReplayView {
    state
        .replay
        .session
        .as_ref()
        .map(|session| session.return_view)
        .unwrap_or_else(|| capture_view(state))
}

pub(crate) fn status_text(state: &AppState) -> String {
    if let Some(session) = state.replay.session.as_ref() {
        let time =
            alpa_chart::detailed_time_label(session.cursor_bar().time, state.selection.timeframe);
        return format!(
            "REPLAY · {} · bar {}/{} · {} · {}",
            time,
            session.cursor.index() + 1,
            session.snapshot.len(),
            if session.playing { "playing" } else { "paused" },
            session.speed.label()
        );
    }
    if state.replay.armed {
        return "REPLAY · click a loaded bar · Esc to cancel".to_string();
    }
    String::new()
}

fn finish_transition(state: &mut AppState) {
    chart_widget::cancel_motion(state);
    state.chart_prefs.range_blend = None;
    state.chart_prefs.last_auto_range.set(None);
    state.viewport.measure = None;
    state.drawings.draft = None;
    state.drawings.drag = None;
    state.viewport.hover = None;
    let status = status_text(state);
    state.status = status;
}

pub(crate) fn arm(state: &mut AppState) -> bool {
    if state.replay.session.is_some() || state.viewport.view != ui_state::ChartView::Chart {
        return false;
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    if chart_series::series(state, &key).is_none_or(|bars| bars.is_empty()) {
        state.status = "REPLAY · loaded chart bars are required".to_string();
        return false;
    }
    crate::gui::volume_profile::cancel_armed(state);
    state.replay.armed = true;
    let status = status_text(state);
    state.status = status;
    crate::gui::volume_profile::controls::sync(state);
    true
}

pub(crate) fn start(state: &mut AppState, index: usize) -> bool {
    if state.replay.session.is_some() {
        exit(state);
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let Some(snapshot) = chart_series::series(state, &key).map(|bars| bars.to_vec()) else {
        return false;
    };
    if index >= snapshot.len() {
        state.status = "REPLAY · start must be a loaded bar".to_string();
        return false;
    }
    crate::gui::volume_profile::cancel_armed(state);
    let old_len = snapshot.len();
    let return_view = capture_view(state);
    state.replay.generation = state.replay.generation.wrapping_add(1);
    let generation = state.replay.generation;
    let Some(session) = ReplaySession::new(key, generation, snapshot, index, return_view) else {
        return false;
    };
    state.viewport.offset = entry_offset_with_default(
        old_len,
        index,
        state.viewport.visible,
        state.viewport.offset,
        chart_offset::latest(state.chart_prefs.candle_offset),
    );
    state.replay.session = Some(session);
    state.replay.armed = false;
    finish_transition(state);
    true
}

/// Exit replay and restore the saved live viewport. Context changes call this
/// before applying the destination symbol, timeframe, or tab session.
pub(crate) fn exit(state: &mut AppState) -> bool {
    let changed = state.replay.session.is_some() || state.replay.armed;
    state.replay.armed = false;
    let Some(session) = state.replay.session.take() else {
        if changed {
            finish_transition(state);
            state.status = format!(
                "Live · {} · {}",
                state.selection.symbol,
                state.selection.timeframe.as_api()
            );
        }
        return changed;
    };
    state.viewport.offset = session.return_view.offset;
    state.viewport.visible = session.return_view.visible;
    state.viewport.price_range = session.return_view.price_range;
    finish_transition(state);
    state.status = format!(
        "Live · {} · {}",
        state.selection.symbol,
        state.selection.timeframe.as_api()
    );
    true
}

/// Terminate transient chart modes before a symbol, timeframe, source, or tab change.
pub(crate) fn exit_context(state: &mut AppState) -> bool {
    let changed = exit(state);
    crate::gui::volume_profile::clear_context(state);
    changed
}

/// Step manually. Manual stepping always pauses automatic playback.
pub(crate) fn step(state: &mut AppState, forward: bool) -> bool {
    let Some(session) = state.replay.session.as_mut() else {
        return false;
    };
    if forward {
        session.step_forward();
    } else {
        session.step_backward();
    }
    finish_transition(state);
    true
}

pub(crate) fn set_playing(state: &mut AppState, playing: bool) -> bool {
    let Some(session) = state.replay.session.as_mut() else {
        return false;
    };
    session.set_playing(playing, Instant::now());
    finish_transition(state);
    true
}

pub(crate) fn toggle_playing(state: &mut AppState) -> bool {
    let Some(session) = state.replay.session.as_ref() else {
        return false;
    };
    let playing = !session.playing;
    set_playing(state, playing)
}

pub(crate) fn set_speed(state: &mut AppState, speed: ReplaySpeed) -> bool {
    let Some(session) = state.replay.session.as_mut() else {
        return false;
    };
    session.set_speed(speed, Instant::now());
    finish_transition(state);
    true
}

pub(crate) fn timer_tick(state: &mut AppState, now: Instant) -> bool {
    let Some(session) = state.replay.session.as_mut() else {
        return false;
    };
    let changed = session.timer_tick(now);
    if changed {
        finish_transition(state);
    }
    changed
}

/// Execute a UI or developer command. Returns false when replay is not active
/// or the command is unknown, allowing normal shortcut handling to continue.
pub(crate) fn command(state: &mut AppState, raw: &str) -> bool {
    let raw = raw.trim();
    match raw {
        "arm" => return arm(state),
        "cancel" | "exit" => return exit(state),
        "forward" => return step(state, true),
        "backward" => return step(state, false),
        "play" => return set_playing(state, true),
        "pause" => return set_playing(state, false),
        "toggle" => return toggle_playing(state),
        _ => {}
    }
    if let Some(index) = raw.strip_prefix("start:") {
        return index
            .parse::<usize>()
            .ok()
            .is_some_and(|index| start(state, index));
    }
    if let Some(speed) = raw.strip_prefix("speed:") {
        return ReplaySpeed::parse(speed).is_some_and(|speed| set_speed(state, speed));
    }
    false
}

fn bar_index_at(state: &AppState, width: f64, height: f64, x: f64, y: f64) -> Option<usize> {
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = chart_series::series(state, &key)?;
    let (_, layout) = chart_widget::chart_view(state, all, width, height)?;
    if !chart_widget::drawing_bounds(&layout).contains(x, y) {
        return None;
    }
    let index = usize::try_from(layout.global_bar_index_at(x)?).ok()?;
    (index < all.len()).then_some(index)
}

/// Handle a chart click only while start-bar selection is armed.
pub(crate) fn click(
    state: &Rc<RefCell<AppState>>,
    area: &DrawingArea,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> bool {
    if !state.borrow().replay.armed {
        return false;
    }
    let index = {
        let state = state.borrow();
        bar_index_at(&state, width, height, x, y)
    };
    {
        let mut state = state.borrow_mut();
        if let Some(index) = index {
            start(&mut state, index);
        } else {
            state.status = "REPLAY · start must be a loaded bar".to_string();
        }
    }
    controls::sync(&state.borrow());
    area.queue_draw();
    true
}

pub(crate) fn dev_status(state: &AppState) -> serde_json::Value {
    let session = state.replay.session.as_ref();
    serde_json::json!({
        "active": session.is_some(),
        "armed": state.replay.armed,
        "playing": session.is_some_and(|session| session.playing),
        "speed": session.map(|session| session.speed.label()),
        "cursor": session.map(|session| session.cursor.index()),
        "cursor_time": session.map(|session| session.cursor_bar().time.to_rfc3339()),
        "snapshot_bars": session.map(|session| session.snapshot.len()),
        "display_bars": session.map(|session| session.visible_bars().len()),
        "return_view": session.map(|session| serde_json::json!({
            "offset": session.return_view.offset,
            "visible": session.return_view.visible,
            "price_range": session.return_view.price_range,
        })),
    })
}
