use super::*;
use alpa_domain::Bar;
use alpa_indicators::{
    HLineStyle, IndicatorConfig, IndicatorKind, IndicatorParams, LineRole, LineStyle,
    MarkerLocation, Pane, PlotColor, PlotStyle, ScriptInputValue, ShapeStyle,
};
use chrono::{DateTime, Utc};
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use std::collections::BTreeMap;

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
    let program = compile("plot(close)\nhline(1)\nfill(close, close)").unwrap();
    assert_eq!(program.plot_count(), 1);
    assert_eq!(program.drawing_count(), 3);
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
fn plot_styles_parse_and_evaluate() {
    let output = run(
        "indicator(\"Styled\")\n\
         plot(close, title=\"Close\", color=color.green, width=2, style=plot.style_stepline)\n\
         plot(sma(close, 2), color=color.red, style=plot.style_histogram)",
        &[1.0, 2.0, 3.0],
    );
    assert_eq!(output.lines[0].role, LineRole::Plot(0));
    assert_eq!(output.lines[0].style, LineStyle::Plot(PlotStyle::StepLine));
    assert_eq!(output.lines[0].color, PlotColor::Green);
    assert_eq!(output.lines[0].width, Some(2.0));
    assert_eq!(output.lines[1].role, LineRole::Plot(1));
    assert_eq!(output.lines[1].style, LineStyle::Plot(PlotStyle::Histogram));
    assert_eq!(output.lines[1].color, PlotColor::Red);
    assert_eq!(output.lines[1].width, None);
}

#[test]
fn plotshape_marks_conditions() {
    let output = run(
        "indicator(\"Signals\")\n\
         plot(close)\n\
         plotshape(close > 1.5, title=\"Up\", style=shape.triangleup, location=location.belowbar, color=color.green)",
        &[1.0, 2.0, 3.0],
    );
    let shapes = output
        .lines
        .iter()
        .find(|line| line.role == LineRole::Shape(0))
        .expect("shape line");
    assert_eq!(shapes.style, LineStyle::Shape(ShapeStyle::TriangleUp));
    assert_eq!(shapes.location, MarkerLocation::BelowBar);
    assert_eq!(shapes.color, PlotColor::Green);
    assert_values(&shapes.values, &[Some(0.0), Some(1.0), Some(1.0)]);
}

#[test]
fn plotshape_marks_periodic_conditions() {
    let closes = vec![1.0; 40];
    let output = run(
        "indicator(\"Signals\")\nplot(close)\nplotshape(bar_index % 30 == 0)",
        &closes,
    );
    let shapes = output
        .lines
        .iter()
        .find(|line| line.role == LineRole::Shape(0))
        .expect("shape line");
    assert_eq!(shapes.values[0], Some(1.0));
    assert_eq!(shapes.values[1], Some(0.0));
    assert_eq!(shapes.values[30], Some(1.0));
}

#[test]
fn plotshape_can_be_the_only_drawing() {
    let output = run("plotshape(close > 1.5)", &[1.0, 2.0, 3.0]);
    assert_eq!(output.lines.len(), 1);
    assert_eq!(output.lines[0].role, LineRole::Shape(0));
    assert_eq!(output.lines[0].style, LineStyle::Shape(ShapeStyle::Circle));
    assert_eq!(output.lines[0].location, MarkerLocation::AboveBar);
}

#[test]
fn hline_draws_constant_levels() {
    let output = run(
        "indicator(\"Levels\")\n\
         plot(close)\n\
         hline(70, title=\"Over\", color=color.red, style=hline.style_dashed, width=2)\n\
         hline(-5)",
        &[1.0, 2.0, 3.0],
    );
    let over = output
        .lines
        .iter()
        .find(|line| line.role == LineRole::Level(0))
        .expect("first level");
    assert_eq!(over.style, LineStyle::Level(HLineStyle::Dashed));
    assert_eq!(over.color, PlotColor::Red);
    assert_eq!(over.width, Some(2.0));
    assert_values(&over.values, &[Some(70.0), Some(70.0), Some(70.0)]);
    let floor = output
        .lines
        .iter()
        .find(|line| line.role == LineRole::Level(1))
        .expect("second level");
    assert_eq!(floor.style, LineStyle::Level(HLineStyle::Solid));
    assert_eq!(floor.color, PlotColor::Theme);
    assert_values(&floor.values, &[Some(-5.0), Some(-5.0), Some(-5.0)]);

    let output = run("hline(5)", &[1.0, 2.0]);
    assert_eq!(output.lines.len(), 1);
    assert_eq!(output.lines[0].role, LineRole::Level(0));
}

