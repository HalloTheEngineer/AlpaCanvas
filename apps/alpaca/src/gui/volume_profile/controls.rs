//! Compact Volume Profile toolbar controls.

use super::command;
use crate::gui::chart_style::{ChartStyle, VolumeProfileRangeMode, VolumeProfileStyle};
use crate::gui::persist::persist;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{Button, DrawingArea, DropDown, Grid, Label, MenuButton, Popover, Switch};
use std::cell::RefCell;
use std::rc::Rc;

struct Controls {
    menu: MenuButton,
    enabled: Switch,
    range: DropDown,
    choose: Button,
    rows: DropDown,
    value_area: DropDown,
    split: Switch,
    opacity: DropDown,
    width: DropDown,
    status: Label,
}

thread_local! {
    static CONTROLS: RefCell<Option<Controls>> = const { RefCell::new(None) };
}

fn select<T: PartialEq>(dropdown: &DropDown, values: &[T], value: T) {
    let selected = values
        .iter()
        .position(|candidate| *candidate == value)
        .unwrap_or(0) as u32;
    if dropdown.selected() != selected {
        dropdown.set_selected(selected);
    }
}

pub(crate) fn sync(state: &AppState) {
    let prefs = state.chart_prefs.style.volume_profile;
    CONTROLS.with(|slot| {
        let slot = slot.borrow();
        let Some(controls) = slot.as_ref() else {
            return;
        };
        if controls.enabled.is_active() != prefs.enabled {
            controls.enabled.set_active(prefs.enabled);
        }
        select(&controls.range, &VolumeProfileRangeMode::ALL, prefs.range);
        select(&controls.rows, &VolumeProfileStyle::ROWS, prefs.rows);
        select(
            &controls.value_area,
            &VolumeProfileStyle::VALUE_AREAS,
            prefs.value_area,
        );
        if controls.split.is_active() != prefs.split {
            controls.split.set_active(prefs.split);
        }
        select(&controls.opacity, &ChartStyle::OPACITIES, prefs.opacity);
        select(&controls.width, &VolumeProfileStyle::WIDTHS, prefs.width);
        controls
            .choose
            .set_sensitive(prefs.enabled && prefs.range == VolumeProfileRangeMode::Fixed);
        let choose_label = if state.viewport.volume_profile.armed {
            "Cancel selection"
        } else if state.viewport.volume_profile.fixed.is_some() {
            "Reselect fixed range"
        } else {
            "Choose fixed range"
        };
        controls.choose.set_label(choose_label);
        controls
            .menu
            .set_label(if prefs.enabled { "VP ON" } else { "VP" });
        let status = state.status.as_str();
        if status.starts_with("VP") || controls.status.text().as_str().starts_with("VP") {
            controls.status.set_text(status);
        }
        controls.menu.set_tooltip_text(Some(&format!(
            "Volume Profile · {} · {} rows · {}% value area{}",
            if prefs.enabled { "on" } else { "off" },
            prefs.rows,
            prefs.value_area,
            if prefs.range == VolumeProfileRangeMode::Fixed {
                if state.viewport.volume_profile.fixed.is_some() {
                    " · fixed range set"
                } else {
                    " · fixed range not set"
                }
            } else {
                ""
            }
        )));
    });
}

fn run(state: &Rc<RefCell<AppState>>, options: &ResolveOptions, chart: &DrawingArea, raw: &str) {
    let changed = {
        let mut state = state.borrow_mut();
        command(&mut state, raw)
    };
    if changed {
        persist(options, state);
    }
    sync(&state.borrow());
    chart.queue_draw();
}

fn dropdown(labels: &[String], selected: usize) -> DropDown {
    let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let dropdown = crate::gui::widgets::custom_drop_down(&labels);
    dropdown.set_selected(selected as u32);
    dropdown.set_hexpand(true);
    dropdown
}

fn number_labels(values: &[u8], suffix: &str) -> Vec<String> {
    values
        .iter()
        .map(|value| format!("{value}{suffix}"))
        .collect()
}

fn selected<T: PartialEq>(values: &[T], value: T) -> usize {
    values
        .iter()
        .position(|candidate| *candidate == value)
        .unwrap_or(0)
}

