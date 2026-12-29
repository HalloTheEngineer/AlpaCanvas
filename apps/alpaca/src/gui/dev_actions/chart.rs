use super::registry::{StatusContext, StatusEntry};
use super::{simple_action, string_action, with_handles, with_ui};
use crate::gui::chart_offset;
use crate::gui::chart_series;
use crate::gui::chart_style::CandleStyle;
use crate::gui::chart_widget;
use crate::gui::persist::persist;
use crate::gui::replay;
use crate::gui::theme;
use crate::gui::updates::handle_update;
use crate::gui::volume_profile;
use crate::gui::{engine::Update, Command};

/// Deterministic bars for the selected symbol. The newest fallback bar is two
/// days newer than the newest primary bar, so a tail merge across providers
/// would be visible as an extra bar.
fn fixture_bars(base: f64, count: usize, fallback: bool) -> Vec<alpa_domain::Bar> {
    let now = chrono::Utc::now();
    let day = chrono::Duration::days(1);
    let end = if fallback { now } else { now - day * 2 };
    fixture_bars_ending(end, base, count)
}

/// The same deterministic series, ending at a caller-chosen session.
fn fixture_bars_ending(
    end: chrono::DateTime<chrono::Utc>,
    base: f64,
    count: usize,
) -> Vec<alpa_domain::Bar> {
    let day = chrono::Duration::days(1);
    let decimal = |value: f64| rust_decimal::Decimal::try_from(value).unwrap_or_default();
    (0..count)
        .map(|index| {
            let close = base + index as f64 * 0.1;
            alpa_domain::Bar {
                time: end - day * (count - index) as i32,
                open: decimal(close - 0.2),
                high: decimal(close + 0.3),
                low: decimal(close - 0.5),
                close: decimal(close),
                volume: 1_000_000,
                trade_count: None,
                vwap: None,
            }
        })
        .collect()
}

fn send_fixture(fallback: bool, base: f64, count: usize) {
    send_series(fixture_bars(base, count, fallback), fallback);
}

fn send_series(bars: Vec<alpa_domain::Bar>, fallback: bool) {
    with_ui(|ui| {
        with_handles(|handles| {
            let (symbol, timeframe, selection) = {
                let state = handles.state.borrow();
                let generation = *state.selection.generation.borrow();
                (
                    state.selection.symbol.clone(),
                    state.selection.timeframe,
                    crate::gui::engine::FallbackSelection {
                        listing: state.selection.listing,
                        generation,
                    },
                )
            };
            handle_update(
                ui,
                &handles.state,
                Update::Bars {
                    symbol,
                    timeframe,
                    bars,
                    at: chrono::Utc::now(),
                    cached: false,
                    fallback: fallback.then_some(selection),
                },
            );
        });
    });
}

/// The engine only asks for a fallback when the primary answered with nothing,
/// so the fixture drops the held series first. Sending a fallback over a full
/// primary series is an answer the engine never produces, and the panel now
/// discards it.
fn show_fallback(base: f64, count: usize) {
    with_handles(|handles| {
        let symbol = handles.state.borrow().selection.symbol.clone();
        crate::gui::watchlist_rows::forget_series(&mut handles.state.borrow_mut(), &symbol);
    });
    send_fixture(true, base, count);
}

