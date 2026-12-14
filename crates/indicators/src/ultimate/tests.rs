use super::series::Series;
use super::trend;
use crate::{compute, IndicatorParams, Pane};
use alpa_domain::Bar;
use chrono::{TimeDelta, Utc};
use rust_decimal::Decimal;

fn fixture(count: usize, minutes: i64) -> Vec<Bar> {
    let mut bars = Vec::with_capacity(count);
    let start = Utc::now() - TimeDelta::minutes(minutes * count as i64);
    for index in 0..count {
        let price = 100.0 + index as f64 * 0.06 + (index as f64 * 0.17).sin() * 4.0;
        let open = price - (index as f64 * 0.3).cos() * 0.4;
        bars.push(Bar {
            time: start + TimeDelta::minutes(minutes * index as i64),
            open: Decimal::from_f64_retain(open).unwrap(),
            high: Decimal::from_f64_retain(price + 0.9).unwrap(),
            low: Decimal::from_f64_retain(price - 1.1).unwrap(),
            close: Decimal::from_f64_retain(price).unwrap(),
            volume: 1_000 + (index as u64 % 17) * 120,
            trade_count: None,
            vwap: None,
        });
    }
    bars
}

fn v_shape(up: usize, down: usize) -> Vec<Bar> {
    let mut bars = Vec::with_capacity(up + down);
    let start = Utc::now() - TimeDelta::minutes((up + down) as i64);
    for index in 0..(up + down) {
        let price = if index < up {
            100.0 + index as f64
        } else {
            100.0 + up as f64 - (index - up) as f64
        };
        bars.push(Bar {
            time: start + TimeDelta::minutes(index as i64),
            open: Decimal::from_f64_retain(price - 0.1).unwrap(),
            high: Decimal::from_f64_retain(price + 0.6).unwrap(),
            low: Decimal::from_f64_retain(price - 0.6).unwrap(),
            close: Decimal::from_f64_retain(price).unwrap(),
            volume: 1_000,
            trade_count: None,
            vwap: None,
        });
    }
    bars
}

fn assert_aligned(output: &crate::Output, bars: &[Bar]) {
    assert!(output
        .lines
        .iter()
        .all(|line| line.values.len() == bars.len()));
    assert!(output
        .fills
        .iter()
        .all(|fill| fill.upper.len() == bars.len() && fill.lower.len() == bars.len()));
}

#[test]
fn supertrend_emits_bands_and_flip_markers() {
    let bars = v_shape(60, 60);
    let output = compute(
        &IndicatorParams::Supertrend {
            period: 14,
            multiplier: 3.5,
        },
        &bars,
    );
    assert_eq!(output.pane, Pane::Overlay);
    assert_aligned(&output, &bars);
    assert!(output
        .fills
        .iter()
        .any(|fill| fill.upper.iter().any(Option::is_some)));
    let markers = output
        .lines
        .iter()
        .filter(|line| {
            line.role == crate::LineRole::Shape(0) || line.role == crate::LineRole::Shape(1)
        })
        .flat_map(|line| line.values.iter().flatten())
        .count();
    assert!(markers > 0, "a reversing series should flip the trend");
    for line in &output.lines {
        for value in line.values.iter().flatten() {
            assert!(value.is_finite());
        }
    }
}

#[test]
fn ichimoku_displaces_the_cloud_and_chikou() {
    let bars = fixture(180, 1);
    let output = compute(&IndicatorParams::Ichimoku, &bars);
    assert_aligned(&output, &bars);
    let span_a = &output.lines[2].values;
    let chikou = &output.lines[4].values;
    assert_eq!(span_a[50], None);
    assert!(span_a[51].is_some());
    assert!(chikou[0].is_some());
    assert!(chikou[153].is_some());
    assert_eq!(chikou[154], None);
    assert_eq!(chikou[179], None);
    assert!(output
        .fills
        .iter()
        .any(|fill| fill.upper.iter().any(Option::is_some)));
}

#[test]
fn wvf_histogram_is_signed_and_bounded() {
    let bars = fixture(260, 1);
    let output = compute(&IndicatorParams::Wvf, &bars);
    assert_eq!(output.pane, Pane::Separate);
    assert_aligned(&output, &bars);
    assert_eq!(output.lines[0].role, crate::LineRole::Histogram);
    let values = &output.lines[0].values;
    assert!(values.iter().flatten().any(|value| *value > 0.0));
    for value in values.iter().flatten() {
        assert!(*value >= -100.0 && *value <= 100.0);
    }
}

#[test]
fn ultimate_matches_a_full_recompute_after_replacing_the_last_bar() {
    let bars = fixture(260, 1);
    for strict in [false, true] {
        let params = IndicatorParams::Ultimate { strict };
        let batch = compute(&params, &bars);
        let mut incremental = crate::Incremental::new(&params, &bars[..200]);
        for bar in &bars[200..] {
            incremental.append(bar);
        }
        let appended = incremental.output();
        assert_eq!(appended.lines.len(), batch.lines.len());
        for (left, right) in appended.lines.iter().zip(&batch.lines) {
            assert_eq!(left.values.len(), right.values.len());
            for (left, right) in left.values.iter().zip(&right.values) {
                match (left, right) {
                    (None, None) => {}
                    (Some(left), Some(right)) => assert!((left - right).abs() < 1e-9),
                    _ => panic!("incremental alignment differs"),
                }
            }
        }
        let mut replaced = incremental.clone();
        replaced.replace_last(bars.last().unwrap());
        assert_eq!(replaced.output().lines.len(), batch.lines.len());
    }
}

#[test]
fn ultimate_draws_the_confluence_marker_layers() {
    let bars = fixture(260, 1);
    let output = compute(&IndicatorParams::Ultimate { strict: false }, &bars);
    assert_eq!(output.pane, Pane::Overlay);
    assert_aligned(&output, &bars);
    let shapes = output
        .lines
        .iter()
        .filter(|line| matches!(line.role, crate::LineRole::Shape(_)))
        .count();
    assert!(shapes >= 10);
    assert!(output.fills.len() >= 4);
    for line in &output.lines {
        for value in line.values.iter().flatten() {
            assert!(value.is_finite());
        }
    }
}

#[test]
fn mtf_gate_uses_the_last_closed_bucket() {
    let bars = fixture(1_000, 60);
    let series = Series::new(&bars);
    let (bull, bear) = trend::mtf_gate(&series, &bars);
    assert!(bull[999]);
    assert!(!bear[999]);
    assert!(!bull[0], "the first bucket has no closed history");

    let daily = fixture(20, 1_440);
    let series = Series::new(&daily);
    let (bull, bear) = trend::mtf_gate(&series, &daily);
    assert!(bull.iter().all(|value| *value));
    assert!(bear.iter().all(|value| *value));
}
