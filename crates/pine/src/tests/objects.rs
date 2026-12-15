//! Drawing-object tests: line.new(), label.new(), box.new(), and setters.

use super::*;
use alpa_indicators::{HLineStyle, LabelStyle};

fn objects(source: &str) -> Output {
    run(source, &[10.0, 11.0, 12.0])
}

#[test]
fn object_only_script_is_allowed() {
    let output = objects(
        r#"if barstate.isfirst
    line.new(0, low, 2, high)"#,
    );
    assert_eq!(output.objects.lines.len(), 1);
    assert!(output.lines.is_empty());
    assert!(output.fills.is_empty());
}

#[test]
fn line_new_uses_prices_colors_and_styles() {
    let output = objects(
        r#"indicator("Lines", overlay=true)
if barstate.islast
    line.new(0, low, bar_index, high, color=color.red, width=2, style=line.style_dashed)
plot(close)"#,
    );
    let line = &output.objects.lines[0];
    assert_eq!(line.start, (0.0, 11.0));
    assert_eq!(line.end, (2.0, 13.0));
    assert_eq!(line.color, Some(0xff0000ff));
    assert_eq!(line.width, 2.0);
    assert_eq!(line.style, HLineStyle::Dashed);
}

#[test]
fn typed_line_handles_and_setters_update_the_object() {
    let output = objects(
        r#"indicator("Handles")
var line trend = na
if barstate.islast
    trend := line.new(bar_index - 1, close, bar_index, close)
    line.set_xy2(trend, bar_index + 1, close + 1)
    line.set_color(trend, color.teal)
    line.set_width(trend, 3)
    line.set_style(trend, line.style_dotted)
plot(close)"#,
    );
    let line = &output.objects.lines[0];
    assert_eq!(line.start, (1.0, 12.0));
    assert_eq!(line.end, (3.0, 13.0));
    assert_eq!(line.color, Some(0x008080ff));
    assert_eq!(line.width, 3.0);
    assert_eq!(line.style, HLineStyle::Dotted);
}

#[test]
fn label_new_carries_text_colors_and_style() {
    let output = objects(
        r#"if barstate.islast
    label.new(bar_index, high, text="Breakout", color=color.blue, textcolor=color.white, style=label.style_label_down)
plot(close)"#,
    );
    let label = &output.objects.labels[0];
    assert_eq!(label.point, (2.0, 13.0));
    assert_eq!(label.text, "Breakout");
    assert_eq!(label.color, Some(0x0000ffff));
    assert_eq!(label.text_color, Some(0xffffffff));
    assert_eq!(label.style, LabelStyle::LabelDown);
}

#[test]
fn box_new_uses_transparency_and_border_options() {
    let output = objects(
        r#"if barstate.islast
    box.new(0, high, bar_index, low, border_color=color.orange, border_width=2, border_style=line.style_dotted, bgcolor=color.new(color.orange, 70))
plot(close)"#,
    );
    let box_object = &output.objects.boxes[0];
    assert_eq!(box_object.start, (0.0, 13.0));
    assert_eq!(box_object.end, (2.0, 11.0));
    assert_eq!(box_object.border_color, Some(0xffa500ff));
    assert_eq!(box_object.border_width, 2.0);
    assert_eq!(box_object.border_style, HLineStyle::Dotted);
    assert_eq!(box_object.fill_color, Some(0xffa5004d));
}

#[test]
fn deleted_objects_are_not_drawn() {
    let output = objects(
        r#"if barstate.isfirst
    var line doomed = line.new(0, low, 0, high)
    line.delete(doomed)
plot(close)"#,
    );
    assert!(output.objects.lines.is_empty());
}

#[test]
fn object_cap_is_enforced() {
    let mut source = String::from("if barstate.islast\n");
    for _ in 0..101 {
        source.push_str("    line.new(bar_index, close, bar_index, close)\n");
    }
    let program = compile(&source).unwrap();
    let bars = bars(&[10.0, 11.0]);
    let error = evaluate(&program, &bars).unwrap_err().to_string();
    assert!(
        error.contains("at most 100 lines, labels, and boxes"),
        "{error}"
    );
}

#[test]
fn handles_are_typed() {
    let program = compile(
        r#"if barstate.islast
    line wrong = label.new(bar_index, high, text="x")
plot(close)"#,
    )
    .unwrap();
    let error = evaluate(&program, &bars(&[10.0])).unwrap_err().to_string();
    assert!(error.contains("expected line"), "{error}");
}

#[test]
fn deleting_a_missing_handle_reports_an_error() {
    let program = compile(
        r#"if barstate.islast
    line.delete(na)
plot(close)"#,
    )
    .unwrap();
    let error = evaluate(&program, &bars(&[10.0])).unwrap_err().to_string();
    assert!(error.contains("needs a line object"), "{error}");
}

#[test]
fn barstate_guards_drawing_creation() {
    let output = objects(
        r#"line.new(0, low, 0, high)
if barstate.islast
    line.new(bar_index, low, bar_index, high)
plot(close)"#,
    );
    assert_eq!(output.objects.lines.len(), 4);
}

#[test]
fn setters_require_their_arguments() {
    let program = compile(
        r#"var line trend = na
if barstate.islast
    trend := line.new(0, low, 0, high)
    line.set_width(trend)
plot(close)"#,
    )
    .unwrap();
    let error = evaluate(&program, &bars(&[10.0])).unwrap_err().to_string();
    assert!(error.contains("needs a width argument"), "{error}");
}