#[test]
fn fill_bands_two_series() {
    let output = run(
        "indicator(\"Band\")\nplot(close)\nfill(close + 1, close - 1, color=color.blue)",
        &[1.0, 2.0, 3.0],
    );
    assert_eq!(output.fills.len(), 1);
    assert_eq!(output.fills[0].color, PlotColor::Blue);
    assert_values(&output.fills[0].upper, &[Some(2.0), Some(3.0), Some(4.0)]);
    assert_values(&output.fills[0].lower, &[Some(0.0), Some(1.0), Some(2.0)]);
}

#[test]
fn fill_can_be_the_only_drawing() {
    let output = run("fill(close + 1, close - 1)", &[1.0, 2.0]);
    assert!(output.lines.is_empty());
    assert_eq!(output.fills.len(), 1);
    assert_eq!(output.fills[0].color, PlotColor::Theme);
}

#[test]
fn offset_shifts_plots_and_markers() {
    let output = run(
        "plot(close, offset=1)\nplotshape(close > 1.5, offset=-1)",
        &[1.0, 2.0, 3.0, 4.0],
    );
    assert_values(
        &values(&output, 0),
        &[None, Some(1.0), Some(2.0), Some(3.0)],
    );
    let shapes = output
        .lines
        .iter()
        .find(|line| line.role == LineRole::Shape(0))
        .expect("shape line");
    assert_values(&shapes.values, &[Some(1.0), Some(1.0), Some(1.0), None]);
}

#[test]
fn stdev_barssince_valuewhen_and_direction() {
    let output = run("plot(stdev(close, 3))", &[1.0, 2.0, 3.0, 4.0, 5.0]);
    let deviation = (2.0f64 / 3.0).sqrt();
    assert_values(
        &values(&output, 0),
        &[
            None,
            None,
            Some(deviation),
            Some(deviation),
            Some(deviation),
        ],
    );

    let output = run("plot(barssince(close > 2))", &[1.0, 2.0, 3.0, 4.0, 2.0]);
    assert_values(
        &values(&output, 0),
        &[None, None, Some(0.0), Some(0.0), Some(1.0)],
    );

    let output = run(
        "plot(valuewhen(close > 2, close))",
        &[1.0, 2.0, 3.0, 4.0, 2.0],
    );
    assert_values(
        &values(&output, 0),
        &[None, None, Some(3.0), Some(4.0), Some(4.0)],
    );
    let output = run(
        "plot(ta.valuewhen(close > 2, close, occurrence=1))",
        &[1.0, 2.0, 3.0, 4.0, 2.0],
    );
    assert_values(
        &values(&output, 0),
        &[None, None, None, Some(3.0), Some(3.0)],
    );

    let output = run("plot(rising(close, 2))", &[3.0, 2.0, 1.0, 2.0]);
    assert_values(
        &values(&output, 0),
        &[Some(0.0), Some(0.0), Some(0.0), Some(0.0)],
    );
    let output = run("plot(falling(close, 2))", &[3.0, 2.0, 1.0, 2.0]);
    assert_values(
        &values(&output, 0),
        &[Some(0.0), Some(0.0), Some(1.0), Some(0.0)],
    );
}

