//! Developer-only D-Bus actions for driving the UI during verification.
//!
//! Enabled with `ALPA_DEV_ACTIONS=1`; inert otherwise. They let screenshots and
//! end-to-end checks exercise real handlers without synthetic pointer input.

use self::helpers::{simple_action, string_action};
use super::*;
use crate::gui::chart_offset;
use crate::gui::chart_style::CandleStyle;
use alpa_indicators::{IndicatorConfig, IndicatorKind};
use alpa_theme::{Color, Token};
use std::path::Path;

mod ai;
mod calendar;
mod chart;
mod helpers;
mod movers;
mod research_actions;
mod screener;
mod scroll;
mod search;
mod summary;
mod ui;
pub(crate) mod watch;
use helpers::{apply_theme, editor, refresh_settings};
pub(crate) use helpers::{
    clear_editor, clear_settings, register_editor, register_settings, set_settings_refresh,
};
pub(crate) use search::{register_search, SearchHandle};
pub(crate) use ui::install_handles;
pub(crate) use ui::{register_ui, with_handles, with_ui, Handles};

thread_local! {
    static EDITOR: RefCell<Option<EditorHandle>> = const { RefCell::new(None) };
    static SETTINGS: RefCell<Option<gtk4::Window>> = const { RefCell::new(None) };
    static SETTINGS_STACK: RefCell<Option<gtk4::Stack>> = const { RefCell::new(None) };
    static SETTINGS_REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static SCREENER: RefCell<Option<SearchActivation>> = const { RefCell::new(None) };
    static HEATMAP: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static WATCH_PICKER: RefCell<Option<gtk4::MenuButton>> = const { RefCell::new(None) };
}

pub(crate) struct EditorHandle {
    pub window: gtk4::Window,
    pub set_token: Rc<dyn Fn(Token, Color)>,
    pub save: Rc<dyn Fn(&str)>,
    pub cancel: Rc<dyn Fn()>,
}

pub(crate) fn register_screener(activation: SearchActivation) {
    SCREENER.with(|slot| *slot.borrow_mut() = Some(activation));
}

pub(crate) fn register_heatmap(open: Rc<dyn Fn()>) {
    HEATMAP.with(|slot| *slot.borrow_mut() = Some(open));
}

/// Keep the watchlist picker reachable so screenshots can open it by name.
pub(crate) fn register_watch_picker(picker: &gtk4::MenuButton) {
    if !enabled() {
        return;
    }
    WATCH_PICKER.with(|slot| *slot.borrow_mut() = Some(picker.clone()));
}

pub(crate) fn enabled() -> bool {
    std::env::var("ALPA_DEV_ACTIONS").as_deref() == Ok("1")
}