/// Four markers on real sessions: a reported and a scheduled quarter, a
/// dividend, and a split, so every marker style is on screen.
fn inject_chart_events() {
    with_handles(|handles| {
        let prepared = {
            let state = handles.state.borrow();
            let key = (state.selection.symbol.clone(), state.selection.timeframe);
            let bars = state.series.bars.get(&key).cloned().unwrap_or_default();
            let symbol = state.selection.symbol.clone();
            (symbol, bars, state.viewport.visible.max(20))
        };
        let (symbol, bars, visible) = prepared;
        if bars.len() < 4 {
            tracing::warn!("chart events need at least four loaded bars");
            return;
        }
        use crate::gui::chart_events::{ChartMarker, MarkerBody};
        // Spread the fixtures across the visible window so the labels do not
        // collide the way real quarterly and dividend dates rarely do.
        let first = bars.len().saturating_sub(visible);
        let span = bars.len() - first - 1;
        let at = |fraction: f64| {
            let index = first + (span as f64 * fraction).round() as usize;
            alpa_chart::et_date(bars[index].time)
        };
        let events = vec![
            ChartMarker {
                id: "earnings-fixture-2".to_string(),
                date: at(0.35),
                body: MarkerBody::Earnings {
                    fiscal_year: 2026,
                    fiscal_quarter: 2,
                    reported: true,
                    actual_eps: Some(0.07),
                },
            },
            ChartMarker {
                id: "dividend-fixture".to_string(),
                date: at(0.55),
                body: MarkerBody::Dividend {
                    amount: Some(0.27),
                    currency: Some("USD".to_string()),
                    pay_date: None,
                    plan: None,
                },
            },
            ChartMarker {
                id: "split-fixture".to_string(),
                date: at(0.75),
                body: MarkerBody::Split {
                    ratio: Some("10:1".to_string()),
                    announced: None,
                },
            },
            ChartMarker {
                id: "earnings-fixture-3".to_string(),
                date: at(0.95),
                body: MarkerBody::Earnings {
                    fiscal_year: 2026,
                    fiscal_quarter: 3,
                    reported: false,
                    actual_eps: None,
                },
            },
        ];
        handles
            .state
            .borrow_mut()
            .chart_events
            .inject(&symbol, events, chrono::Utc::now());
    });
    crate::gui::chart_widget::request_frames();
}

/// An older-history page from the primary provider.
fn send_older(count: usize) {
    with_ui(|ui| {
        with_handles(|handles| {
            let (symbol, timeframe) = {
                let state = handles.state.borrow();
                (state.selection.symbol.clone(), state.selection.timeframe)
            };
            handle_update(
                ui,
                &handles.state,
                Update::BarsOlder {
                    symbol,
                    timeframe,
                    bars: fixture_bars(50.0, count, false),
                    exhausted: false,
                },
            );
        });
    });
}

