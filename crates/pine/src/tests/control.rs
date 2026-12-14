//! Tests for control flow, state, and typed declarations.

use super::*;

fn script(lines: &[&str]) -> String {
    lines.join("\n")
}

#[test]
fn if_else_assigns_per_bar() {
    let source = script(&[
        "indicator(\"if\")",
        "trend = 1",
        "if close > 2",
        "    trend := 2",
        "else",
        "    trend := 0",
        "plot(trend)",
    ]);
    let output = run(&source, &[1.0, 3.0, 2.0]);
    assert_values(&values(&output, 0), &[Some(0.0), Some(2.0), Some(0.0)]);
}

#[test]
fn var_keeps_state_across_bars() {
    let source = script(&[
        "indicator(\"var\")",
        "var float total = 0",
        "total := total + close",
        "plot(total)",
    ]);
    let output = run(&source, &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(1.0), Some(3.0), Some(6.0)]);
}

#[test]
fn var_initializes_once() {
    let source = script(&[
        "indicator(\"var\")",
        "var int calls = 0",
        "calls := calls + 1",
        "plot(calls)",
    ]);
    let output = run(&source, &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(1.0), Some(2.0), Some(3.0)]);
}

#[test]
fn untaken_if_branch_is_not_evaluated() {
    let source = script(&[
        "indicator(\"lazy\")",
        "if close > 999",
        "    plot(nope)",
        "plot(close)",
    ]);
    let output = run(&source, &[1.0, 2.0]);
    assert_eq!(output.lines.len(), 2);
    assert_values(&values(&output, 0), &[None, None]);
    assert_values(&values(&output, 1), &[Some(1.0), Some(2.0)]);
}

#[test]
fn switch_matches_strings_and_conditions() {
    let source = script(&[
        "indicator(\"switch\")",
        "mode = 'Lows'",
        "signal = switch mode",
        "    'Highs' => 1",
        "    'Lows' => -1",
        "    => 0",
        "plot(signal)",
    ]);
    let output = run(&source, &[1.0, 2.0]);
    assert_values(&values(&output, 0), &[Some(-1.0), Some(-1.0)]);

    let source = script(&[
        "indicator(\"switch\")",
        "x = switch",
        "    close > 2 => 1",
        "    => 0",
        "plot(x)",
    ]);
    let output = run(&source, &[1.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(0.0), Some(1.0)]);
}

#[test]
fn switch_only_evaluates_the_matched_arm() {
    let source = script(&[
        "indicator(\"switch\")",
        "mode = 'A'",
        "x = switch mode",
        "    'A' => 1",
        "    'B' => nope",
        "plot(x)",
    ]);
    let output = run(&source, &[1.0]);
    assert_values(&values(&output, 0), &[Some(1.0)]);
}

#[test]
fn type_annotations_are_checked() {
    let source = script(&[
        "indicator(\"types\")",
        "bool up = close > 2",
        "int count = 1",
        "count := count + 1",
        "float scale = 2.5",
        "plot(up ? scale : 0)",
    ]);
    let output = run(&source, &[1.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(0.0), Some(2.5)]);

    for (source, expected) in [
        ("bool up = 1\nplot(up)", "expected bool"),
        ("int count = true\nplot(count)", "expected int"),
        ("int count = 1.5\nplot(count)", "expected int"),
        ("color paint = 1\nplot(close)", "expected color"),
    ] {
        let program = compile(source).unwrap();
        let error = evaluate(&program, &bars(&[1.0])).unwrap_err();
        assert!(error.message.contains(expected), "{source}: {error}");
    }
}

#[test]
fn continuation_lines_join_expressions() {
    let source = script(&[
        "indicator(\"multi\")",
        "x = close > 2 and",
        "    close < 10",
        "plot(x)",
    ]);
    let output = run(&source, &[1.0, 3.0, 12.0]);
    assert_values(&values(&output, 0), &[Some(0.0), Some(1.0), Some(0.0)]);

    let source = script(&[
        "indicator(\"multi\")",
        "y = close > 2 ?",
        "    1 :",
        "    0",
        "plot(y)",
    ]);
    let output = run(&source, &[1.0, 3.0]);
    assert_values(&values(&output, 0), &[Some(0.0), Some(1.0)]);
}

