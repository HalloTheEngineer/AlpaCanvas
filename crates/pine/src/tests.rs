use super::*;
use alpa_domain::Bar;
use alpa_indicators::{IndicatorConfig, IndicatorKind, IndicatorParams, LineRole, Pane};
use chrono::{DateTime, Utc};
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;

fn bar(index: i64, close: f64) -> Bar {
    let time = DateTime::<Utc>::from_timestamp(1_700_000_000 + index * 60, 0).unwrap();
    let close = Decimal::from_f64(close).unwrap();
    let one = Decimal::from(1);
    Bar {
        time,
        open: close,
        high: close + one,
        low: close - one,
        close,
        volume: 100,
        trade_count: None,
        vwap: None,
    }
}

fn bars(closes: &[f64]) -> Vec<Bar> {
    closes
        .iter()
        .enumerate()
        .map(|(index, close)| bar(index as i64, *close))
        .collect()
}

fn run(source: &str, closes: &[f64]) -> Output {
    let bars = bars(closes);
    let program = compile(source).unwrap_or_else(|error| panic!("{error}"));
    evaluate(&program, &bars).unwrap_or_else(|error| panic!("{error}"))
}

fn values(output: &Output, index: usize) -> Vec<Option<f64>> {
    output.lines[index].values.clone()
}

fn assert_values(actual: &[Option<f64>], expected: &[Option<f64>]) {
    assert_eq!(actual.len(), expected.len(), "length");
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        match (actual, expected) {
            (Some(actual), Some(expected)) => assert!(
                (actual - expected).abs() < 1e-9,
                "value {index}: {actual} != {expected}"
            ),
            (None, None) => {}
            _ => panic!("value {index}: {actual:?} != {expected:?}"),
        }
    }
}

#[test]
fn metadata_and_plot_count() {
    let program = compile("indicator(\"Hello\", overlay=false)\nplot(close)").unwrap();
    assert_eq!(program.meta.title.as_deref(), Some("Hello"));
    assert!(!program.meta.overlay);
    assert_eq!(program.plot_count(), 1);
    let program = compile("plot(close)").unwrap();
    assert_eq!(program.meta.title, None);
    assert!(program.meta.overlay);
}