pub(super) fn register(app: &gtk4::Application) {
    // The chart's own refresh command, so a check can ask the provider again
    // without waiting for the periodic tick.
    simple_action(app, "dev-refresh-chart", || {
        with_handles(|handles| {
            handles.state.borrow_mut().loading = true;
            let _ = handles.state.borrow().commands.try_send(Command::Refresh);
        });
    });

    // The same path the segmented timeframe buttons take, so a test can move
    // between intervals without clicking a widget.
    string_action(app, "dev-chart-badge", |value| {
        let index = value.trim().parse::<usize>().unwrap_or(0);
        let opened = std::rc::Rc::new(std::cell::Cell::new(false));
        let flag = opened.clone();
        with_handles(move |handles| {
            flag.set(crate::gui::chart_widget::events::dev_open_badge(
                &handles.state,
                index,
            ));
        });
        if !opened.get() {
            tracing::warn!(%value, "no chart event badge at that index");
        }
    });
    simple_action(app, "dev-chart-badge-close", || {
        crate::gui::chart_widget::events::close_popover();
    });
    string_action(app, "dev-set-timeframe", |value| {
        let Ok(timeframe) = value.trim().parse::<alpa_domain::Timeframe>() else {
            return;
        };
        with_handles(|handles| {
            if crate::gui::chart_controls::select_timeframe(&handles.state, timeframe) {
                theme::queue_redraw();
            }
        });
    });
    string_action(app, "dev-set-refresh", |raw| {
        let Ok(secs) = raw.trim().parse::<u64>() else {
            tracing::warn!(value = raw, "invalid refresh interval");
            return;
        };
        with_handles(|handles| {
            let (feed, market_data, account, quote) = {
                let state = handles.state.borrow();
                (
                    state.settings.feed,
                    state.settings.market_data,
                    state.settings.account_refresh_secs,
                    state.settings.quote_refresh_secs,
                )
            };
            let commands = handles.state.borrow().commands.clone();
            let _ = commands.try_send(Command::SetSettings {
                feed,
                market_data,
                refresh_secs: secs,
                account_refresh_secs: account,
                quote_refresh_secs: quote,
            });
            handles.state.borrow_mut().settings.refresh_secs = secs;
        });
    });
    string_action(app, "dev-chart-bars", |path| {
        with_handles(|handles| {
            let state = handles.state.borrow();
            let key = (state.selection.symbol.clone(), state.selection.timeframe);
            let bars = state
                .series
                .bars
                .get(&key)
                .map(Vec::as_slice)
                .unwrap_or_default();
            match serde_json::to_vec(bars) {
                Ok(body) => {
                    if let Err(error) = std::fs::write(path, body) {
                        tracing::warn!(%error, "dev-chart-bars write failed");
                    }
                }
                Err(error) => tracing::warn!(%error, "dev-chart-bars serialization failed"),
            }
        });
    });
    simple_action(app, "dev-webull-fallback", || {
        show_fallback(100.0, 120);
    });
    // A fallback that reaches the panel after the primary series did.
    simple_action(app, "dev-webull-late-fallback", || {
        send_fixture(true, 90.0, 120);
    });
    // A fallback whose newest candle is older than the one on screen.
    simple_action(app, "dev-webull-stale", || {
        let end = chrono::Utc::now() - chrono::Duration::days(10);
        send_series(fixture_bars_ending(end, 80.0, 120), true);
    });
    simple_action(app, "dev-webull-primary", || {
        send_fixture(false, 200.0, 130);
    });
    simple_action(app, "dev-bars-older", || {
        send_older(3);
    });
    simple_action(app, "dev-chart-events", || {
        inject_chart_events();
    });
    string_action(app, "dev-set-candle-offset", |raw| {
        let Ok(offset) = raw.trim().parse::<i64>() else {
            tracing::warn!(value = raw, "invalid candle offset");
            return;
        };
        if offset < 0 {
            tracing::warn!(value = raw, "candle offset must be non-negative");
            return;
        }
        with_handles(|handles| {
            let changed = {
                let mut state = handles.state.borrow_mut();
                chart_widget::set_candle_offset(&mut state, offset)
            };
            if !changed {
                return;
            }
            persist(&handles.options, &handles.state);
            chart_widget::blend_auto_range(&handles.state);
            chart_widget::queue_chart_redraw();
        });
    });
    string_action(app, "dev-set-extended", |value| {
        let on = !matches!(value.trim(), "off" | "false" | "0");
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.chart_prefs.extended_hours == on {
                    return;
                }
                replay::exit_context(&mut state);
                state.chart_prefs.extended_hours = on;
                state.viewport.offset = chart_offset::latest(state.chart_prefs.candle_offset);
                chart_series::rebuild(&mut state);
                let _ = state
                    .commands
                    .try_send(Command::SetChartExtended { extended: on });
            }
            persist(&handles.options, &handles.state);
            theme::queue_redraw();
        });
    });
    string_action(app, "dev-set-hover", |value| {
        let hover = if value.trim() == "none" {
            None
        } else {
            value
                .split_once(',')
                .and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
        };
        with_handles(|handles| {
            handles.state.borrow_mut().viewport.hover = hover;
            theme::queue_redraw();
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
}

/// The visible series, its viewport, the replay cursor, the volume profile and
/// the indicator outputs, as a screenshot check reads them.
pub(super) fn status(ctx: &StatusContext) -> Vec<StatusEntry> {
    let mut entries = Vec::new();
    let state = ctx.state.borrow();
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
    let presentation_last = crate::gui::chart_series::series(&state, &key).and_then(|bars| {
        let presentation =
            crate::gui::chart_series::presentation(state.chart_prefs.style.candle, bars);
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
    let (indicator_last_values, indicator_points) = crate::gui::chart_series::series(&state, &key)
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
                    .map(|output| output.lines.first().map(|line| line.values.len()))
                    .collect::<Vec<_>>();
                (last, points)
            })
        })
        .unwrap_or_default();
    let badges = crate::gui::chart_widget::events::badge_count();
    let badge_popover = crate::gui::chart_widget::events::popover_open();
    entries.push((
                    "chart",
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
                ));
    entries
}
