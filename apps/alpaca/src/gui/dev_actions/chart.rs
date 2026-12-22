use super::{string_action, with_handles};
use crate::gui::chart_offset;
use crate::gui::chart_series;
use crate::gui::chart_widget;
use crate::gui::persist::persist;
use crate::gui::replay;
use crate::gui::theme;
use crate::gui::Command;

pub(super) fn register(app: &gtk4::Application) {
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
                if state.chart_extended_hours == on {
                    return;
                }
                replay::exit_context(&mut state);
                state.chart_extended_hours = on;
                state.offset = chart_offset::latest(state.chart_candle_offset);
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
            handles.state.borrow_mut().hover = hover;
            theme::queue_redraw();
        });
    });
}
