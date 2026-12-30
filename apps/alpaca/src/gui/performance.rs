//! Account performance panel.

use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::state as ui_state;
use crate::gui::widgets::stat;
use crate::gui::AppState;
use alpa_domain::MonthlyReturn;
use chrono::NaiveDate;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Label, Orientation};

use crate::gui::theme;

#[derive(Clone)]
pub(crate) struct PerformanceWidgets {
    pub(crate) panel: gtk4::Box,
    pub(crate) period: Label,
    pub(crate) drawdown: Label,
    pub(crate) best: Label,
    pub(crate) worst: Label,
    pub(crate) volatility: Label,
    pub(crate) win: Label,
    pub(crate) benchmark: Label,
    pub(crate) monthly_section: gtk4::Box,
    pub(crate) monthly: gtk4::Box,
}

pub(crate) fn build_performance_panel() -> PerformanceWidgets {
    let panel = gtk4::Box::new(Orientation::Vertical, 6);
    panel.add_css_class("performance-panel");

    let stats = gtk4::Box::new(Orientation::Horizontal, 22);
    let (period_box, period) = stat("PERIOD RETURN");
    let (drawdown_box, drawdown) = stat("MAX DRAWDOWN");
    let (best_box, best) = stat("BEST DAY");
    let (worst_box, worst) = stat("WORST DAY");
    let (volatility_box, volatility) = stat("DAILY VOL");
    let (win_box, win) = stat("WIN RATE");
    stats.append(&period_box);
    stats.append(&drawdown_box);
    stats.append(&best_box);
    stats.append(&worst_box);
    stats.append(&volatility_box);
    stats.append(&win_box);
    panel.append(&stats);

    let benchmark = Label::new(None);
    benchmark.add_css_class("benchmark-line");
    benchmark.set_xalign(0.0);
    benchmark.set_visible(false);
    panel.append(&benchmark);

    let monthly_section = gtk4::Box::new(Orientation::Vertical, 4);
    let title = Label::new(Some("MONTHLY RETURNS"));
    title.add_css_class("stat-label");
    title.set_xalign(0.0);
    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
    scroll.set_min_content_height(46);
    let monthly = gtk4::Box::new(Orientation::Horizontal, 8);
    scroll.set_child(Some(&monthly));
    monthly_section.append(&title);
    monthly_section.append(&scroll);
    monthly_section.set_visible(false);
    panel.append(&monthly_section);
    panel.set_visible(false);

    PerformanceWidgets {
        panel,
        period,
        drawdown,
        best,
        worst,
        volatility,
        win,
        benchmark,
        monthly_section,
        monthly,
    }
}

