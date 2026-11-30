use super::*;

#[test]
fn chart_mode_formats_percent_and_dollar_labels() {
    let mode = ChartMode {
        percent: true,
        base: Some(100.0),
    };
    assert_eq!(mode.label(110.0), "+10.00%");
    assert_eq!(mode.axis_label(110.0), "+10.0%");

    let plain = ChartMode {
        percent: false,
        base: Some(100.0),
    };
    assert_eq!(plain.label(110.0), "$110.00");
    assert_eq!(plain.axis_label(110.0), "$110");

    let zero = ChartMode {
        percent: true,
        base: Some(0.0),
    };
    assert_eq!(zero.label(110.0), "$110.00");
}
