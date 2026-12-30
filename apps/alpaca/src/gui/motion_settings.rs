//! Motion preferences in the settings dialog.

use crate::gui::persist::persist;
use crate::gui::settings;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

/// Apply the root-level class that disables CSS hover transitions.
pub(crate) fn apply_hover(root: &ApplicationWindow, enabled: bool) {
    if enabled {
        root.remove_css_class("motion-hover-off");
    } else {
        root.add_css_class("motion-hover-off");
    }
}

pub(crate) fn appearance(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    root: &ApplicationWindow,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.append(&settings::section_label("MOTION"));
    let current = state.borrow().settings.motion;

    let (zoom, _) = switch_row(
        state,
        options,
        "Smooth zoom",
        "Ease wheel zoom toward the pointer instead of stepping one bar window at a time.",
        current.zoom,
        |prefs, value| prefs.zoom = value,
    );
    body.append(&zoom);

    let (fit, _) = switch_row(
        state,
        options,
        "Animated fit",
        "Ease the chart into the F/fit window instead of jumping.",
        current.fit,
        |prefs, value| prefs.fit = value,
    );
    body.append(&fit);

    let (momentum, _) = switch_row(
        state,
        options,
        "Pan momentum",
        "Let a horizontal drag coast briefly after release.",
        current.momentum,
        |prefs, value| prefs.momentum = value,
    );
    body.append(&momentum);

    let (scroll, _) = switch_row(
        state,
        options,
        "Smooth scrolling",
        "Ease wheel and trackpad movement in lists, tables, and other scroll containers.",
        current.scroll,
        |prefs, value| {
            prefs.scroll = value;
            crate::gui::scroll_motion::set_enabled(value);
        },
    );
    body.append(&scroll);

    let (auto_scale, _) = switch_row(
        state,
        options,
        "Auto-scale easing",
        "Blend the automatic price range when data or the series changes.",
        current.auto_scale,
        |prefs, value| prefs.auto_scale = value,
    );
    body.append(&auto_scale);

    let (page_fade, _) = switch_row(
        state,
        options,
        "Page transitions",
        "Crossfade between chart, heatmap, news, screener, and overview tabs.",
        current.page_fade,
        |prefs, value| prefs.page_fade = value,
    );
    body.append(&page_fade);

    let (watchlist, _) = switch_row(
        state,
        options,
        "Watchlist animations",
        "Slide between watchlists and ease symbol rows when sorting changes their order.",
        current.watchlist_animations,
        |prefs, value| prefs.watchlist_animations = value,
    );
    body.append(&watchlist);

    let hover = crate::gui::widgets::switch();
    hover.set_valign(gtk4::Align::Center);
    hover.set_active(current.hover);
    {
        let state = state.clone();
        let options = options.clone();
        let root = root.clone();
        hover.connect_active_notify(move |control| {
            let enabled = control.is_active();
            if state.borrow().settings.motion.hover == enabled {
                return;
            }
            state.borrow_mut().settings.motion.hover = enabled;
            apply_hover(&root, enabled);
            persist(&options, &state);
        });
    }
    body.append(&settings::settings_row(
        "Hover transitions",
        "Animate hover and selection colours on tabs, rows, and chips.",
        &hover,
    ));

    let (series, _) = switch_row(
        state,
        options,
        "Series fade",
        "Fade candles and indicators in after a symbol or timeframe change.",
        current.series_fade,
        |prefs, value| prefs.series_fade = value,
    );
    body.append(&series);

    body
}

fn switch_row(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    title: &str,
    description: &str,
    active: bool,
    update: fn(&mut crate::gui::motion::MotionPrefs, bool),
) -> (gtk4::Box, gtk4::Switch) {
    let control = crate::gui::widgets::switch();
    control.set_valign(gtk4::Align::Center);
    control.set_active(active);
    {
        let st = state.clone();
        let options = options.clone();
        control.connect_active_notify(move |control| {
            let enabled = control.is_active();
            let changed = {
                let mut state = st.borrow_mut();
                let mut prefs = state.settings.motion;
                update(&mut prefs, enabled);
                if prefs == state.settings.motion {
                    false
                } else {
                    state.settings.motion = prefs;
                    true
                }
            };
            if changed {
                persist(&options, &st);
            }
        });
    }
    let row = settings::settings_row(title, description, &control);
    (row, control)
}
