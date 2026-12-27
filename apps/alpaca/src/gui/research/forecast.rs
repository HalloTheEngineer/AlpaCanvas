//! Price forecast chart for a research result.
//!
//! The chart is a visualization only: the median, interval, and analyst
//! overlay are read from the saved report or a live consensus. No number here
//! changes the rating or the stored price model.

use super::helpers::{card, section_heading, text_label};
use crate::gui::{components, theme};
use alpa_research::{PriceModel, PriceTarget, ResearchReport};
use alpa_theme::Token;
use chrono::{DateTime, Duration, Utc};
use gtk4::prelude::*;
use gtk4::{cairo, Box as GtkBox, DrawingArea, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

const HISTORY_DAYS: i64 = 730;
const FAN_STEPS: usize = 72;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HistoryPoint {
    pub at: DateTime<Utc>,
    pub close: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AnalystTargets {
    pub high: f64,
    pub low: f64,
    pub mean: f64,
    pub median: Option<f64>,
    pub analysts: u32,
    pub updated: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FairValueBand {
    pub(crate) low: f64,
    pub(crate) base: f64,
    pub(crate) high: f64,
}

struct ForecastData {
    run_id: String,
    symbol: String,
    as_of: DateTime<Utc>,
    target: PriceTarget,
    fair_value: Option<FairValueBand>,
    history: Vec<HistoryPoint>,
    analyst: Option<AnalystTargets>,
    note: Option<String>,
}

pub(crate) struct ForecastView {
    pub root: GtkBox,
    title: Label,
    detail: Label,
    badge: Label,
    note: Label,
    area: DrawingArea,
    data: Rc<RefCell<Option<ForecastData>>>,
}

impl ForecastView {
    pub fn new() -> Self {
        let root = card("research-forecast");
        let heading = GtkBox::new(Orientation::Horizontal, 8);
        let title = section_heading("Price forecast");
        title.set_hexpand(true);
        heading.append(&title);
        let badge = components::badge(
            "Very wide — low precision",
            components::Tone::Warning,
            "research-forecast-badge",
        );
        badge.set_visible(false);
        heading.append(&badge);
        root.append(&heading);

        let detail = text_label("ui-detail");
        detail.set_max_width_chars(110);
        root.append(&detail);

        let area = DrawingArea::new();
        area.set_content_height(250);
        area.set_hexpand(true);
        area.add_css_class("research-forecast-chart");
        root.append(&area);

        let note = text_label("ui-muted");
        note.set_max_width_chars(110);
        note.set_visible(false);
        root.append(&note);

        let data = Rc::new(RefCell::new(None::<ForecastData>));
        {
            let data = data.clone();
            area.set_draw_func(move |_, cr, width, height| {
                draw(
                    cr,
                    f64::from(width),
                    f64::from(height),
                    data.borrow().as_ref(),
                );
            });
        }
        {
            let redraw = area.clone();
            theme::on_theme_change(&area, move || redraw.queue_draw());
        }

        let view = Self {
            root,
            title,
            detail,
            badge,
            note,
            area,
            data,
        };
        view.set_report(None);
        view
    }

    /// Bind a report or clear the chart.
    pub fn set_report(&self, report: Option<&ResearchReport>) {
        let mut data = self.data.borrow_mut();
        *data = report.and_then(|report| {
            let target = match report.price_model.as_ref()? {
                PriceModel::Available(target) => target,
                PriceModel::Unavailable(_) => return None,
            };
            Some(ForecastData {
                run_id: report.run_id.clone(),
                symbol: report.symbol.clone(),
                as_of: target.as_of.unwrap_or(report.created_at),
                target: target.clone(),
                fair_value: report.fair_value.as_ref().and_then(|model| {
                    model.available().map(|value| FairValueBand {
                        low: value.low,
                        base: value.base,
                        high: value.high,
                    })
                }),
                history: Vec::new(),
                analyst: None,
                note: None,
            })
        });
        drop(data);
        self.refresh_labels();
        self.area.queue_draw();
    }

    /// Attach historical closes for the displayed run.
    pub fn set_history(&self, run_id: &str, mut points: Vec<HistoryPoint>) {
        let mut data = self.data.borrow_mut();
        let Some(forecast) = data.as_mut() else {
            return;
        };
        if forecast.run_id != run_id {
            return;
        }
        points.retain(|point| {
            point.at <= forecast.as_of && point.close.is_finite() && point.close > 0.0
        });
        points.sort_by_key(|point| point.at);
        points.dedup_by_key(|point| point.at);
        forecast.history = points;
        drop(data);
        self.refresh_labels();
        self.area.queue_draw();
    }

    /// Attach live analyst consensus, when the Finnhub plan supplies it.
    pub fn set_analyst(&self, run_id: &str, targets: Option<AnalystTargets>, note: Option<String>) {
        let mut data = self.data.borrow_mut();
        let Some(forecast) = data.as_mut() else {
            return;
        };
        if forecast.run_id != run_id {
            return;
        }
        forecast.analyst = targets;
        forecast.note = note;
        drop(data);
        self.refresh_labels();
        self.area.queue_draw();
    }

    /// Move only the fair-value band, keeping history and analyst overlays.
    pub fn set_fair_value(&self, band: Option<FairValueBand>) {
        let mut data = self.data.borrow_mut();
        let Some(forecast) = data.as_mut() else {
            return;
        };
        forecast.fair_value = band;
        drop(data);
        self.refresh_labels();
        self.area.queue_draw();
    }

    pub fn set_note(&self, note: impl Into<String>) {
        let mut data = self.data.borrow_mut();
        let Some(forecast) = data.as_mut() else {
            return;
        };
        forecast.note = Some(note.into());
        drop(data);
        self.refresh_labels();
    }

    fn refresh_labels(&self) {
        let data = self.data.borrow();
        let Some(forecast) = data.as_ref() else {
            self.title.set_text("Price forecast");
            self.detail
                .set_text("No price model was saved for this run.");
            self.badge.set_visible(false);
            self.note.set_visible(false);
            return;
        };
        let target = &forecast.target;
        self.title.set_text(&format!(
            "Price forecast · {} trading days",
            target.horizon_trading_days.unwrap_or(target.horizon_days)
        ));
        let mut detail = format!(
            "{} · current {:.2} · scenario midpoint {:.2} ({:+.1}%) · scenario range {:.2}–{:.2}",
            forecast.symbol,
            target.current_price,
            target.target,
            target.expected_return * 100.0,
            target.low,
            target.high
        );
        if let Some(band) = forecast.fair_value {
            detail.push_str(&format!(
                " · undated fair value {:.2} ({:.2}–{:.2})",
                band.base, band.low, band.high
            ));
        }
        if let Some(analyst) = forecast.analyst.as_ref() {
            detail.push_str(&format!(
                " · dashed: analyst consensus {:.2}–{:.2}, mean {:.2} ({} analysts)",
                analyst.low, analyst.high, analyst.mean, analyst.analysts
            ));
            if let Some(updated) = analyst.updated.as_ref() {
                detail.push_str(&format!(" · updated {updated}"));
            }
        }
        self.detail.set_text(&detail);
        self.badge.set_visible(is_very_wide(target));
        self.note.set_visible(forecast.note.is_some());
        if let Some(note) = forecast.note.as_ref() {
            self.note.set_text(note);
        }
    }

    pub fn status_json(&self) -> serde_json::Value {
        let data = self.data.borrow();
        let Some(forecast) = data.as_ref() else {
            return serde_json::json!({
                "available": false,
                "history_points": 0,
                "forecast_points": 0,
                "analyst": false,
            });
        };
        serde_json::json!({
            "available": true,
            "symbol": forecast.symbol,
            "run_id": forecast.run_id,
            "history_points": forecast.history.len(),
            "forecast_points": FAN_STEPS + 1,
            "horizon_trading_days": forecast.target.horizon_trading_days.unwrap_or(forecast.target.horizon_days),
            "wide": is_very_wide(&forecast.target),
            "log_scale": is_log_scale(&forecast.target),
            "analyst": forecast.analyst.is_some(),
            "note": forecast.note,
            "target": forecast.target.target,
            "low": forecast.target.low,
            "high": forecast.target.high,
            "fair_value": forecast.fair_value.map(|band| band.base),
            "fair_value_low": forecast.fair_value.map(|band| band.low),
            "fair_value_high": forecast.fair_value.map(|band| band.high),
        })
    }
}

fn is_very_wide(target: &PriceTarget) -> bool {
    target.dispersion > 0.60 || (target.low > 0.0 && target.high / target.low > 4.0)
}

fn is_log_scale(target: &PriceTarget) -> bool {
    target.low > 0.0 && target.high / target.low >= 3.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FanPoint {
    mean: f64,
    low: f64,
    high: f64,
}

/// Build the forward fan at `steps + 1` evenly spaced fractions of the horizon.
fn fan_points(target: &PriceTarget, steps: usize) -> Vec<FanPoint> {
    let current = target.current_price;
    let log_return = (1.0 + target.expected_return).ln();
    let v2 = target.sigma_annual.is_some() || target.version.starts_with("price-model-v2");
    let low_log = (target.low / current).ln();
    let high_log = (target.high / current).ln();
    (0..=steps)
        .map(|index| {
            let t = index as f64 / steps.max(1) as f64;
            let scale = t.sqrt();
            let mean = current * (log_return * scale).exp();
            if !v2 {
                // Older v1 scenarios did not store a log interval. Interpolate
                // their recorded bounds instead of inventing a cone.
                return FanPoint {
                    mean,
                    low: current + (target.low - current) * t,
                    high: current + (target.high - current) * t,
                };
            }
            FanPoint {
                mean,
                low: current * (low_log * scale).exp(),
                high: current * (high_log * scale).exp(),
            }
        })
        .collect()
}

fn draw(cr: &cairo::Context, width: f64, height: f64, data: Option<&ForecastData>) {
    let Some(data) = data else {
        return;
    };
    let target = &data.target;
    let margin_left = 48.0;
    let margin_right = 84.0;
    let margin_top = 16.0;
    let margin_bottom = 30.0;
    let plot_width = (width - margin_left - margin_right).max(1.0);
    let plot_height = (height - margin_top - margin_bottom).max(1.0);
    let horizon = target
        .horizon_trading_days
        .unwrap_or(target.horizon_days)
        .max(1) as f64;
    let forward_days = (horizon * 365.0 / 252.0).round().max(1.0) as i64;
    let end = data.as_of + Duration::days(forward_days);
    let start = data
        .history
        .first()
        .map(|point| point.at)
        .unwrap_or(data.as_of)
        .max(data.as_of - Duration::days(HISTORY_DAYS));
    let span = (end - start).num_seconds().max(1) as f64;

    let fan = fan_points(target, FAN_STEPS);
    let mut values = vec![target.current_price, target.low, target.high, target.target];
    if let Some(band) = data.fair_value {
        values.extend([band.low, band.base, band.high]);
    }
    values.extend(data.history.iter().map(|point| point.close));
    if let Some(analyst) = data.analyst.as_ref() {
        values.extend([analyst.low, analyst.high, analyst.mean]);
    }
    let (mut min, mut max) = values
        .into_iter()
        .filter(|value| value.is_finite() && *value > 0.0)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), value| {
            (min.min(value), max.max(value))
        });
    if !min.is_finite() || !max.is_finite() {
        return;
    }
    let log = min > 0.0 && max / min >= 3.0;
    if log {
        let padding = (max.ln() - min.ln()).abs() * 0.08;
        min = (min.ln() - padding).exp().max(0.01);
        max = (max.ln() + padding).exp();
    } else {
        let padding = (max - min).abs() * 0.08;
        min = (min - padding).max(0.01);
        max += padding;
    }
    let log_min = if log { min.ln() } else { min };
    let log_max = if log { max.ln() } else { max };
    let project_y = |value: f64| {
        let value = if log { value.max(0.01).ln() } else { value };
        margin_top + (1.0 - (value - log_min) / (log_max - log_min).max(1e-9)) * plot_height
    };
    let project_x = |at: DateTime<Utc>| {
        let offset = (at - start).num_seconds() as f64;
        margin_left + (offset / span).clamp(0.0, 1.0) * plot_width
    };

    let (r, g, b) = theme::rgb(Token::Border);
    cr.set_source_rgba(r, g, b, 0.28);
    cr.set_line_width(1.0);
    for index in 0..=4 {
        let fraction = index as f64 / 4.0;
        let y = margin_top + fraction * plot_height;
        cr.move_to(margin_left, y);
        cr.line_to(margin_left + plot_width, y);
        let _ = cr.stroke();
        let value = if log {
            (log_max - fraction * (log_max - log_min)).exp()
        } else {
            max - fraction * (max - min)
        };
        draw_text_right(
            cr,
            &format!("{value:.2}"),
            margin_left - 6.0,
            y + 3.0,
            Token::Muted,
            9.0,
        );
    }
    for index in 0..=3 {
        let fraction = index as f64 / 3.0;
        let x = margin_left + fraction * plot_width;
        cr.move_to(x, margin_top);
        cr.line_to(x, margin_top + plot_height);
        let _ = cr.stroke();
        let at = start + Duration::seconds((span * fraction) as i64);
        let label_x = if index == 0 {
            margin_left
        } else {
            (x - 16.0).min(width - margin_right - 44.0)
        };
        draw_text(
            cr,
            &at.format("%b %Y").to_string(),
            label_x,
            height - 10.0,
            Token::Muted,
            9.0,
        );
    }

    if data.history.len() > 1 {
        let (r, g, b) = theme::rgb(Token::Series1);
        cr.set_source_rgba(r, g, b, 0.95);
        cr.set_line_width(1.6);
        for (index, point) in data.history.iter().enumerate() {
            let x = project_x(point.at);
            let y = project_y(point.close);
            if index == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        let _ = cr.stroke();
    }

    let forecast_start = data.as_of;
    let fan_xy = fan
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let t = index as f64 / FAN_STEPS as f64;
            let at =
                forecast_start + Duration::seconds((forward_days as f64 * t * 86_400.0) as i64);
            (
                project_x(at),
                project_y(point.mean),
                project_y(point.low),
                project_y(point.high),
            )
        })
        .collect::<Vec<_>>();

    let (r, g, b) = theme::rgb(Token::Accent);
    cr.set_source_rgba(r, g, b, 0.16);
    cr.move_to(fan_xy[0].0, fan_xy[0].3);
    for (x, _, _, high) in &fan_xy {
        cr.line_to(*x, *high);
    }
    for (x, _, low, _) in fan_xy.iter().rev() {
        cr.line_to(*x, *low);
    }
    cr.close_path();
    let _ = cr.fill();

    // Median.
    cr.set_source_rgba(r, g, b, 0.95);
    cr.set_line_width(1.6);
    cr.set_dash(&[4.0, 4.0], 0.0);
    for (index, (x, mean, _, _)) in fan_xy.iter().enumerate() {
        if index == 0 {
            cr.move_to(*x, *mean);
        } else {
            cr.line_to(*x, *mean);
        }
    }
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);

    // Bounds.
    for (token, column) in [(Token::Down, 2_usize), (Token::Up, 3_usize)] {
        let (r, g, b) = theme::rgb(token);
        cr.set_source_rgba(r, g, b, 0.75);
        cr.set_line_width(1.0);
        for (index, row) in fan_xy.iter().enumerate() {
            let y = if column == 2 { row.2 } else { row.3 };
            if index == 0 {
                cr.move_to(row.0, y);
            } else {
                cr.line_to(row.0, y);
            }
        }
        let _ = cr.stroke();
    }

    if let Some(band) = data.fair_value {
        let (r, g, b) = theme::rgb(Token::Series2);
        cr.set_source_rgba(r, g, b, 0.10);
        let top = project_y(band.high);
        let bottom = project_y(band.low);
        cr.rectangle(
            margin_left,
            top.min(bottom),
            plot_width,
            (bottom - top).abs().max(1.0),
        );
        let _ = cr.fill();
        cr.set_source_rgba(r, g, b, 0.85);
        cr.set_line_width(1.2);
        cr.set_dash(&[6.0, 4.0], 0.0);
        cr.move_to(margin_left, project_y(band.base));
        cr.line_to(margin_left + plot_width, project_y(band.base));
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
    }

    if let Some(analyst) = data.analyst.as_ref() {
        let (r, g, b) = theme::rgb(Token::Muted);
        cr.set_source_rgba(r, g, b, 0.8);
        cr.set_line_width(1.0);
        cr.set_dash(&[3.0, 3.0], 0.0);
        for value in [analyst.low, analyst.mean, analyst.high] {
            cr.move_to(project_x(forecast_start), project_y(target.current_price));
            cr.line_to(project_x(end), project_y(value));
            let _ = cr.stroke();
        }
        cr.set_dash(&[], 0.0);
    }

    let (r, g, b) = theme::rgb(Token::Muted);
    cr.set_source_rgba(r, g, b, 0.55);
    cr.set_line_width(1.0);
    cr.set_dash(&[4.0, 4.0], 0.0);
    let current_x = project_x(forecast_start);
    cr.move_to(current_x, margin_top);
    cr.line_to(current_x, margin_top + plot_height);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);

    let mut labels = vec![
        (target.high, Token::Up, "High"),
        (target.target, Token::Text, "Target"),
        (target.low, Token::Down, "Low"),
    ];
    if let Some(band) = data.fair_value {
        labels.push((band.base, Token::Series2, "Fair value"));
    }
    labels.sort_by(|left, right| project_y(left.0).total_cmp(&project_y(right.0)));
    let mut last_y = margin_top + 4.0;
    for (value, token, label) in labels {
        let y = project_y(value)
            .max(last_y)
            .min(margin_top + plot_height - 2.0);
        let (r, g, b) = theme::rgb(token);
        cr.set_source_rgba(r, g, b, 0.18);
        cr.rectangle(
            margin_left + plot_width + 2.0,
            y - 8.0,
            margin_right - 4.0,
            14.0,
        );
        let _ = cr.fill();
        draw_text(
            cr,
            &format!("{label} {value:.2}"),
            margin_left + plot_width + 5.0,
            y + 2.5,
            token,
            9.0,
        );
        last_y = y + 15.0;
    }

    let history_label = match (data.history.first(), data.history.last()) {
        (Some(first), Some(last)) => {
            let days = (last.at - first.at).num_days();
            if days >= 600 {
                "PAST 2Y"
            } else if days >= 300 {
                "PAST 1Y"
            } else {
                "PAST"
            }
        }
        _ => "FORECAST",
    };
    draw_text(
        cr,
        history_label,
        margin_left + 4.0,
        margin_top + 10.0,
        Token::Muted,
        9.0,
    );
    let forecast_label = forecast_label(target.horizon_trading_days.unwrap_or(target.horizon_days));
    draw_text(
        cr,
        &forecast_label,
        margin_left + plot_width - 72.0,
        margin_top + 10.0,
        Token::Muted,
        9.0,
    );
}

