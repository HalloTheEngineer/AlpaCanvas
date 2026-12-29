//! GTK controls and the single playback timer for Bar Replay.

use super::{command, set_playing, set_speed, status_text, timer_tick};
use crate::gui::AppState;
use alpa_chart::ReplaySpeed;
use gtk4::prelude::*;
use gtk4::{glib, pango, Button, DrawingArea, DropDown, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
struct UiSnapshot {
    active: bool,
    armed: bool,
    playing: bool,
    speed: Option<ReplaySpeed>,
    label: String,
    status: String,
}

impl UiSnapshot {
    fn capture(state: &AppState) -> Self {
        let session = state.replay.session.as_ref();
        let label = status_text(state);
        let label = label
            .strip_prefix("REPLAY · ")
            .unwrap_or(&label)
            .to_string();
        Self {
            active: session.is_some(),
            armed: state.replay.armed,
            playing: session.is_some_and(|session| session.playing),
            speed: session.map(|session| session.speed),
            label,
            status: state.status.clone(),
        }
    }
}

struct Controls {
    start: Button,
    notice: Label,
    playback: gtk4::Box,
    cursor: Label,
    play: Button,
    speed: DropDown,
    status: Label,
    last: UiSnapshot,
}

thread_local! {
    static CONTROLS: RefCell<Option<Controls>> = const { RefCell::new(None) };
}

/// Synchronize widgets from shared state. Called after state borrows are dropped.
pub(crate) fn sync(state: &AppState) {
    let next = UiSnapshot::capture(state);
    CONTROLS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(controls) = slot.as_mut() else {
            return;
        };
        if controls.last == next {
            return;
        }
        let replay_edge = next.active || next.armed || controls.last.active || controls.last.armed;
        controls.last = next.clone();
        controls.start.set_visible(!next.active);
        controls
            .start
            .set_label(if next.armed { "Cancel" } else { "Replay" });
        controls.playback.set_visible(next.active);
        controls.cursor.set_text(&next.label);
        controls.cursor.set_tooltip_text(Some(&next.label));
        let notice = if !next.active && !next.status.is_empty() && next.status.starts_with("REPLAY")
        {
            next.status.as_str()
        } else {
            ""
        };
        controls.notice.set_text(notice);
        controls.notice.set_visible(!notice.is_empty());
        if replay_edge {
            controls.status.set_text(&next.status);
        }
        controls.play.set_icon_name(if next.playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        });
        controls.play.set_tooltip_text(Some(if next.playing {
            "Pause replay (Space)"
        } else {
            "Play replay (Space)"
        }));
        if let Some(speed) = next.speed {
            let selected = ReplaySpeed::ALL
                .iter()
                .position(|candidate| *candidate == speed)
                .unwrap_or(1) as u32;
            if controls.speed.selected() != selected {
                controls.speed.set_selected(selected);
            }
        }
    });
}

fn run(state: &Rc<RefCell<AppState>>, chart: &DrawingArea, raw: &str) {
    let changed = {
        let mut state = state.borrow_mut();
        command(&mut state, raw)
    };
    sync(&state.borrow());
    if changed {
        chart.queue_draw();
    }
}

