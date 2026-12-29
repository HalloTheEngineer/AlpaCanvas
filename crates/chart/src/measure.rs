//! Pure arithmetic for the chart measure tool.
//!
//! The desktop shell owns the pointer interaction and rendering. Keeping the
//! delta, percentage, bar count, and duration here makes the labels testable
//! without a display.

use chrono::{DateTime, Duration, Utc};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasurePoint {
    pub time: DateTime<Utc>,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasureSummary {
    pub delta: f64,
    pub fraction: Option<f64>,
    pub bars: usize,
    pub duration: Duration,
    pub up: bool,
}

pub fn summarize(start: MeasurePoint, end: MeasurePoint, bars: usize) -> MeasureSummary {
    let delta = end.value - start.value;
    let fraction = (start.value != 0.0).then_some(end.value / start.value - 1.0);
    MeasureSummary {
        delta,
        fraction,
        bars: bars.max(1),
        duration: end.time - start.time,
        up: delta >= 0.0,
    }
}

/// Format a wall-clock duration compactly, e.g. `2d 4h`, `1h 05m`, `12m`.
pub fn format_duration(duration: Duration) -> String {
    let seconds = duration.num_seconds().unsigned_abs();
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        if hours > 0 {
            format!("{days}d {hours}h")
        } else {
            format!("{days}d")
        }
    } else if hours > 0 {
        if minutes > 0 {
            format!("{hours}h {minutes:02}m")
        } else {
            format!("{hours}h")
        }
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(seconds: i64, value: f64) -> MeasurePoint {
        MeasurePoint {
            time: DateTime::from_timestamp(seconds, 0).unwrap(),
            value,
        }
    }

    #[test]
    fn summarizes_a_positive_move() {
        let summary = summarize(point(0, 100.0), point(3_600, 101.5), 12);
        assert!((summary.delta - 1.5).abs() < 1e-9);
        assert!((summary.fraction.unwrap() - 0.015).abs() < 1e-9);
        assert_eq!(summary.bars, 12);
        assert!(summary.up);
        assert_eq!(summary.duration.num_seconds(), 3_600);
    }

    #[test]
    fn summarizes_a_negative_move_and_zero_start() {
        let summary = summarize(point(0, 100.0), point(60, 95.0), 1);
        assert!((summary.delta + 5.0).abs() < 1e-9);
        assert!(summary.fraction.unwrap() < 0.0);
        assert!(!summary.up);

        let zero = summarize(point(0, 0.0), point(60, 10.0), 1);
        assert!(zero.fraction.is_none());
        assert!(zero.up);
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(Duration::seconds(5)), "5s");
        assert_eq!(format_duration(Duration::minutes(12)), "12m");
        assert_eq!(format_duration(Duration::minutes(65)), "1h 05m");
        assert_eq!(format_duration(Duration::hours(3)), "3h");
        assert_eq!(format_duration(Duration::hours(28)), "1d 4h");
        assert_eq!(format_duration(Duration::days(-2)), "2d");
    }

    #[test]
    fn bar_count_is_at_least_one() {
        assert_eq!(summarize(point(0, 1.0), point(1, 2.0), 0).bars, 1);
    }
}