#[test]
fn hline_fill_and_offset_errors_are_specific() {
    for (source, expected) in [
        ("hline(close)\nplot(close)", "constant number"),
        ("hline(70, style=plot.style_line)", "hline style"),
        ("hline(70, width=9)", "between 0.5 and 4.0"),
        ("fill(close)", "lower series"),
        (
            "fill(close, close, color=close)",
            "color must be a constant",
        ),
        ("plot(close, offset=1.5)", "whole number"),
        ("plot(close, offset=501)", "between -500 and 500"),
        ("plotshape(close, offset=nope)", "whole number"),
    ] {
        let error = compile(source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{source}: {error} (expected {expected})"
        );
    }
    let error =
        compile("plot(close)\nplot(close)\nplot(close)\nhline(1)\nfill(close, close)").unwrap_err();
    assert!(error.message.contains("at most"), "{error}");
}

#[test]
fn plot_and_plotshape_errors_are_specific() {
    for (source, expected) in [
        ("plot(close, color=close)", "color must be a constant"),
        ("plot(close, color=color.pink)", "unsupported plot color"),
        (
            "plot(close, style=plot.style_area)",
            "unsupported plot style",
        ),
        ("plot(close, width=9)", "between 0.5 and 4.0"),
        (
            "plotshape(close, location=location.sideways)",
            "unsupported plotshape location",
        ),
        (
            "indicator(\"Osc\", overlay=false)\nplotshape(close)",
            "overlay=true",
        ),
    ] {
        let error = compile(source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{source}: {error} (expected {expected})"
        );
    }
    let error =
        compile("plot(close)\nplot(close)\nplot(close)\nplotshape(close)\nplotshape(close)")
            .unwrap_err();
    assert!(error.message.contains("at most"), "{error}");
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

#[test]
fn inputs_parse_metadata() {
    let program = compile(
        "indicator(\"Inputs\", overlay=false)\n\
length = input.int(20, title=\"Length\", minval=2, maxval=500, step=1)\n\
mult = input.float(2.5, \"Mult\", minval=0.1, maxval=10.0, step=0.1)\n\
enabled = input.bool(true, title=\"Enabled\")\n\
src = input.source(close, title=\"Source\")\n\
plot(sma(src, length) * mult * (enabled ? 1 : 0))",
    )
    .unwrap();
    assert_eq!(program.inputs.len(), 4);
    assert_eq!(program.inputs[0].name, "length");
    assert_eq!(program.inputs[0].kind, InputKind::Int);
    assert_eq!(program.inputs[0].title, "Length");
    assert_eq!(program.inputs[0].default, ScriptInputValue::Int(20));
    assert_eq!(program.inputs[0].min, Some(2.0));
    assert_eq!(program.inputs[0].max, Some(500.0));
    assert_eq!(program.inputs[0].step, Some(1.0));
    assert_eq!(program.inputs[1].kind, InputKind::Float);
    assert_eq!(program.inputs[1].default, ScriptInputValue::Float(2.5));
    assert_eq!(program.inputs[1].title, "Mult");
    assert_eq!(program.inputs[2].default, ScriptInputValue::Bool(true));
    assert_eq!(
        program.inputs[3].default,
        ScriptInputValue::Source("close".into())
    );
}

#[test]
fn input_overrides_drive_evaluation() {
    let input_bars = bars(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    let program =
        compile("indicator(\"SMA\")\nlength = input.int(3)\nplot(sma(close, length))").unwrap();
    let output = evaluate(&program, &input_bars).unwrap();
    assert_values(
        &values(&output, 0),
        &[None, None, Some(2.0), Some(3.0), Some(4.0)],
    );
    let inputs = BTreeMap::from([("length".to_string(), ScriptInputValue::Int(2))]);
    let output = evaluate_with_inputs(&program, &input_bars, &inputs).unwrap();
    assert_values(
        &values(&output, 0),
        &[None, Some(1.5), Some(2.5), Some(3.5), Some(4.5)],
    );

    let source_bars = bars(&[1.0, 2.0, 3.0]);
    let program =
        compile("indicator(\"Source\")\nsrc = input.source(close)\nshow = input.bool(true)\nplot(show ? src : 0)")
            .unwrap();
    let inputs = BTreeMap::from([
        ("src".to_string(), ScriptInputValue::Source("volume".into())),
        ("show".to_string(), ScriptInputValue::Bool(true)),
    ]);
    let output = evaluate_with_inputs(&program, &source_bars, &inputs).unwrap();
    assert_values(
        &values(&output, 0),
        &[Some(100.0), Some(100.0), Some(100.0)],
    );
    let inputs = BTreeMap::from([
        ("src".to_string(), ScriptInputValue::Source("volume".into())),
        ("show".to_string(), ScriptInputValue::Bool(false)),
    ]);
    let output = evaluate_with_inputs(&program, &source_bars, &inputs).unwrap();
    assert_values(&values(&output, 0), &[Some(0.0), Some(0.0), Some(0.0)]);
}

#[test]
fn invalid_input_values_fall_back_to_defaults() {
    let bars = bars(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    let program = compile(
        "indicator(\"SMA\")\nlength = input.int(3, minval=2, maxval=5)\nplot(sma(close, length))",
    )
    .unwrap();
    let inputs = BTreeMap::from([("length".to_string(), ScriptInputValue::Float(3.5))]);
    let output = evaluate_with_inputs(&program, &bars, &inputs).unwrap();
    assert_values(
        &values(&output, 0),
        &[None, None, Some(2.0), Some(3.0), Some(4.0)],
    );
}

#[test]
fn input_errors_are_specific() {
    let error = compile("x = input.int(2.5)\nplot(close)").unwrap_err();
    assert!(error.message.contains("whole number"), "{error}");
    let error = compile("x = input.int(2, minval=5)\nplot(close)").unwrap_err();
    assert!(error.message.contains("outside"), "{error}");
    let error = compile("x = input.int(2, minval=5, maxval=1)\nplot(close)").unwrap_err();
    assert!(error.message.contains("greater"), "{error}");
    let error = compile("x = input.source(bar_index)\nplot(close)").unwrap_err();
    assert!(error.message.contains("input.source"), "{error}");
    let error = compile("x = input.bool(true, step=1)\nplot(close)").unwrap_err();
    assert!(error.message.contains("does not support"), "{error}");
    let error = compile("x = input.int()\nplot(close)").unwrap_err();
    assert!(error.message.contains("default"), "{error}");
    let error = compile("x = input.mystery(1)\nplot(close)").unwrap_err();
    assert!(error.message.contains("unknown input function"), "{error}");
    let error = compile(
        "indicator(\"x\")\n\
one = input.int(1)\n\
two = input.int(2)\n\
three = input.int(3)\n\
four = input.int(4)\n\
five = input.int(5)\n\
six = input.int(6)\n\
seven = input.int(7)\n\
eight = input.int(8)\n\
nine = input.int(9)\n\
ten = input.int(10)\n\
eleven = input.int(11)\n\
twelve = input.int(12)\n\
thirteen = input.int(13)\n\
plot(close)",
    )
    .unwrap_err();
    assert!(error.message.contains("at most"), "{error}");

    let error = compile("indicator(\"x\")\nplot(sma(close, input.int(2)))").unwrap_err();
    assert!(error.message.contains("top level"), "{error}");
}

#[test]
fn sanitize_reconciles_stored_inputs() {
    let mut config = script_config(
        "indicator(\"SMA\")\n\
length = input.int(5, minval=2, maxval=10)\n\
factor = input.int(7, minval=5, maxval=9)\n\
show = input.bool(false)\n\
plot(show ? sma(close, length) : close + factor)",
    );
    if let IndicatorParams::Script { inputs, .. } = &mut config.params {
        inputs.insert("length".to_string(), ScriptInputValue::Int(8));
        inputs.insert("factor".to_string(), ScriptInputValue::Int(99));
        inputs.insert("show".to_string(), ScriptInputValue::Int(1));
        inputs.insert("gone".to_string(), ScriptInputValue::Int(1));
    }
    let mut indicators = vec![config];
    let warnings = sanitize(&mut indicators);
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    let IndicatorParams::Script { inputs, .. } = &indicators[0].params else {
        panic!("expected script");
    };
    assert_eq!(inputs.get("length"), Some(&ScriptInputValue::Int(8)));
    assert!(!inputs.contains_key("factor"));
    assert!(!inputs.contains_key("show"));
    assert!(!inputs.contains_key("gone"));
}

fn script_config(source: &str) -> IndicatorConfig {
    IndicatorConfig {
        id: String::new(),
        params: IndicatorParams::Script {
            source: source.to_string(),
            overlay: true,
            inputs: BTreeMap::new(),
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

#[test]
fn tr_and_atr_share_true_range() {
    // close-to-close gaps widen the range beyond high - low.
    let output = run("plot(atr(2))\nplot(tr())", &[10.0, 12.0, 11.0, 11.0]);
    let atr = values(&output, 0);
    assert_eq!(atr[0], None);
    assert_eq!(atr[1], None);
    assert_eq!(atr[2], Some(2.5));
    assert_eq!(atr[3], Some(2.25));
    let range = values(&output, 1);
    assert_eq!(range[0], None);
    assert_eq!(range[1], Some(3.0));
    assert_eq!(range[2], Some(2.0));
    assert_eq!(range[3], Some(2.0));
}

#[test]
fn bgcolor_boolean_paints_the_pane() {
    let output = run(
        "plot(close)\nbgcolor(close > 2, color=color.red)",
        &[1.0, 2.0, 3.0],
    );
    assert_eq!(output.fills.len(), 1);
    let fill = &output.fills[0];
    assert_eq!(fill.color, PlotColor::Red);
    // Bars without a condition are left unshaded.
    assert_eq!(fill.lower, vec![None, None, Some(0.0)]);
    // The band reaches above the highest price so it covers the pane.
    assert_eq!(fill.upper, vec![Some(4.0), Some(4.0), Some(4.0)]);
}

#[test]
fn bgcolor_price_shades_from_level() {
    let output = run(
        "plot(close)\nbgcolor(3, color=color.blue)",
        &[1.0, 2.0, 3.0],
    );
    let fill = &output.fills[0];
    assert_eq!(fill.lower, vec![Some(3.0), Some(3.0), Some(3.0)]);
    assert_eq!(fill.upper, vec![Some(4.0), Some(4.0), Some(4.0)]);
}

#[test]
fn bgcolor_offsets_and_errors() {
    let output = run(
        "plot(close)\nbgcolor(close > 100, offset=1)",
        &[1.0, 2.0, 3.0],
    );
    assert_eq!(output.fills[0].lower, vec![None, None, None]);
    let output = run("plot(close)\nbgcolor(1, offset=-2)", &[1.0, 2.0, 3.0]);
    assert_eq!(output.fills[0].lower, vec![Some(0.0), None, None]);

    for (source, expected) in [
        ("plot(close)\nbgcolor()", "needs a condition"),
        (
            "indicator(\"x\", overlay=false)\nbgcolor(1)",
            "only supported when overlay=true",
        ),
        (
            "plot(close)\nbgcolor(close, color=close)",
            "color must be a constant",
        ),
        (
            "plot(close)\nbgcolor(close, style=close)",
            "does not support",
        ),
        ("plot(close)\nbgcolor(1, 2)", "one conditional series"),
        (
            "plot(close)\nbgcolor(close, offset=501)",
            "between -500 and 500",
        ),
    ] {
        let error = compile(source).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error}");
    }
}

#[test]
fn bgcolor_counts_toward_the_drawing_cap() {
    let source = "bgcolor(1)\nbgcolor(1)\nbgcolor(1)\nbgcolor(1)\nbgcolor(1)";
    let error = compile(source).unwrap_err();
    assert!(error.message.contains("at most"), "{error}");
    let program = compile("plot(close)\nbgcolor(close > 2)").unwrap();
    assert_eq!(program.drawing_count(), 2);
}

#[test]
fn bgcolor_alone_is_a_drawing() {
    let program = compile("bgcolor(1)").expect("bgcolor() is a drawing");
    assert_eq!(program.drawing_count(), 1);
    let error = compile("plotchar(close)").unwrap_err();
    assert!(error.message.contains("use plotshape()"), "{error}");
}