#[test]
fn sma_and_ta_alias() {
    let output = run("plot(sma(close, 3))", &[1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_values(
        &values(&output, 0),
        &[None, None, Some(2.0), Some(3.0), Some(4.0)],
    );
    let output = run("plot(ta.sma(close, 2))", &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[None, Some(1.5), Some(2.5)]);
}

#[test]
fn ema_and_rma_seed_with_sma() {
    let output = run("plot(ema(close, 2))", &[1.0, 2.0, 3.0, 4.0]);
    assert_values(
        &values(&output, 0),
        &[None, Some(1.5), Some(2.5), Some(3.5)],
    );
    let output = run("plot(rma(close, 2))", &[1.0, 2.0, 3.0, 4.0]);
    assert_values(
        &values(&output, 0),
        &[None, Some(1.5), Some(2.25), Some(3.125)],
    );
}

#[test]
fn rsi_and_atr() {
    let output = run("plot(rsi(close, 3))", &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    assert_values(
        &values(&output, 0),
        &[None, None, None, Some(100.0), Some(100.0), Some(100.0)],
    );
    let output = run("plot(atr(3))", &[1.0, 2.0, 3.0, 4.0]);
    assert_values(&values(&output, 0), &[None, None, None, Some(2.0)]);
}

#[test]
fn highest_lowest_change_and_cross() {
    let output = run(
        "plot(highest(close, 3))\nplot(lowest(close, 3))\nplot(change(close))\nplot(crossover(close, 2.5))",
        &[1.0, 2.0, 3.0, 2.0, 1.0],
    );
    assert_values(
        &values(&output, 0),
        &[None, None, Some(3.0), Some(3.0), Some(3.0)],
    );
    assert_values(
        &values(&output, 1),
        &[None, None, Some(1.0), Some(2.0), Some(1.0)],
    );
    assert_values(
        &values(&output, 2),
        &[None, Some(1.0), Some(1.0), Some(-1.0), Some(-1.0)],
    );
    assert_values(
        &values(&output, 3),
        &[None, Some(0.0), Some(1.0), Some(0.0), Some(0.0)],
    );
}

#[test]
fn history_shifts_and_pads_with_na() {
    let output = run("plot(close[1])", &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[None, Some(1.0), Some(2.0)]);
}

#[test]
fn ternary_without_recursion() {
    let output = run("plot(close > 2 ? 1 : 0)", &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(0.0), Some(0.0), Some(1.0)]);
    let output = run("plot(not (close > 2))", &[1.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(1.0), Some(0.0)]);
}

#[test]
fn nz_and_na() {
    let output = run("plot(nz(close[1], 99))", &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(99.0), Some(1.0), Some(2.0)]);
    let output = run("plot(na(close[1]))", &[1.0, 2.0]);
    assert_values(&values(&output, 0), &[Some(1.0), Some(0.0)]);
}

#[test]
fn multiple_plots_get_distinct_roles() {
    let output = run("plot(close)\nplot(sma(close, 2))", &[1.0, 2.0, 3.0]);
    assert_eq!(output.lines.len(), 2);
    assert_eq!(output.lines[0].role, LineRole::Plot(0));
    assert_eq!(output.lines[1].role, LineRole::Plot(1));
    assert_eq!(output.pane, Pane::Overlay);
}

#[test]
fn overlay_false_uses_a_separate_pane() {
    let output = run(
        "indicator(\"Osc\", overlay=false)\nplot(rsi(close, 2))",
        &[1.0, 2.0, 3.0],
    );
    assert_eq!(output.pane, Pane::Separate);
}

#[test]
fn compile_errors_are_specific() {
    let error = compile("for i = 0 to 10\nplot(close)").unwrap_err();
    assert!(error.message.contains("not supported"), "{error}");
    let error =
        compile("plot(close)\nplot(close)\nplot(close)\nplot(close)\nplot(close)").unwrap_err();
    assert!(error.message.contains("at most"), "{error}");
    let error = compile("").unwrap_err();
    assert!(error.message.contains("empty"), "{error}");
    let error = compile(&"plot(close)\n".repeat(1000)).unwrap_err();
    assert!(error.message.contains("larger"), "{error}");
}

#[test]
fn evaluation_errors_are_specific() {
    let bars = bars(&[1.0, 2.0, 3.0]);
    let program = compile("plot(nope)").unwrap();
    let error = evaluate(&program, &bars).unwrap_err();
    assert!(error.message.contains("unknown identifier"), "{error}");

    let program = compile("plot(unknown(close))").unwrap();
    let error = evaluate(&program, &bars).unwrap_err();
    assert!(error.message.contains("unknown function"), "{error}");

    let program = compile("plot(sma(close, close))").unwrap();
    let error = evaluate(&program, &bars).unwrap_err();
    assert!(error.message.contains("constant"), "{error}");

    let program = compile("plot(\"oops\")").unwrap();
    let error = evaluate(&program, &bars).unwrap_err();
    assert!(error.message.contains("strings"), "{error}");
}

#[test]
fn sanitize_drops_bad_scripts_and_syncs_metadata() {
    let mut indicators = vec![
        script_config("indicator(\"Good\", overlay=false)\nplot(close)"),
        script_config("indicator(\"Bad\"\nplot(close)"),
        native_config(),
    ];
    let warnings = sanitize(&mut indicators);
    assert_eq!(warnings.len(), 1);
    assert_eq!(indicators.len(), 2);
    let IndicatorParams::Script { overlay, .. } = indicators[0].params else {
        panic!("expected script");
    };
    assert!(!overlay);
    assert_eq!(indicators[0].label.as_deref(), Some("Good"));
    assert_eq!(indicators[1].params.kind(), IndicatorKind::Sma);
}

fn script_config(source: &str) -> IndicatorConfig {
    IndicatorConfig {
        id: String::new(),
        params: IndicatorParams::Script {
            source: source.to_string(),
            overlay: true,
        },
        label: None,
        color: None,
        width: 1.5,
        visible: true,
    }
}

fn native_config() -> IndicatorConfig {
    IndicatorConfig {
        id: String::new(),
        params: IndicatorParams::Sma { period: 20 },
        label: None,
        color: None,
        width: 1.5,
        visible: true,
    }
}
