//! Chart indicator manager and editor.

use super::*;
use crate::gui::settings::settings_row;
use crate::gui::{chrome, theme};
use alpa_indicators::{IndicatorConfig, IndicatorKind, IndicatorParams, Pane};
use alpa_theme::Color;
use std::collections::BTreeSet;

type RefreshSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub(crate) fn open(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    let frame = chrome::dialog(parent, "Indicators", 560, 730, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Chart indicators"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let detail = Label::new(Some(
        "Indicators use the displayed chart bars, including the Ext preference.",
    ));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    body.append(&detail);

    let list = gtk4::Box::new(Orientation::Vertical, 5);
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&list));
    scroll.set_vexpand(true);
    body.append(&scroll);

    let refresh_slot: RefreshSlot = Rc::new(RefCell::new(None));
    let refresh: Rc<dyn Fn()> = Rc::new({
        let list = list.clone();
        let refresh_slot = refresh_slot.clone();
        let state = state.clone();
        let options = options.clone();
        let parent = parent.clone();
        move || {
            while let Some(row) = list.first_child() {
                list.remove(&row);
            }
            let Some(refresh) = refresh_slot.borrow().clone() else {
                return;
            };
            let indicators = state.borrow().indicators.clone();
            if indicators.is_empty() {
                let empty = Label::new(Some("No indicators yet."));
                empty.add_css_class("settings-row-detail");
                empty.set_xalign(0.0);
                list.append(&empty);
                return;
            }
            for (index, config) in indicators.iter().enumerate() {
                let row = gtk4::Box::new(Orientation::Horizontal, 8);
                row.add_css_class("settings-row");

                let visible = gtk4::CheckButton::new();
                visible.set_active(config.visible);
                visible.set_tooltip_text(Some("Show this indicator"));
                {
                    let state = state.clone();
                    let options = options.clone();
                    visible.connect_toggled(move |button| {
                        let active = button.is_active();
                        if active
                            && state
                                .borrow()
                                .indicators
                                .get(index)
                                .is_some_and(|config| config.pane() == Pane::Separate)
                        {
                            let used = state
                                .borrow()
                                .indicators
                                .iter()
                                .enumerate()
                                .filter(|(position, config)| {
                                    *position != index
                                        && config.visible
                                        && config.pane() == Pane::Separate
                                })
                                .count();
                            if used >= alpa_indicators::MAX_PANE_INDICATORS {
                                button.set_active(false);
                                return;
                            }
                        }
                        if let Some(config) = state.borrow_mut().indicators.get_mut(index) {
                            if config.visible == active {
                                return;
                            }
                            config.visible = active;
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                    });
                }

                let label = Label::new(Some(&config.label()));
                label.set_xalign(0.0);
                label.set_hexpand(true);
                label.set_ellipsize(pango::EllipsizeMode::End);

                let badge = Label::new(Some(if config.pane() == Pane::Separate {
                    "pane"
                } else {
                    "overlay"
                }));
                badge.add_css_class("shortcut-key");

                let edit = Button::with_label("Edit");
                edit.add_css_class("flat");
                {
                    let parent = parent.clone();
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    edit.connect_clicked(move |_| {
                        edit_indicator(&parent, &state, &options, Some(index), refresh.clone());
                    });
                }

                let up = Button::from_icon_name("go-up-symbolic");
                up.add_css_class("flat");
                up.set_sensitive(index > 0);
                {
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    up.connect_clicked(move |_| {
                        {
                            let mut state = state.borrow_mut();
                            if index > 0 && index < state.indicators.len() {
                                state.indicators.swap(index, index - 1);
                            }
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                        refresh();
                    });
                }

                let down = Button::from_icon_name("go-down-symbolic");
                down.add_css_class("flat");
                down.set_sensitive(index + 1 < indicators.len());
                {
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    down.connect_clicked(move |_| {
                        {
                            let mut state = state.borrow_mut();
                            if index + 1 < state.indicators.len() {
                                state.indicators.swap(index, index + 1);
                            }
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                        refresh();
                    });
                }

                let remove = Button::from_icon_name("user-trash-symbolic");
                remove.add_css_class("flat");
                remove.set_tooltip_text(Some("Remove indicator"));
                {
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    remove.connect_clicked(move |_| {
                        {
                            let mut state = state.borrow_mut();
                            if index < state.indicators.len() {
                                state.indicators.remove(index);
                            }
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                        refresh();
                    });
                }

                row.append(&visible);
                row.append(&label);
                row.append(&badge);
                row.append(&edit);
                row.append(&up);
                row.append(&down);
                row.append(&remove);
                list.append(&row);
            }
        }
    });
    *refresh_slot.borrow_mut() = Some(refresh.clone());
    refresh();

    let add = Button::with_label("Add indicator…");
    add.add_css_class("suggested-action");
    {
        let parent = parent.clone();
        let state = state.clone();
        let options = options.clone();
        let refresh = refresh.clone();
        add.connect_clicked(move |_| {
            edit_indicator(&parent, &state, &options, None, refresh.clone());
        });
    }
    let done = Button::with_label("Done");
    {
        let dialog = dialog.clone();
        done.connect_clicked(move |_| dialog.close());
    }
    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    actions.append(&add);
    actions.append(&done);
    body.append(&actions);

    frame.content.append(&body);
    dialog.present();
}

fn edit_indicator(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    index: Option<usize>,
    on_saved: Rc<dyn Fn()>,
) {
    let existing = index.and_then(|index| state.borrow().indicators.get(index).cloned());
    let base = existing
        .clone()
        .unwrap_or_else(|| IndicatorKind::Sma.default_config());
    let default_color = base.color.clone().unwrap_or_else(|| {
        theme::series_hex(index.unwrap_or_else(|| state.borrow().indicators.len()))
    });

    let frame = chrome::dialog(parent, "Indicator", 560, 660, false, true, false);
    let dialog = frame.window.clone();
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some(if existing.is_some() {
        "Edit indicator"
    } else {
        "Add indicator"
    }));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let kind_labels = IndicatorKind::ALL
        .iter()
        .map(|kind| kind.label())
        .collect::<Vec<_>>();
    let kind_refs = kind_labels.clone();
    let kind = DropDown::from_strings(&kind_refs);
    kind.set_selected(
        IndicatorKind::ALL
            .iter()
            .position(|kind| *kind == base.params.kind())
            .unwrap_or(0) as u32,
    );
    body.append(&settings_row("Type", "Indicator family.", &kind));

    let default_script = match IndicatorKind::Script.default_config().params {
        IndicatorParams::Script { source, .. } => source,
        _ => String::new(),
    };
    let initial_script = match &base.params {
        IndicatorParams::Script { source, .. } => source.clone(),
        _ => default_script.clone(),
    };
    let script_buffer = gtk4::TextBuffer::new(None);
    script_buffer.set_text(&initial_script);
    let script_view = gtk4::TextView::with_buffer(&script_buffer);
    script_view.set_monospace(true);
    script_view.set_wrap_mode(gtk4::WrapMode::None);
    script_view.set_top_margin(6);
    script_view.set_bottom_margin(6);
    script_view.set_left_margin(8);
    script_view.set_right_margin(8);
    let script_scroll = gtk4::ScrolledWindow::new();
    script_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    script_scroll.set_min_content_height(220);
    script_scroll.set_hexpand(true);
    script_scroll.set_child(Some(&script_view));
    let script_box = gtk4::Box::new(Orientation::Vertical, 3);
    let script_name = Label::new(Some("Script"));
    script_name.add_css_class("settings-row-title");
    script_name.set_xalign(0.0);
    let script_hint = Label::new(Some(
        "Pine-like subset. Use indicator(), assignments, plot(), and the built-in series and functions. No loops, inputs, security, or strategy.",
    ));
    script_hint.add_css_class("settings-row-detail");
    script_hint.set_xalign(0.0);
    script_hint.set_wrap(true);
    script_box.append(&script_name);
    script_box.append(&script_hint);
    script_box.append(&script_scroll);
    body.append(&script_box);

    let period = spin(2.0, 500.0, 1.0, period_value(&base.params).unwrap_or(20.0));
    let fast = spin(2.0, 500.0, 1.0, macd_value(&base.params, 0).unwrap_or(12.0));
    let slow = spin(2.0, 500.0, 1.0, macd_value(&base.params, 1).unwrap_or(26.0));
    let signal = spin(2.0, 500.0, 1.0, macd_value(&base.params, 2).unwrap_or(9.0));
    let deviations = spin(0.1, 10.0, 0.1, bollinger_value(&base.params).unwrap_or(2.0));

    let period_row = settings_row("Period", "Bars in the lookback window.", &period);
    let macd_row = {
        let box_ = gtk4::Box::new(Orientation::Horizontal, 6);
        box_.append(&fast);
        box_.append(&slow);
        box_.append(&signal);
        settings_row("MACD periods", "Fast, slow, and signal.", &box_)
    };
    let deviation_row = settings_row(
        "Deviations",
        "Standard deviations for the Bollinger bands.",
        &deviations,
    );
    let color_button = gtk4::ColorButton::new();
    color_button.set_use_alpha(false);
    color_button.set_rgba(&rgba(&default_color));
    let color_row = settings_row("Color", "Saved with this indicator.", &color_button);
    let width = spin(0.5, 4.0, 0.5, base.width);
    let width_row = settings_row("Width", "Line width in pixels.", &width);
    let visible = gtk4::CheckButton::with_label("Visible");
    visible.set_active(base.visible);
    let visible_row = settings_row("Visible", "Draw this indicator on the chart.", &visible);

    body.append(&period_row);
    body.append(&macd_row);
    body.append(&deviation_row);
    body.append(&color_row);
    body.append(&width_row);
    body.append(&visible_row);

    let update_visibility = {
        let period_row = period_row.clone();
        let macd_row = macd_row.clone();
        let deviation_row = deviation_row.clone();
        let script_box = script_box.clone();
        move |kind: IndicatorKind| {
            script_box.set_visible(kind == IndicatorKind::Script);
            period_row.set_visible(matches!(
                kind,
                IndicatorKind::Sma
                    | IndicatorKind::Ema
                    | IndicatorKind::Wma
                    | IndicatorKind::Rsi
                    | IndicatorKind::Bollinger
                    | IndicatorKind::Atr
                    | IndicatorKind::VolumeMa
            ));
            macd_row.set_visible(kind == IndicatorKind::Macd);
            deviation_row.set_visible(kind == IndicatorKind::Bollinger);
        }
    };
    update_visibility(base.params.kind());
    {
        let period = period.clone();
        let fast = fast.clone();
        let slow = slow.clone();
        let signal = signal.clone();
        let deviations = deviations.clone();
        let kind_changed = update_visibility.clone();
        kind.connect_selected_notify(move |dropdown| {
            let Some(kind) = IndicatorKind::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            kind_changed(kind);
            let defaults = kind.default_config().params;
            period.set_value(period_value(&defaults).unwrap_or(period.value()));
            if let Some(value) = macd_value(&defaults, 0) {
                fast.set_value(value);
            }
            if let Some(value) = macd_value(&defaults, 1) {
                slow.set_value(value);
            }
            if let Some(value) = macd_value(&defaults, 2) {
                signal.set_value(value);
            }
            deviations.set_value(bollinger_value(&defaults).unwrap_or(deviations.value()));
        });
    }

    let status = Label::new(None);
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    let cancel = Button::with_label("Cancel");
    let save = Button::with_label("Save");
    save.add_css_class("suggested-action");
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        let state = state.clone();
        let options = options.clone();
        let kind = kind.clone();
        let period = period.clone();
        let fast = fast.clone();
        let slow = slow.clone();
        let signal = signal.clone();
        let deviations = deviations.clone();
        let color_button = color_button.clone();
        let width = width.clone();
        let visible = visible.clone();
        let status = status.clone();
        let existing = existing.clone();
        let script_buffer = script_buffer.clone();
        save.connect_clicked(move |_| {
            let Some(kind) = IndicatorKind::ALL.get(kind.selected() as usize).copied() else {
                return;
            };
            let (params, label) = if kind == IndicatorKind::Script {
                let (start, end) = script_buffer.bounds();
                let source = script_buffer.text(&start, &end, false).to_string();
                let program = match alpa_pine::compile(&source) {
                    Ok(program) => program,
                    Err(error) => {
                        status.set_text(&error.to_string());
                        return;
                    }
                };
                let bars = {
                    let state = state.borrow();
                    state
                        .bars
                        .get(&(state.selected.clone(), state.timeframe))
                        .cloned()
                };
                if let Some(bars) = bars {
                    if let Err(error) = alpa_pine::evaluate(&program, &bars) {
                        status.set_text(&error.to_string());
                        return;
                    }
                }
                let title = program
                    .meta
                    .title
                    .clone()
                    .filter(|title| !title.trim().is_empty());
                (
                    IndicatorParams::Script {
                        source,
                        overlay: program.meta.overlay,
                    },
                    title,
                )
            } else {
                let params = match kind {
                    IndicatorKind::Sma => IndicatorParams::Sma {
                        period: period.value_as_int() as usize,
                    },
                    IndicatorKind::Ema => IndicatorParams::Ema {
                        period: period.value_as_int() as usize,
                    },
                    IndicatorKind::Wma => IndicatorParams::Wma {
                        period: period.value_as_int() as usize,
                    },
                    IndicatorKind::Vwap => IndicatorParams::Vwap,
                    IndicatorKind::Rsi => IndicatorParams::Rsi {
                        period: period.value_as_int() as usize,
                    },
                    IndicatorKind::Macd => IndicatorParams::Macd {
                        fast: fast.value_as_int() as usize,
                        slow: slow.value_as_int() as usize,
                        signal: signal.value_as_int() as usize,
                    },
                    IndicatorKind::Bollinger => IndicatorParams::Bollinger {
                        period: period.value_as_int() as usize,
                        deviations: deviations.value(),
                    },
                    IndicatorKind::Atr => IndicatorParams::Atr {
                        period: period.value_as_int() as usize,
                    },
                    IndicatorKind::VolumeMa => IndicatorParams::VolumeMa {
                        period: period.value_as_int() as usize,
                    },
                    IndicatorKind::Script => unreachable!(),
                };
                (
                    params,
                    existing.as_ref().and_then(|config| config.label.clone()),
                )
            };
            let config = IndicatorConfig {
                id: existing
                    .as_ref()
                    .map(|config| config.id.clone())
                    .unwrap_or_default(),
                params,
                label,
                color: Some(hex(color_button.rgba())),
                width: width.value(),
                visible: visible.is_active(),
            };
            if let Err(error) = config.validate() {
                status.set_text(&error);
                return;
            }
            if config.pane() == Pane::Separate {
                let used = state
                    .borrow()
                    .indicators
                    .iter()
                    .enumerate()
                    .filter(|(position, config)| {
                        Some(*position) != index
                            && config.visible
                            && config.pane() == Pane::Separate
                    })
                    .count();
                if used >= alpa_indicators::MAX_PANE_INDICATORS {
                    status.set_text(&format!(
                        "At most {} separate panes are supported",
                        alpa_indicators::MAX_PANE_INDICATORS
                    ));
                    return;
                }
            }
            {
                let mut state = state.borrow_mut();
                match index {
                    Some(index) if index < state.indicators.len() => {
                        state.indicators[index] = config;
                    }
                    _ => state.indicators.push(config),
                }
                let mut used = BTreeSet::new();
                for config in &mut state.indicators {
                    config.ensure_id(&mut used);
                }
            }
            persist(&options, &state);
            theme::queue_redraw();
            on_saved();
            dialog.close();
        });
    }
    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    actions.append(&cancel);
    actions.append(&save);
    body.append(&actions);

    frame.content.append(&body);
    dialog.present();
}

fn spin(min: f64, max: f64, step: f64, value: f64) -> gtk4::SpinButton {
    let spin = gtk4::SpinButton::with_range(min, max, step);
    spin.set_value(value);
    spin.set_digits(if step < 1.0 { 1 } else { 0 });
    spin
}

fn period_value(params: &IndicatorParams) -> Option<f64> {
    match params {
        IndicatorParams::Sma { period }
        | IndicatorParams::Ema { period }
        | IndicatorParams::Wma { period }
        | IndicatorParams::Rsi { period }
        | IndicatorParams::Bollinger { period, .. }
        | IndicatorParams::Atr { period }
        | IndicatorParams::VolumeMa { period } => Some(*period as f64),
        _ => None,
    }
}

fn macd_value(params: &IndicatorParams, position: usize) -> Option<f64> {
    match params {
        IndicatorParams::Macd { fast, slow, signal } => Some(match position {
            0 => *fast as f64,
            1 => *slow as f64,
            _ => *signal as f64,
        }),
        _ => None,
    }
}

fn bollinger_value(params: &IndicatorParams) -> Option<f64> {
    match params {
        IndicatorParams::Bollinger { deviations, .. } => Some(*deviations),
        _ => None,
    }
}

fn rgba(hex: &str) -> gtk4::gdk::RGBA {
    let color = Color::parse(hex).unwrap_or(Color {
        r: 255,
        g: 255,
        b: 255,
    });
    gtk4::gdk::RGBA::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        1.0,
    )
}

fn hex(rgba: gtk4::gdk::RGBA) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (rgba.red() * 255.0).round() as u8,
        (rgba.green() * 255.0).round() as u8,
        (rgba.blue() * 255.0).round() as u8
    )
}