#[test]
fn if_blocks_can_declare_local_values() {
    let source = script(&[
        "indicator(\"local\")",
        "if close > 2",
        "    int value = 1",
        "    plot(value)",
        "else",
        "    plot(0)",
    ]);
    let output = run(&source, &[1.0, 3.0]);
    assert_eq!(output.lines.len(), 2);
    assert_values(&values(&output, 0), &[None, Some(1.0)]);
    assert_values(&values(&output, 1), &[Some(0.0), None]);
}

#[test]
fn history_reads_the_previous_bars_final_value() {
    let source = script(&[
        "indicator(\"hist\")",
        "x = close",
        "y = x[1]",
        "x := x * 2",
        "plot(y)",
    ]);
    let output = run(&source, &[1.0, 2.0, 3.0]);
    assert_values(&values(&output, 0), &[None, Some(2.0), Some(4.0)]);
}

#[test]
fn nested_if_else_blocks() {
    let source = script(&[
        "indicator(\"nested\")",
        "if close > 2",
        "    if close > 3",
        "        plot(3)",
        "    else",
        "        plot(2)",
        "else",
        "    plot(0)",
    ]);
    let output = run(&source, &[1.0, 3.0, 4.0]);
    assert_eq!(output.lines.len(), 3);
    assert_values(&values(&output, 0), &[None, None, Some(3.0)]);
    assert_values(&values(&output, 1), &[None, Some(2.0), None]);
    assert_values(&values(&output, 2), &[Some(0.0), None, None]);
}

#[test]
fn block_errors_are_specific() {
    let error = compile("if close > 1\nplot(close)").unwrap_err();
    assert!(error.message.contains("indented block"), "{error}");
    let error = compile("else\n    plot(close)").unwrap_err();
    assert!(error.message.contains("must follow"), "{error}");
    let error = compile("if close > 1\n    plot(close)\n  plot(close)").unwrap_err();
    assert!(
        error.message.contains("inconsistent indentation"),
        "{error}"
    );
}

#[test]
fn true_range_identifier_matches_tr() {
    let output = run("plot(ta.tr)\nplot(tr())", &[10.0, 12.0, 11.0]);
    let expected = values(&output, 1);
    assert_values(&values(&output, 0), &expected);
    assert_eq!(expected[0], None);
    assert_eq!(expected[1], Some(3.0));
}

#[test]
fn colour_literals_and_single_quotes() {
    let output = run(
        "indicator('hex')\ncolor paint = color.new(#FF0000, 25)\nplot(close)",
        &[1.0, 2.0],
    );
    assert_eq!(output.lines.len(), 1);
    assert_values(&values(&output, 0), &[Some(1.0), Some(2.0)]);
}

#[test]
fn reassignment_requires_a_declaration() {
    let program = compile("x := 1\nplot(close)").unwrap();
    let error = evaluate(&program, &bars(&[1.0])).unwrap_err();
    assert!(error.message.contains("unknown variable"), "{error}");
}

#[test]
fn non_constant_lengths_are_rejected() {
    let program = compile("plot(sma(close, close))").unwrap();
    let error = evaluate(&program, &bars(&[1.0, 2.0, 3.0])).unwrap_err();
    assert!(error.message.contains("constant"), "{error}");
}
#[test]
fn else_if_chain() {
    let source = script(&[
        "indicator(\"chain\")",
        "x = 0",
        "if close > 3",
        "    x := 3",
        "else if close > 2",
        "    x := 2",
        "else",
        "    x := 1",
        "plot(x)",
    ]);
    let output = run(&source, &[1.0, 2.5, 4.0]);
    assert_values(&values(&output, 0), &[Some(1.0), Some(2.0), Some(3.0)]);
}

#[test]
fn switch_inside_an_if_block() {
    let source = script(&[
        "indicator(\"switch block\")",
        "if close > 1",
        "    x = switch close",
        "        2 => 20",
        "        => 10",
        "    plot(x)",
        "plot(close)",
    ]);
    let output = run(&source, &[1.0, 2.0]);
    assert_eq!(output.lines.len(), 2);
    assert_values(&values(&output, 0), &[None, Some(20.0)]);
    assert_values(&values(&output, 1), &[Some(1.0), Some(2.0)]);
}

#[test]
fn indicator_ignores_visual_arguments() {
    let program = compile(
        "indicator('Title', 'SHORT', overlay=false, precision=2, max_bars_back=250)\nplot(close)",
    )
    .unwrap();
    assert_eq!(program.meta.title.as_deref(), Some("Title"));
    assert!(!program.meta.overlay);
}