impl PerformanceWidgets {
    pub(crate) fn populate(&self, state: &AppState) {
        let Some(history) = state.account.equity.as_ref() else {
            self.panel.set_visible(false);
            return;
        };
        if history.range != state.equity_view.range {
            self.panel.set_visible(false);
            return;
        }
        let performance = history.performance(state.equity_view.adjust_cashflows);
        set_colored_percent(&self.period, performance.period_return);
        if let Some(drawdown) = performance.max_drawdown {
            self.drawdown.set_markup(&format!(
                "<span foreground=\"{}\">-{:.2}%</span>",
                theme::down_hex(),
                drawdown.fraction * 100.0
            ));
        } else {
            self.drawdown.set_text("0.00%");
        }
        set_colored_percent(&self.best, performance.best_day.map(|day| day.fraction));
        set_colored_percent(&self.worst, performance.worst_day.map(|day| day.fraction));
        set_plain_percent(&self.volatility, performance.volatility);
        if performance.total_days == 0 {
            self.win.set_text("—");
        } else {
            let rate = performance.positive_days as f64 / performance.total_days as f64 * 100.0;
            let color = if rate >= 50.0 {
                theme::up_hex()
            } else {
                theme::down_hex()
            };
            self.win.set_markup(&format!(
                "<span foreground=\"{color}\">{rate:.0}%</span> <span foreground=\"{}\">({}/{})</span>",
                theme::muted_hex(),
                performance.positive_days,
                performance.total_days
            ));
        }
        let points = history.points_for(state.equity_view.adjust_cashflows);
        let daily = history.timeframe == "1D";
        if let Some(benchmark) = state.account.benchmark.as_ref() {
            if let Some(spy) = benchmark.period_return(&points, daily) {
                let spy_pct = spy * 100.0;
                let stale = if state.account.benchmark_error.is_some() {
                    format!(
                        "  <span foreground=\"{}\">· stale</span>",
                        theme::muted_hex()
                    )
                } else {
                    String::new()
                };
                if let Some(relative) = history
                    .window_return(state.equity_view.adjust_cashflows)
                    .map(|equity| equity - spy)
                {
                    let relative_pct = relative * 100.0;
                    let color = if relative >= 0.0 {
                        theme::up_hex()
                    } else {
                        theme::down_hex()
                    };
                    self.benchmark.set_markup(&format!(
                        "<span foreground=\"{}\">SPY {spy_pct:+.2}%</span>  <span foreground=\"{}\">·</span>  <span foreground=\"{color}\">relative {relative_pct:+.2}%</span>{stale}",
                        theme::muted_hex(),
                        theme::muted_hex()
                    ));
                } else {
                    self.benchmark.set_markup(&format!(
                        "<span foreground=\"{}\">SPY {spy_pct:+.2}%</span>{stale}",
                        theme::muted_hex()
                    ));
                }
                self.benchmark.set_visible(true);
            } else {
                self.benchmark.set_visible(false);
            }
        } else if let Some(error) = state.account.benchmark_error.as_ref() {
            self.benchmark.set_markup(&format!(
                "<span foreground=\"{}\">SPY unavailable</span>  <span foreground=\"{}\">· {}</span>",
                theme::down_hex(),
                theme::muted_hex(),
                glib::markup_escape_text(error)
            ));
            self.benchmark.set_visible(true);
        } else if state.account.benchmark_loading {
            self.benchmark.set_markup(&format!(
                "<span foreground=\"{}\">SPY loading…</span>",
                theme::muted_hex()
            ));
            self.benchmark.set_visible(true);
        } else {
            self.benchmark.set_visible(false);
        }
        self.populate_monthly(&performance.monthly_returns);
        self.panel.set_visible(
            state.viewport.view == ui_state::ChartView::Equity && state.equity_view.show_stats,
        );
    }

    pub(crate) fn populate_monthly(&self, returns: &[MonthlyReturn]) {
        if returns.len() < 2 {
            self.monthly_section.set_visible(false);
            return;
        }
        while let Some(child) = self.monthly.first_child() {
            self.monthly.remove(&child);
        }
        for monthly in returns {
            let card = gtk4::Box::new(Orientation::Vertical, 1);
            card.add_css_class("month-card");
            let date = NaiveDate::from_ymd_opt(monthly.year, monthly.month, 1)
                .map(|date| date.format("%b %y").to_string())
                .unwrap_or_else(|| format!("{}/{}", monthly.month, monthly.year));
            let name = Label::new(Some(&date));
            name.add_css_class("stat-label");
            name.set_xalign(0.0);
            let value = Label::new(None);
            value.add_css_class("month-value");
            value.set_xalign(0.0);
            let color = if monthly.fraction >= 0.0 {
                theme::up_hex()
            } else {
                theme::down_hex()
            };
            value.set_markup(&format!(
                "<span foreground=\"{color}\">{:+.2}%</span>",
                monthly.fraction * 100.0
            ));
            card.append(&name);
            card.append(&value);
            self.monthly.append(&card);
        }
        self.monthly_section.set_visible(true);
    }
}

fn set_colored_percent(label: &Label, value: Option<f64>) {
    if let Some(value) = value {
        let color = if value > 0.0 {
            theme::up_hex()
        } else if value < 0.0 {
            theme::down_hex()
        } else {
            theme::muted_hex()
        };
        label.set_markup(&format!(
            "<span foreground=\"{color}\">{:+0.2}%</span>",
            value * 100.0
        ));
    } else {
        label.set_text("—");
    }
}

fn set_plain_percent(label: &Label, value: Option<f64>) {
    if let Some(value) = value {
        label.set_text(&format!("{:.2}%", value * 100.0));
    } else {
        label.set_text("—");
    }
}