fn forecast_label(trading_days: u32) -> String {
    match trading_days {
        5 => "1W FORECAST".to_string(),
        21 => "1M FORECAST".to_string(),
        63 => "3M FORECAST".to_string(),
        126 => "6M FORECAST".to_string(),
        252 => "1Y FORECAST".to_string(),
        days => format!("{days}D FORECAST"),
    }
}

fn draw_text_right(cr: &cairo::Context, text: &str, x: f64, y: f64, token: Token, size: f64) {
    cr.set_font_size(size);
    let width = cr
        .text_extents(text)
        .map(|extents| extents.width())
        .unwrap_or(0.0);
    draw_text(cr, text, x - width, y, token, size);
}

fn draw_text(cr: &cairo::Context, text: &str, x: f64, y: f64, token: Token, size: f64) {
    let (r, g, b) = theme::rgb(token);
    cr.set_source_rgba(r, g, b, 0.92);
    cr.set_font_size(size);
    cr.move_to(x, y);
    let _ = cr.show_text(text);
}

#[cfg(test)]
mod tests {
    use super::{fan_points, forecast_label, is_log_scale, is_very_wide};
    use alpa_research::PriceTarget;

    fn target() -> PriceTarget {
        PriceTarget {
            version: "price-model-v2".to_string(),
            current_price: 100.0,
            as_of: None,
            target: 102.0,
            low: 83.5105,
            high: 124.5831,
            horizon_days: 365,
            horizon_trading_days: Some(252),
            expected_return: 0.02,
            dispersion: 0.2,
            confidence: 1.0,
            composite_z: Some(0.4),
            sigma_annual: Some(0.2),
            sigma_horizon: Some(0.2),
            ic_effective: Some(0.04),
            n_eff: Some(2.2),
            method: String::new(),
            inputs: Vec::new(),
            assumptions: Vec::new(),
            warnings: Vec::new(),
        }
    }

    #[test]
    fn fan_starts_at_current_and_ends_at_the_stored_bounds() {
        let points = fan_points(&target(), 10);
        assert!((points[0].mean - 100.0).abs() < 1e-9);
        assert!((points[0].low - 100.0).abs() < 1e-9);
        assert!((points[10].mean - 102.0).abs() < 1e-9);
        assert!((points[10].low - 83.5105).abs() < 0.01);
        assert!((points[10].high - 124.5831).abs() < 0.01);
    }

    #[test]
    fn forecast_labels_match_the_horizon() {
        assert_eq!(forecast_label(21), "1M FORECAST");
        assert_eq!(forecast_label(63), "3M FORECAST");
        assert_eq!(forecast_label(252), "1Y FORECAST");
        assert_eq!(forecast_label(90), "90D FORECAST");
    }

    #[test]
    fn wide_and_log_flags_follow_the_interval() {
        let mut target = target();
        assert!(!is_very_wide(&target));
        assert!(!is_log_scale(&target));
        target.high = 401.0;
        assert!(is_very_wide(&target));
        assert!(is_log_scale(&target));
    }
}