fn button(icon: &str, tooltip: &str) -> Button {
    let button = Button::from_icon_name(icon);
    button.add_css_class("flat");
    button.add_css_class("tf");
    button.set_tooltip_text(Some(tooltip));
    button
}

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    chart: &DrawingArea,
    status: &Label,
) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 6);
    row.add_css_class("replay-controls");
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_bottom(4);

    let start = Button::with_label("Replay");
    start.add_css_class("flat");
    start.add_css_class("tf");
    start.set_tooltip_text(Some("Choose a loaded bar at which to start Bar Replay"));
    {
        let state = state.clone();
        let chart = chart.clone();
        start.connect_clicked(move |_| {
            let armed = state.borrow().replay.armed;
            run(&state, &chart, if armed { "cancel" } else { "arm" });
        });
    }
    row.append(&start);

    let notice = Label::new(None);
    notice.add_css_class("caption");
    notice.add_css_class("dim-label");
    notice.set_hexpand(true);
    notice.set_xalign(0.0);
    notice.set_ellipsize(pango::EllipsizeMode::End);
    notice.set_width_chars(12);
    notice.set_max_width_chars(36);
    notice.set_visible(false);
    row.append(&notice);

    let playback = gtk4::Box::new(Orientation::Horizontal, 6);
    playback.set_hexpand(true);
    playback.set_visible(false);
    let backward = button("media-skip-backward-symbolic", "Previous replay bar (Left)");
    {
        let state = state.clone();
        let chart = chart.clone();
        backward.connect_clicked(move |_| run(&state, &chart, "backward"));
    }
    playback.append(&backward);

    let play = button("media-playback-start-symbolic", "Play replay (Space)");
    {
        let state = state.clone();
        let chart = chart.clone();
        play.connect_clicked(move |_| run(&state, &chart, "toggle"));
    }
    playback.append(&play);

    let forward = button("media-skip-forward-symbolic", "Next replay bar (Right)");
    {
        let state = state.clone();
        let chart = chart.clone();
        forward.connect_clicked(move |_| run(&state, &chart, "forward"));
    }
    playback.append(&forward);

    let labels = ReplaySpeed::ALL.map(|speed| speed.label());
    let speed = crate::gui::widgets::custom_drop_down(&labels);
    speed.set_valign(gtk4::Align::Center);
    speed.set_selected(1);
    speed.set_tooltip_text(Some("Replay speed"));
    {
        let state = state.clone();
        let chart = chart.clone();
        speed.connect_selected_notify(move |dropdown| {
            let Some(speed) = ReplaySpeed::ALL.get(dropdown.selected() as usize).copied() else {
                return;
            };
            if state
                .borrow()
                .replay
                .session
                .as_ref()
                .is_some_and(|session| session.speed == speed)
            {
                return;
            }
            let changed = {
                let mut state = state.borrow_mut();
                set_speed(&mut state, speed)
            };
            sync(&state.borrow());
            if changed {
                chart.queue_draw();
            }
        });
    }
    playback.append(&speed);

    let cursor = Label::new(None);
    cursor.add_css_class("caption");
    cursor.set_hexpand(true);
    cursor.set_xalign(0.0);
    cursor.set_ellipsize(pango::EllipsizeMode::End);
    cursor.set_width_chars(12);
    cursor.set_max_width_chars(28);

    let exit = Button::with_label("Exit");
    exit.add_css_class("flat");
    exit.add_css_class("tf");
    exit.set_tooltip_text(Some("Exit replay and restore the live view (Esc)"));
    {
        let state = state.clone();
        let chart = chart.clone();
        exit.connect_clicked(move |_| run(&state, &chart, "exit"));
    }
    playback.append(&exit);
    playback.append(&cursor);
    row.append(&playback);

    CONTROLS.with(|slot| {
        *slot.borrow_mut() = Some(Controls {
            start: start.clone(),
            notice: notice.clone(),
            playback: playback.clone(),
            cursor: cursor.clone(),
            play: play.clone(),
            speed: speed.clone(),
            status: status.clone(),
            last: UiSnapshot::capture(&state.borrow()),
        });
    });
    sync(&state.borrow());

    {
        let state = state.clone();
        let chart = chart.clone();
        glib::timeout_add_local(Duration::from_millis(100), move || {
            let changed = {
                let mut state = state.borrow_mut();
                if !chart.is_mapped()
                    && state
                        .replay
                        .session
                        .as_ref()
                        .is_some_and(|session| session.playing)
                {
                    set_playing(&mut state, false);
                    true
                } else {
                    timer_tick(&mut state, Instant::now())
                }
            };
            sync(&state.borrow());
            if changed {
                chart.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    }

    row
}
