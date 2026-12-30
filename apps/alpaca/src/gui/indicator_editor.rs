//! Indicator add/edit dialog.

use crate::gui::persist::persist;
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::{chart_widget, chrome, components, theme, AppState};
use alpa_client::ResolveOptions;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Button, Label, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use super::indicator_inputs::ScriptInputs;
use crate::gui::settings::{section_label, settings_row};
use alpa_indicators::{IndicatorConfig, IndicatorKind, IndicatorParams, Pane, PlotConfig};
use alpa_theme::Color;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn edit_indicator(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    index: Option<usize>,
    on_saved: Rc<dyn Fn()>,
) {
    let existing = index.and_then(|index| state.borrow().settings.indicators.get(index).cloned());
    let base = existing
        .clone()
        .unwrap_or_else(|| IndicatorKind::Sma.default_config());
    let default_color = base.color.clone().unwrap_or_else(|| {
        theme::series_hex(index.unwrap_or_else(|| state.borrow().settings.indicators.len()))
    });

    let frame = chrome::dialog(parent, "Indicator", 560, 700, false, true, false);
    let dialog = frame.window.clone();
    let body = components::settings_body();
    let form = gtk4::Box::new(Orientation::Vertical, 8);

    form.append(&components::dialog_title(if existing.is_some() {
        "Edit indicator"
    } else {
        "Add indicator"
    }));

    let kind_labels = IndicatorKind::ALL
        .iter()
        .map(|kind| kind.label())
        .collect::<Vec<_>>();
    let kind_refs = kind_labels.clone();
    let kind = crate::gui::widgets::custom_drop_down(&kind_refs);
    kind.set_selected(
        IndicatorKind::ALL
            .iter()
            .position(|kind| *kind == base.params.kind())
            .unwrap_or(0) as u32,
    );
    form.append(&settings_row("Type", "Indicator family.", &kind));

    let default_script = match IndicatorKind::Script.default_config().params {
        IndicatorParams::Script { source, .. } => source,
        _ => String::new(),
    };
    let (initial_script, initial_inputs) = match &base.params {
        IndicatorParams::Script { source, inputs, .. } => (source.clone(), inputs.clone()),
        _ => (default_script.clone(), BTreeMap::new()),
    };
    let script_inputs = ScriptInputs::new();
    script_inputs.load(
        &alpa_pine::compile(&initial_script)
            .map(|program| program.inputs)
            .unwrap_or_default(),
        &initial_inputs,
    );

    let script_buffer = gtk4::TextBuffer::new(None);
    script_buffer.set_text(&initial_script);
    let script_view = gtk4::TextView::with_buffer(&script_buffer);
    script_view.set_monospace(true);
    script_view.set_wrap_mode(gtk4::WrapMode::None);
    script_view.set_top_margin(6);
    script_view.set_bottom_margin(6);
    script_view.set_left_margin(8);
    script_view.set_right_margin(8);
    let script_scroll = scroll_window();
    script_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    script_scroll.set_min_content_height(150);
    script_scroll.set_hexpand(true);
    script_scroll.set_child(Some(&script_view));
    let script_box = gtk4::Box::new(Orientation::Vertical, 4);
    let script_name = Label::new(Some("Script"));
    script_name.add_css_class("settings-row-title");
    script_name.set_xalign(0.0);
    let script_hint = Label::new(Some(
        "Pine-like subset. Use indicator(), input.*, typed variables, var, :=, if/else, switch, plot(), plotshape(), hline(), fill(), bgcolor(), and the built-in series and functions. No loops, security, strategy, or alerts.",
    ));
    script_hint.add_css_class(components::ROW_DETAIL_CLASS);
    script_hint.set_xalign(0.0);
    script_hint.set_wrap(true);
    script_box.append(&script_name);
    script_box.append(&script_hint);
    script_box.append(&script_scroll);
    script_box.append(script_inputs.widget());
    form.append(&script_box);

    let period = spin(2.0, 500.0, 1.0, period_value(&base.params).unwrap_or(20.0));
    let fast = spin(2.0, 500.0, 1.0, macd_value(&base.params, 0).unwrap_or(12.0));
    let slow = spin(2.0, 500.0, 1.0, macd_value(&base.params, 1).unwrap_or(26.0));
    let signal = spin(2.0, 500.0, 1.0, macd_value(&base.params, 2).unwrap_or(9.0));
    let deviations = spin(0.1, 10.0, 0.1, bollinger_value(&base.params).unwrap_or(2.0));
    let multiplier = spin(
        0.1,
        50.0,
        0.1,
        multiplier_value(&base.params).unwrap_or(3.5),
    );
    let strict = gtk4::CheckButton::with_label("Strict entries");
    strict.set_active(strict_value(&base.params).unwrap_or(false));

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
    let multiplier_row = settings_row(
        "Multiplier",
        "ATR band distance for Supertrend.",
        &multiplier,
    );
    let strict_row = settings_row(
        "Strict entries",
        "Also require the trend-bias EMA, the entry quality legs, and the 4-hour gate.",
        &strict,
    );
    let color_button = gtk4::ColorButton::new();
    color_button.set_use_alpha(false);
    color_button.set_rgba(&rgba(&default_color));
    color_button.set_tooltip_text(Some("Line color for this indicator"));
    let width = spin(0.5, 4.0, 0.5, base.width);
    width.set_tooltip_text(Some("Line width in pixels"));
    let visible = gtk4::CheckButton::with_label("Visible");
    visible.set_active(base.visible);
    visible.set_tooltip_text(Some("Draw this indicator on the chart"));
    let style = gtk4::Box::new(Orientation::Horizontal, 8);
    style.append(&color_button);
    style.append(&width);
    style.append(&visible);
    let style_row = settings_row(
        "Style",
        "Legend color and fallback for theme-colored plots, plus line width and visibility.",
        &style,
    );

    form.append(&period_row);
    form.append(&macd_row);
    form.append(&deviation_row);
    form.append(&multiplier_row);
    form.append(&strict_row);
    form.append(&style_row);
    let style_note = Label::new(None);
    style_note.add_css_class(components::ROW_DETAIL_CLASS);
    style_note.set_xalign(0.0);
    style_note.set_wrap(true);
    form.append(&style_note);

    let plot_section = gtk4::Box::new(Orientation::Vertical, 6);
    let plots_list = gtk4::Box::new(Orientation::Vertical, 5);
    plot_section.append(&section_label("PLOTS"));
    plot_section.append(&plots_list);
    form.append(&plot_section);

    let plot_overrides: Rc<RefCell<Vec<PlotConfig>>> = Rc::new(RefCell::new(base.plots.clone()));
    let theme_swatches: Rc<RefCell<Vec<(gtk4::ColorButton, usize)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let series_index = index.unwrap_or_else(|| state.borrow().settings.indicators.len());
    let populate_plots: Rc<dyn Fn(IndicatorKind, bool)> = {
        let plots_list = plots_list.clone();
        let plot_section = plot_section.clone();
        let plot_overrides = plot_overrides.clone();
        let theme_swatches = theme_swatches.clone();
        let color_button = color_button.clone();
        let width = width.clone();
        let style_note = style_note.clone();
        Rc::new(move |kind: IndicatorKind, reset: bool| {
            let specs = kind.plots();
            {
                let mut overrides = plot_overrides.borrow_mut();
                if reset {
                    overrides.clear();
                } else {
                    overrides.truncate(specs.len());
                }
                overrides.resize(specs.len(), PlotConfig::default());
            }
            while let Some(child) = plots_list.first_child() {
                plots_list.remove(&child);
            }
            theme_swatches.borrow_mut().clear();
            plot_section.set_visible(!specs.is_empty());

            let params = kind.default_config().params;
            let (color_active, width_active) = chart_widget::style_fallback(&params);
            color_button.set_sensitive(color_active);
            width.set_sensitive(width_active);
            let note = match (color_active, width_active) {
                (false, false) => {
                    "Every plot has its own color and width; use PLOTS to change them."
                }
                (false, true) => {
                    "Every plot has its own color; Style width still applies to lines without one."
                }
                (true, false) => {
                    "Every plot has its own width; Style color still colors theme-based plots."
                }
                _ => "",
            };
            style_note.set_text(note);
            style_note.set_visible(!note.is_empty());

            for (plot, label) in specs.iter().enumerate() {
                let current = plot_overrides.borrow()[plot].clone();
                let defaults = chart_widget::plot_defaults(
                    &params,
                    plot,
                    &hex(color_button.rgba()),
                    series_index,
                    width.value(),
                );
                let name = Label::new(Some(label));
                name.set_xalign(0.0);
                name.set_hexpand(true);

                let swatch = gtk4::ColorButton::new();
                swatch.set_use_alpha(false);
                swatch.set_rgba(&rgba(current.color.as_deref().unwrap_or(&defaults.color)));
                let tooltip = if defaults.sign_colored {
                    "Green/red by sign until you override this plot's color"
                } else if defaults.warning {
                    "Uses the warning color until you override this plot's color"
                } else {
                    "Override this plot's color"
                };
                swatch.set_tooltip_text(Some(tooltip));

                let plot_width = spin(0.5, 4.0, 0.5, current.width.unwrap_or(defaults.width));
                plot_width.set_tooltip_text(Some("Line width in pixels"));

                let shown = crate::gui::widgets::check_button();
                shown.set_active(current.visible.unwrap_or(true));
                shown.set_tooltip_text(Some("Draw this plot"));

                let reset = Button::from_icon_name("edit-undo-symbolic");
                reset.add_css_class("flat");
                reset.set_tooltip_text(Some("Use the plot's default color and width"));

                {
                    let overrides = plot_overrides.clone();
                    swatch.connect_color_set(move |button| {
                        overrides.borrow_mut()[plot].color = Some(hex(button.rgba()));
                    });
                }
                {
                    let overrides = plot_overrides.clone();
                    plot_width.connect_value_changed(move |spin| {
                        overrides.borrow_mut()[plot].width = Some(spin.value());
                    });
                }
                {
                    let overrides = plot_overrides.clone();
                    shown.connect_toggled(move |check| {
                        overrides.borrow_mut()[plot].visible = Some(check.is_active());
                    });
                }
                {
                    let overrides = plot_overrides.clone();
                    let swatch = swatch.clone();
                    let plot_width = plot_width.clone();
                    let shown = shown.clone();
                    let color_button = color_button.clone();
                    let style_width = width.clone();
                    let params = params.clone();
                    // Widget updates fire their handlers, so clear the overrides last.
                    reset.connect_clicked(move |_| {
                        let defaults = chart_widget::plot_defaults(
                            &params,
                            plot,
                            &hex(color_button.rgba()),
                            series_index,
                            style_width.value(),
                        );
                        swatch.set_rgba(&rgba(&defaults.color));
                        plot_width.set_value(defaults.width);
                        shown.set_active(true);
                        overrides.borrow_mut()[plot] = PlotConfig::default();
                    });
                }

                if defaults.theme_based {
                    theme_swatches.borrow_mut().push((swatch.clone(), plot));
                }

                let row = gtk4::Box::new(Orientation::Horizontal, 8);
                row.append(&name);
                row.append(&swatch);
                row.append(&plot_width);
                row.append(&shown);
                row.append(&reset);
                plots_list.append(&row);
            }
        })
    };
    populate_plots(base.params.kind(), false);
    {
        let overrides = plot_overrides.clone();
        let theme_swatches = theme_swatches.clone();
        color_button.connect_color_set(move |button| {
            for (swatch, plot) in theme_swatches.borrow().iter() {
                if overrides.borrow()[*plot].color.is_none() {
                    swatch.set_rgba(&button.rgba());
                    overrides.borrow_mut()[*plot].color = None;
                }
            }
        });
    }

    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    crate::gui::ui_scale::max_content_height(&scroll, 540);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&form));
    body.append(&scroll);

    let update_visibility = {
        let period_row = period_row.clone();
        let macd_row = macd_row.clone();
        let deviation_row = deviation_row.clone();
        let multiplier_row = multiplier_row.clone();
        let strict_row = strict_row.clone();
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
                    | IndicatorKind::Supertrend
            ));
            macd_row.set_visible(kind == IndicatorKind::Macd);
            deviation_row.set_visible(kind == IndicatorKind::Bollinger);
            multiplier_row.set_visible(kind == IndicatorKind::Supertrend);
            strict_row.set_visible(kind == IndicatorKind::Ultimate);
        }
    };
    update_visibility(base.params.kind());
    {
        let period = period.clone();
        let fast = fast.clone();
        let slow = slow.clone();
        let signal = signal.clone();
        let deviations = deviations.clone();
        let multiplier = multiplier.clone();
        let strict = strict.clone();
        let kind_changed = update_visibility.clone();
        let populate = populate_plots.clone();
        kind.connect_selected_notify(move |dropdown| {
            let Some(kind) = IndicatorKind::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            kind_changed(kind);
            populate(kind, true);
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
            multiplier.set_value(multiplier_value(&defaults).unwrap_or(multiplier.value()));
            strict.set_active(strict_value(&defaults).unwrap_or(false));
        });
    }

    let status = Label::new(None);
    status.add_css_class(components::ROW_DETAIL_CLASS);
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    {
        let script_buffer = script_buffer.clone();
        let script_inputs = script_inputs.clone();
        let generation = Rc::new(StdCell::new(0u64));
        script_buffer.connect_changed(move |buffer| {
            let current = generation.get().wrapping_add(1);
            generation.set(current);
            let buffer = buffer.clone();
            let script_inputs = script_inputs.clone();
            let generation = generation.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
                if generation.get() != current {
                    return;
                }
                let (start, end) = buffer.bounds();
                let source = buffer.text(&start, &end, false).to_string();
                if let Ok(program) = alpa_pine::compile(&source) {
                    script_inputs.sync(&program.inputs);
                }
            });
        });
    }

    let cancel = components::button("Cancel", components::ButtonTone::Secondary);
    let save = components::button("Save", components::ButtonTone::Primary);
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
        let multiplier = multiplier.clone();
        let strict = strict.clone();
        let color_button = color_button.clone();
        let width = width.clone();
        let visible = visible.clone();
        let status = status.clone();
        let existing = existing.clone();
        let script_buffer = script_buffer.clone();
        let script_inputs = script_inputs.clone();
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
                let inputs = script_inputs.values_for(&program.inputs);
                let bars = {
                    let state = state.borrow();
                    state
                        .series
                        .bars
                        .get(&(state.selection.symbol.clone(), state.selection.timeframe))
                        .cloned()
                };
                if let Some(bars) = bars {
                    if let Err(error) = alpa_pine::evaluate_with_inputs(&program, &bars, &inputs) {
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
                        inputs,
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
                    IndicatorKind::Supertrend => IndicatorParams::Supertrend {
                        period: period.value_as_int() as usize,
                        multiplier: multiplier.value(),
                    },
                    IndicatorKind::Ichimoku => IndicatorParams::Ichimoku,
                    IndicatorKind::Wvf => IndicatorParams::Wvf,
                    IndicatorKind::Ultimate => IndicatorParams::Ultimate {
                        strict: strict.is_active(),
                    },
                    IndicatorKind::Script => unreachable!(),
                };
                (
                    params,
                    existing.as_ref().and_then(|config| config.label.clone()),
                )
            };
            let plots = {
                let mut plots = plot_overrides.borrow().clone();
                plots.truncate(params.kind().plots().len());
                plots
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
                plots,
            };
            if let Err(error) = config.validate() {
                status.set_text(&error);
                return;
            }
            if config.pane() == Pane::Separate {
                let used = state
                    .borrow()
                    .settings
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
                    Some(index) if index < state.settings.indicators.len() => {
                        state.settings.indicators[index] = config;
                    }
                    _ => state.settings.indicators.push(config),
                }
                let mut used = BTreeSet::new();
                for config in &mut state.settings.indicators {
                    config.ensure_id(&mut used);
                }
            }
            persist(&options, &state);
            theme::queue_redraw();
            on_saved();
            dialog.close();
        });
    }
    let actions = components::action_row();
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
        IndicatorParams::Supertrend { period, .. } => Some(*period as f64),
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

fn multiplier_value(params: &IndicatorParams) -> Option<f64> {
    match params {
        IndicatorParams::Supertrend { multiplier, .. } => Some(*multiplier),
        _ => None,
    }
}

fn strict_value(params: &IndicatorParams) -> Option<bool> {
    match params {
        IndicatorParams::Ultimate { strict } => Some(*strict),
        _ => None,
    }
}

fn rgba(hex: &str) -> gtk4::gdk::RGBA {
    let color = Color::parse(hex).unwrap_or(Color::rgb_color(255, 255, 255));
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