fn attach_row(grid: &Grid, row: i32, text: &str, widget: &impl IsA<gtk4::Widget>) {
    let label = Label::new(Some(text));
    label.set_halign(gtk4::Align::Start);
    label.set_hexpand(true);
    grid.attach(&label, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    chart: &DrawingArea,
    options: &ResolveOptions,
    status: &Label,
) -> MenuButton {
    let prefs = state.borrow().chart_prefs.style.volume_profile;
    let menu = MenuButton::new();
    menu.add_css_class("flat");
    menu.add_css_class("tf");
    let popover = Popover::new();
    popover.add_css_class("context-menu");
    let grid = Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(12);
    grid.set_margin_top(12);
    grid.set_margin_bottom(12);
    grid.set_margin_start(12);
    grid.set_margin_end(12);

    let enabled = Switch::new();
    enabled.set_active(prefs.enabled);
    enabled.set_halign(gtk4::Align::End);
    attach_row(&grid, 0, "Volume Profile", &enabled);

    let range_labels = VolumeProfileRangeMode::ALL
        .map(|mode| mode.label().to_string())
        .to_vec();
    let range = dropdown(
        &range_labels,
        selected(&VolumeProfileRangeMode::ALL, prefs.range),
    );
    attach_row(&grid, 1, "Range", &range);

    let choose = Button::with_label("Choose fixed range");
    choose.add_css_class("flat");
    attach_row(&grid, 2, "Selection", &choose);

    let rows = dropdown(
        &number_labels(&VolumeProfileStyle::ROWS, " rows"),
        selected(&VolumeProfileStyle::ROWS, prefs.rows),
    );
    attach_row(&grid, 3, "Price rows", &rows);

    let value_area = dropdown(
        &number_labels(&VolumeProfileStyle::VALUE_AREAS, "%"),
        selected(&VolumeProfileStyle::VALUE_AREAS, prefs.value_area),
    );
    attach_row(&grid, 4, "Value area", &value_area);

    let split = Switch::new();
    split.set_active(prefs.split);
    split.set_halign(gtk4::Align::End);
    attach_row(&grid, 5, "Up / down split", &split);

    let opacity = dropdown(
        &number_labels(&ChartStyle::OPACITIES, "%"),
        selected(&ChartStyle::OPACITIES, prefs.opacity),
    );
    attach_row(&grid, 6, "Opacity", &opacity);

    let width = dropdown(
        &number_labels(&VolumeProfileStyle::WIDTHS, "%"),
        selected(&VolumeProfileStyle::WIDTHS, prefs.width),
    );
    attach_row(&grid, 7, "Maximum width", &width);

    popover.set_child(Some(&grid));
    menu.set_popover(Some(&popover));

    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        enabled.connect_active_notify(move |switch| {
            if state.borrow().chart_prefs.style.volume_profile.enabled == switch.is_active() {
                return;
            }
            run(
                &state,
                &options,
                &chart,
                if switch.is_active() { "on" } else { "off" },
            );
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        range.connect_selected_notify(move |dropdown| {
            let Some(mode) = VolumeProfileRangeMode::ALL.get(dropdown.selected() as usize) else {
                return;
            };
            if state.borrow().chart_prefs.style.volume_profile.range == *mode {
                return;
            }
            run(&state, &options, &chart, mode.as_id());
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        let popover = popover.clone();
        choose.connect_clicked(move |_| {
            run(&state, &options, &chart, "arm");
            popover.popdown();
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        rows.connect_selected_notify(move |dropdown| {
            let Some(rows) = VolumeProfileStyle::ROWS.get(dropdown.selected() as usize) else {
                return;
            };
            if state.borrow().chart_prefs.style.volume_profile.rows == *rows {
                return;
            }
            run(&state, &options, &chart, &format!("rows:{rows}"));
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        value_area.connect_selected_notify(move |dropdown| {
            let Some(value) = VolumeProfileStyle::VALUE_AREAS.get(dropdown.selected() as usize)
            else {
                return;
            };
            if state.borrow().chart_prefs.style.volume_profile.value_area == *value {
                return;
            }
            run(&state, &options, &chart, &format!("value-area:{value}"));
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        split.connect_active_notify(move |switch| {
            if state.borrow().chart_prefs.style.volume_profile.split == switch.is_active() {
                return;
            }
            run(
                &state,
                &options,
                &chart,
                if switch.is_active() {
                    "split:on"
                } else {
                    "split:off"
                },
            );
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        opacity.connect_selected_notify(move |dropdown| {
            let Some(value) = ChartStyle::OPACITIES.get(dropdown.selected() as usize) else {
                return;
            };
            if state.borrow().chart_prefs.style.volume_profile.opacity == *value {
                return;
            }
            run(&state, &options, &chart, &format!("opacity:{value}"));
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let chart = chart.clone();
        width.connect_selected_notify(move |dropdown| {
            let Some(value) = VolumeProfileStyle::WIDTHS.get(dropdown.selected() as usize) else {
                return;
            };
            if state.borrow().chart_prefs.style.volume_profile.width == *value {
                return;
            }
            run(&state, &options, &chart, &format!("width:{value}"));
        });
    }

    CONTROLS.with(|slot| {
        *slot.borrow_mut() = Some(Controls {
            menu: menu.clone(),
            enabled,
            range,
            choose,
            rows,
            value_area,
            split,
            opacity,
            width,
            status: status.clone(),
        });
    });
    sync(&state.borrow());
    menu
}