pub(crate) fn install(
    app: &Application,
    window: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    if !enabled() {
        return;
    }
    eprintln!("AlpaCanvas developer actions enabled (ALPA_DEV_ACTIONS=1)");
    install_handles(Handles {
        window: window.clone(),
        state: state.clone(),
        options: options.clone(),
    });

    simple_action(app, "dev-open-devtools", || {
        with_handles(|handles| developer::open(&handles.window, &handles.state));
    });
    string_action(app, "dev-export-network", |value| {
        with_handles(|handles| {
            match handles
                .state
                .borrow()
                .core
                .network
                .export_jsonl(Path::new(value))
            {
                Ok(count) => eprintln!("network events exported: {count}"),
                Err(error) => tracing::warn!(%error, "network export failed"),
            }
        });
    });
    string_action(app, "dev-set-chart-style", |value| {
        let Some(style) = CandleStyle::from_id(value.trim()) else {
            tracing::warn!(%value, "unknown chart style");
            return;
        };
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.chart_prefs.style.candle == style {
                    return;
                }
                state.chart_prefs.style.candle = style;
            }
            persist(&handles.options, &handles.state);
            chart_widget::blend_auto_range(&handles.state);
            chart_widget::queue_chart_redraw();
        });
    });
    string_action(app, "dev-set-log", |value| {
        with_handles(|handles| {
            let active = match value {
                "on" => true,
                "off" => false,
                _ => return,
            };
            {
                let mut state = handles.state.borrow_mut();
                if state.chart_prefs.log_scale == active {
                    return;
                }
                state.chart_prefs.log_scale = active;
            }
            persist(&handles.options, &handles.state);
            chart_widget::blend_auto_range(&handles.state);
            chart_widget::queue_chart_redraw();
        });
    });
    string_action(app, "dev-replay", |value| {
        with_handles(|handles| {
            let changed = {
                let mut state = handles.state.borrow_mut();
                replay::command(&mut state, value)
            };
            replay::controls::sync(&handles.state.borrow());
            volume_profile::controls::sync(&handles.state.borrow());
            if changed {
                chart_widget::queue_chart_redraw();
            }
        });
    });
    string_action(app, "dev-volume-profile", |value| {
        with_handles(|handles| {
            let changed = {
                let mut state = handles.state.borrow_mut();
                volume_profile::command(&mut state, value)
            };
            if changed {
                persist(&handles.options, &handles.state);
            }
            volume_profile::controls::sync(&handles.state.borrow());
            replay::controls::sync(&handles.state.borrow());
            chart_widget::queue_chart_redraw();
        });
    });
    simple_action(app, "dev-open-settings", || {
        with_handles(|handles| {
            settings::open_settings(&handles.window, &handles.state, &handles.options)
        });
    });
    string_action(app, "dev-settings-page", |value| {
        SETTINGS_STACK.with(|slot| {
            if let Some(stack) = slot.borrow().as_ref() {
                if !settings::select_page(stack, value.trim()) {
                    tracing::warn!(%value, "unknown Settings page");
                }
            }
        });
    });
    ai::register(app);
    string_action(app, "dev-settings-search", |value| {
        if !settings::settings_search::dev_set_query(value) {
            tracing::warn!("Settings is not open");
        }
    });
    simple_action(app, "dev-settings-search-activate", || {
        settings::settings_search::dev_activate_first();
    });
    simple_action(app, "dev-new-tab", tabs::new_tab);
    summary::install(app);
    simple_action(app, "dev-close-tab", tabs::close_active);
    simple_action(app, "dev-close-window", || {
        with_handles(|handles| handles.window.close());
    });
    simple_action(app, "dev-reopen-tab", tabs::reopen_closed);
    simple_action(app, "dev-next-tab", tabs::next_tab);
    simple_action(app, "dev-previous-tab", tabs::previous_tab);
    string_action(app, "dev-set-recent-tab-switching", |value| {
        let enabled = match value.trim() {
            "on" | "true" | "1" => true,
            "off" | "false" | "0" => false,
            _ => {
                tracing::warn!(%value, "invalid recent-tab switching setting");
                return;
            }
        };
        with_handles(|handles| {
            handles.state.borrow_mut().settings.recent_tab_switching = enabled;
            if !enabled {
                tabs::cancel_recent();
            }
            persist(&handles.options, &handles.state);
            refresh_settings();
        });
    });
    simple_action(app, "dev-toggle-account", tabs::toggle_account);
    string_action(app, "dev-activate-tab", |value| {
        tabs::activate_by_title(value);
    });
    string_action(app, "dev-open-tab", |value| {
        tabs::open_parameter(value);
    });
    simple_action(app, "dev-open-news", || {
        with_handles(|handles| news_ui::open(&handles.window, &handles.state, &handles.options));
    });
    research_actions::register(app);
    string_action(app, "dev-select-news", |value| {
        if !news_ui::dev_select(value) {
            tracing::warn!(%value, "dev-select-news found no matching story");
        }
    });
    string_action(app, "dev-news-filter", news_ui::dev_filter);
    string_action(app, "dev-news-scope", news_ui::dev_scope);
    string_action(app, "dev-news-provider", news_ui::dev_provider);
    simple_action(app, "dev-news-refresh", news_ui::dev_refresh);
    string_action(app, "dev-set-font", |value| {
        let Some(preset) = ui_state::FontPreset::parse(value) else {
            tracing::warn!(%value, "unknown font preset");
            return;
        };
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.settings.font == preset {
                    return;
                }
                state.settings.font = preset;
            }
            theme::install_for(&theme::active(), &handles.state.borrow());
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
            refresh_settings();
        });
    });
    string_action(app, "dev-set-font-apply-all", |value| {
        let enabled = !matches!(value.trim(), "off" | "false" | "0");
        with_handles(|handles| {
            handles.state.borrow_mut().settings.font_apply_all = enabled;
            theme::install_for(&theme::active(), &handles.state.borrow());
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
        });
    });
    string_action(app, "dev-set-ui-scale", |value| {
        let Ok(scale) = value.trim().parse::<u16>() else {
            tracing::warn!(%value, "invalid UI scale");
            return;
        };
        if !ui_state::UI_SCALES.contains(&scale) {
            tracing::warn!(%value, "unsupported UI scale");
            return;
        }
        with_handles(|handles| {
            handles.state.borrow_mut().settings.ui_scale = scale;
            theme::install_for(&theme::active(), &handles.state.borrow());
            let (width, height) = chrome::scaled_size(
                handles.window.upcast_ref(),
                crate::gui::app::WINDOW_MIN_WIDTH,
                crate::gui::app::WINDOW_MIN_HEIGHT,
            );
            handles.window.set_size_request(width, height);
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
        });
    });
    string_action(app, "dev-set-numeric-font", |value| {
        let Some(numeric) = ui_state::NumericFont::parse(value) else {
            tracing::warn!(%value, "unknown numeric font");
            return;
        };
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.settings.numeric_font == numeric {
                    return;
                }
                state.settings.numeric_font = numeric;
            }
            theme::install_for(&theme::active(), &handles.state.borrow());
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
            refresh_settings();
        });
    });
    string_action(app, "dev-status", |value| {
        with_handles(|handles| {
            let (font, numeric_font, scale, font_apply_all, ui_scale) = {
                let state = handles.state.borrow();
                (
                    state.settings.font.as_str(),
                    state.settings.numeric_font.as_str(),
                    state.settings.text_scale,
                    state.settings.font_apply_all,
                    state.settings.ui_scale,
                )
            };
            let settings_open = SETTINGS.with(|slot| slot.borrow().is_some());
            let settings_page = SETTINGS_STACK.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|stack| settings::current_page(stack))
            });
            let mut status = tabs::tab_status();
            if let Some(map) = status.as_object_mut() {
                map.insert(
                    "settings".to_string(),
                    serde_json::json!({
                        "open": settings_open,
                        "page": settings_page,
                        "search": settings::settings_search::dev_status(),
                        "ai": settings::ai::dev_status(),
                    }),
                );
                map.insert("font".to_string(), serde_json::json!(font));
                map.insert("numeric_font".to_string(), serde_json::json!(numeric_font));
                map.insert("text_scale".to_string(), serde_json::json!(scale));
                map.insert(
                    "font_apply_all".to_string(),
                    serde_json::json!(font_apply_all),
                );
                map.insert("ui_scale".to_string(), serde_json::json!(ui_scale));
                map.insert("news".to_string(), news_ui::dev_status());
                map.insert("research".to_string(), research::dev_status());
                map.insert("overview".to_string(), overview::dev_status());
                map.insert("dropdowns".to_string(), widgets::scroll_dev_status());
                map.insert("asset_search".to_string(), search::status());
                {
                    // The listing the app actually selected, which row activation
                    // sets. A symbol alone does not prove the listing was kept.
                    let state = handles.state.borrow();
                    map.insert(
                        "webull_listing".to_string(),
                        serde_json::json!({
                            "selected": crate::gui::search_webull::listing_for(&state.selection.symbol)
                                .map(|listing| serde_json::json!({
                                    "symbol": listing.symbol,
                                    "ticker_id": listing.ticker_id,
                                    "exchange": listing.exchange,
                                })),
                        }),
                    );
                }
                map.insert("scroll_motion".to_string(), scroll_motion::dev_status());
                map.insert("watch_drawer".into(), watch::drawer_status(handles));
                {
                    let state = handles.state.borrow();
                    map.insert("screener".to_string(), screener::status(&state));
                    map.insert("movers".to_string(), movers::status(&state));
                    map.insert("summary".to_string(), summary::status());
                    map.insert("calendar".to_string(), calendar::status(&state));
                }
                watch::status_entries(map, &handles.state);
                if let Some(window) = tabs::heatmap_view() {
                    map.insert(
                        "heatmap".to_string(),
                        serde_json::json!({
                            "zoom": window.zoom.get(),
                            "pan": window.pan.get(),
                        }),
                    );
                }
                let state = handles.state.borrow();
                let key = (state.selection.symbol.clone(), state.selection.timeframe);
                let (bars, last_volume, max_volume, last_time, last_close) =
                    crate::gui::chart_series::series(&state, &key)
                        .map(|bars| {
                            (
                                bars.len(),
                                bars.last().map(|bar| bar.volume),
                                bars.iter().map(|bar| bar.volume).max(),
                                bars.last().map(|bar| bar.time.to_rfc3339()),
                                bars.last().map(|bar| alpa_chart::to_f64(bar.close)),
                            )
                        })
                        .unwrap_or((0, None, None, None, None));
                let raw = state
                    .series
                    .bars
                    .get(&key)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let raw_bars = raw.len();
                let raw_last_time = raw.last().map(|bar| bar.time.to_rfc3339());
                let raw_last_close = raw.last().map(|bar| alpa_chart::to_f64(bar.close));
                let replay_status = replay::dev_status(&state);
                let right_blank = crate::gui::chart_series::series(&state, &key).map(|all| {
                    let (visible, offset) = chart_widget::viewport(&state, all.len());
                    chart_widget::view_slice(all.len(), visible, offset).pad_end
                });
                let presentation_last =
                    crate::gui::chart_series::series(&state, &key).and_then(|bars| {
                        let presentation = crate::gui::chart_series::presentation(
                            state.chart_prefs.style.candle,
                            bars,
                        );
                        presentation.as_ref().last().map(|bar| {
                            serde_json::json!({
                                "time": bar.time.to_rfc3339(),
                                "open": alpa_chart::to_f64(bar.open),
                                "high": alpa_chart::to_f64(bar.high),
                                "low": alpa_chart::to_f64(bar.low),
                                "close": alpa_chart::to_f64(bar.close),
                                "volume": bar.volume,
                            })
                        })
                    });
                let (indicator_last_values, indicator_points) =
                    crate::gui::chart_series::series(&state, &key)
                        .map(|bars| {
                            chart_widget::with_outputs(&state, bars, |outputs| {
                                let last = outputs
                                    .iter()
                                    .map(|output| {
                                        output
                                            .lines
                                            .iter()
                                            .map(|line| line.values.last().copied().flatten())
                                            .collect::<Vec<_>>()
                                    })
                                    .collect::<Vec<_>>();
                                let points = outputs
                                    .iter()
                                    .map(|output| {
                                        output.lines.first().map(|line| line.values.len())
                                    })
                                    .collect::<Vec<_>>();
                                (last, points)
                            })
                        })
                        .unwrap_or_default();
                let badges = crate::gui::chart_widget::events::badge_count();
                let badge_popover = crate::gui::chart_widget::events::popover_open();
                map.insert(
                    "chart".to_string(),
                    serde_json::json!({
                        "symbol": state.selection.symbol,
                        // The listing the visible series was built for. Two
                        // venues can share a symbol, so this is not implied.
                        "listing": state.selection.listing,
                        "timeframe": state.selection.timeframe.as_api(),
                        "style": state.chart_prefs.style.candle.as_id(),
                        "presentation_last": presentation_last,
                        "drawing_count": state.drawings.store.get(&state.selection.symbol, state.selection.timeframe).len(),
                        "measuring": state.viewport.measure.is_some(),
                        "visible": state.viewport.visible,
                        "offset": state.viewport.offset,
                        "candle_offset": state.chart_prefs.candle_offset,
                        "relative_offset": chart_offset::relative(
                            state.viewport.offset,
                            state.chart_prefs.candle_offset,
                        ),
                        "right_blank": right_blank,
                        "animated": state.viewport.view_anim.is_some(),
                        "target_visible": state.viewport.view_anim.map(|anim| anim.target_visible),
                        "target_offset": state.viewport.view_anim.map(|anim| anim.target_offset),
                        "view": state.viewport.view_anim.map(|anim| serde_json::json!({
                            "visible": anim.visible,
                            "offset": anim.offset,
                            "lo": anim.range.map(|range| range.0),
                            "hi": anim.range.map(|range| range.1),
                        })),
                        "bars": bars,
                        "last_volume": last_volume,
                        "max_volume": max_volume,
                        "last_time": last_time,
                        "last_close": last_close,
                        "raw_bars": raw_bars,
                        "raw_last_time": raw_last_time,
                        "raw_last_close": raw_last_close,
                        "replay": replay_status,
                        "volume_profile": volume_profile::dev_status(&state),
                        "indicator_last_values": indicator_last_values,
                        "indicator_points": indicator_points,
                        "fallback": state
                            .series.fallback
                            .contains(&(state.selection.symbol.clone(), state.selection.timeframe)),
                        "status": state.status,
                        "auto_scale": state.chart_prefs.auto_scale,
                        "log_scale": state.chart_prefs.log_scale,
                        "extended": state.chart_prefs.extended_hours,
                        "auto_toggle_active": crate::gui::chart_widget::auto_scale_toggle_active(),
                        "price_range": state.viewport.price_range,
                        "range": crate::gui::chart_widget::current_price_range(&state),
                        "history_loading": state.series.history.get(&key).is_some_and(|load| load.loading),
                        "indicator_warmup": crate::gui::history::indicator_warmup(&state),
                        "events": state.chart_events.status_json(&state.selection.symbol),
                        "event_error": state.chart_events.error(&state.selection.symbol),
                        "badges": badges,
                        "badge_centers": crate::gui::chart_widget::events::badge_centers(&state),
                        "badge_popover": badge_popover,
                    }),
                );
            }
            match serde_json::to_string_pretty(&status) {
                Ok(body) => {
                    if let Err(error) = std::fs::write(value, body) {
                        tracing::warn!(%error, path = %value, "dev-status write failed");
                    }
                }
                Err(error) => tracing::warn!(%error, "dev-status encode failed"),
            }
        });
    });
    string_action(app, "dev-open-overview", |value| {
        with_handles(|handles| {
            overview::open(&handles.window, &handles.state, &handles.options, value)
        });
    });
    string_action(app, "dev-overview-tab", overview::show_tab);
    simple_action(app, "dev-close-overview", overview::close_all);
    calendar::install(app);
    screener::install(app);
    movers::install(app);
    simple_action(app, "dev-open-heatmap", || {
        HEATMAP.with(|slot| {
            if let Some(open) = slot.borrow().as_ref() {
                open();
            }
        });
    });
    string_action(app, "dev-heatmap-source", heatmap::dev_select);
    string_action(app, "dev-heatmap-tile", heatmap::dev_activate);
    simple_action(app, "dev-heatmap-editor", heatmap::dev_open_editor);
    simple_action(app, "dev-close-heatmap", heatmap::dev_close);
    simple_action(app, "dev-open-watch-picker", || {
        WATCH_PICKER.with(|slot| {
            if let Some(picker) = slot.borrow().as_ref() {
                picker.popup();
            }
        });
    });
    simple_action(app, "dev-close-watch-picker", || {
        WATCH_PICKER.with(|slot| {
            if let Some(picker) = slot.borrow().as_ref() {
                picker.popdown();
            }
        });
    });
    simple_action(app, "dev-open-news-settings", || {
        with_handles(|handles| {
            news_settings::open(&handles.window, &handles.state, &handles.options)
        });
    });
    string_action(app, "dev-open-theme-editor", |value| {
        with_handles(|handles| {
            let refresh = SETTINGS_REFRESH
                .with(|slot| slot.borrow().clone())
                .unwrap_or_else(|| Rc::new(|| {}));
            let id = value.trim();
            let edit = if id.is_empty() || id == "new" {
                None
            } else {
                Some(id)
            };
            theme_editor::open(
                &handles.window,
                &handles.state,
                &handles.options,
                edit,
                refresh,
            );
        });
    });
    string_action(app, "dev-set-token", |value| {
        let Some((token, color)) = value.split_once('=') else {
            tracing::warn!(%value, "dev-set-token expects token=#rrggbb");
            return;
        };
        let Some(token) = Token::from_id(token.trim()) else {
            tracing::warn!(%value, "unknown theme token");
            return;
        };
        let color = match Color::parse(color.trim()) {
            Ok(color) => color,
            Err(error) => {
                tracing::warn!(%error, "invalid theme color");
                return;
            }
        };
        let Some(handle) = editor() else {
            tracing::warn!("dev-set-token needs an open theme editor");
            return;
        };
        (handle.set_token)(token, color);
    });
    string_action(app, "dev-save-theme", |value| {
        if let Some(handle) = editor() {
            (handle.save)(value.trim());
        }
    });
    simple_action(app, "dev-cancel-editor", || {
        if let Some(handle) = editor() {
            (handle.cancel)();
        }
    });
    simple_action(app, "dev-close-editor", || {
        if let Some(handle) = editor() {
            handle.window.close();
        }
    });
    string_action(app, "dev-set-theme", |value| {
        with_handles(|handles| apply_theme(&handles.options, &handles.state, value.trim()));
    });
    string_action(app, "dev-import-theme", |value| {
        with_handles(
            |handles| match theme::import_file(&handles.options, Path::new(value)) {
                Ok(id) => apply_theme(&handles.options, &handles.state, &id),
                Err(error) => tracing::warn!(%error, path = %value, "theme import failed"),
            },
        );
    });
    string_action(app, "dev-export-theme", |value| {
        with_handles(|handles| {
            let id = handles.state.borrow().settings.theme.clone();
            match theme::export_file(&handles.options, &id, Path::new(value)) {
                Ok(()) => tracing::info!(path = %value, "theme exported"),
                Err(error) => tracing::warn!(%error, path = %value, "theme export failed"),
            }
        });
    });
    string_action(app, "dev-export-active", |value| {
        match theme::active().to_toml() {
            Ok(body) => {
                if let Err(error) = std::fs::write(value, body) {
                    tracing::warn!(%error, path = %value, "active theme export failed");
                }
            }
            Err(error) => tracing::warn!(%error, "active theme export failed"),
        }
    });
    simple_action(app, "dev-open-indicators", || {
        with_handles(|handles| {
            indicators_ui::open(&handles.window, &handles.state, &handles.options)
        });
    });
    string_action(app, "dev-edit-indicator", |value| {
        with_handles(|handles| {
            let wanted = value.trim();
            let index = handles
                .state
                .borrow()
                .settings
                .indicators
                .iter()
                .position(|config| config.id == wanted)
                .or_else(|| {
                    handles
                        .state
                        .borrow()
                        .settings
                        .indicators
                        .iter()
                        .position(|config| config.params.kind().id() == wanted)
                });
            match index {
                Some(index) => indicator_editor::edit_indicator(
                    &handles.window,
                    &handles.state,
                    &handles.options,
                    Some(index),
                    Rc::new(|| {}),
                ),
                None => tracing::warn!(%value, "unknown indicator id"),
            }
        });
    });
    string_action(app, "dev-add-indicator", |value| {
        let (id, period) = value
            .trim()
            .split_once(':')
            .map_or((value.trim(), None), |(id, period)| {
                (id, period.parse::<usize>().ok())
            });
        let Some(kind) = IndicatorKind::from_id(id) else {
            tracing::warn!(%value, "unknown indicator kind");
            return;
        };
        let mut params = kind.default_config().params;
        if let Some(period) = period {
            let Some(updated) = params.with_period(period) else {
                tracing::warn!(%value, "indicator family does not accept a period");
                return;
            };
            params = updated;
        }
        with_handles(|handles| {
            if kind.pane() == alpa_indicators::Pane::Separate {
                let used = handles
                    .state
                    .borrow()
                    .settings
                    .indicators
                    .iter()
                    .filter(|config| {
                        config.visible && config.pane() == alpa_indicators::Pane::Separate
                    })
                    .count();
                if used >= alpa_indicators::MAX_PANE_INDICATORS {
                    tracing::warn!("separate pane limit reached");
                    return;
                }
            }
            let mut config = IndicatorConfig {
                id: String::new(),
                params,
                ..kind.default_config()
            };
            config.color = None;
            let mut used = std::collections::BTreeSet::new();
            for existing in &handles.state.borrow().settings.indicators {
                used.insert(existing.id.clone());
            }
            config.ensure_id(&mut used);
            handles.state.borrow_mut().settings.indicators.push(config);
            persist(&handles.options, &handles.state);
            theme::queue_redraw();
        });
    });
    simple_action(app, "dev-clear-indicators", || {
        with_handles(|handles| {
            handles.state.borrow_mut().settings.indicators.clear();
            persist(&handles.options, &handles.state);
            theme::queue_redraw();
        });
    });
    string_action(app, "dev-set-market-data", |value| {
        let Some(next) = crate::gui::state::MarketDataSource::parse(value) else {
            tracing::warn!(%value, "unknown market-data source");
            return;
        };
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.settings.market_data == next {
                    return;
                }
                replay::exit_context(&mut state);
                state.settings.market_data = next;
                state.loading = true;
                state.viewport.measure = None;
                state.series.bars.clear();
                state.chart_bars.clear();
                state.series.quotes.clear();
                state.series.dirty.clear();
                let feed = state.settings.feed;
                let refresh_secs = state.settings.refresh_secs;
                let account_refresh_secs = state.settings.account_refresh_secs;
                let quote_refresh_secs = state.settings.quote_refresh_secs;
                let _ = state.commands.try_send(Command::SetSettings {
                    feed,
                    market_data: next,
                    refresh_secs,
                    account_refresh_secs,
                    quote_refresh_secs,
                });
            }
            persist(&handles.options, &handles.state);
            crate::gui::watch_sort_data::refresh_soon(true);
            theme::queue_redraw();
        });
    });
    chart::register(app);
    search::register(app);
    scroll::register(app);
    watch::register(app);
    simple_action(app, "dev-close-settings", || {
        let window = SETTINGS.with(|slot| slot.borrow().clone());
        clear_settings();
        if let Some(window) = window {
            window.close();
        }
    });
}
