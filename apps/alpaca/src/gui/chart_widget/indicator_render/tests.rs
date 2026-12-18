use super::*;
use alpa_indicators::{IndicatorKind, LineValues, PlotConfig};

#[test]
fn plot_indices_skip_marker_lines() {
    let mut output = Output {
        pane: Pane::Overlay,
        range: None,
        lines: vec![
            LineValues::new(LineRole::Main, vec![Some(1.0)]),
            LineValues::new(LineRole::Main, vec![Some(1.0)]),
            LineValues::new(LineRole::Shape(0), vec![None]),
            LineValues::new(LineRole::Plot(2), vec![Some(1.0)]),
            LineValues::new(LineRole::Shape(1), vec![None]),
            LineValues::new(LineRole::Plot(3), vec![Some(1.0)]),
        ],
        fills: Vec::new(),
        objects: alpa_indicators::ScriptObjects::default(),
    };
    output.lines[2].style = LineStyle::Shape(ShapeStyle::Square);
    output.lines[4].style = LineStyle::Shape(ShapeStyle::Cross);
    assert_eq!(
        plot_indices(&output),
        vec![Some(0), Some(1), None, Some(2), None, Some(3)]
    );
}

#[test]
fn hiding_a_plot_skips_only_that_line() {
    let mut config = IndicatorKind::Ultimate.default_config();
    let output = Output {
        pane: Pane::Overlay,
        range: None,
        lines: vec![
            LineValues::new(LineRole::Plot(0), vec![Some(1.0)]),
            LineValues::new(LineRole::Plot(1), vec![Some(2.0)]),
            {
                let mut marker = LineValues::new(LineRole::Shape(0), vec![None]);
                marker.style = LineStyle::Shape(ShapeStyle::Square);
                marker
            },
            LineValues::new(LineRole::Plot(2), vec![Some(1_000.0)]),
        ],
        fills: Vec::new(),
        objects: alpa_indicators::ScriptObjects::default(),
    };
    assert!(pane_range(&output, 0, 1, &config).1 >= 1_000.0);
    config.plots.resize(3, PlotConfig::default());
    config.plots[2].visible = Some(false);
    let high = pane_range(&output, 0, 1, &config).1;
    assert!(
        high < 10.0,
        "the hidden Tenkan line should not set the range"
    );
}

#[test]
fn marker_shapes_do_not_stretch_the_price_range() {
    let config = IndicatorKind::Ultimate.default_config();
    let mut marker = LineValues::new(LineRole::Shape(0), vec![Some(1.0)]);
    marker.style = LineStyle::Shape(ShapeStyle::Square);
    let output = Output {
        pane: Pane::Overlay,
        range: None,
        lines: vec![
            LineValues::new(LineRole::Plot(0), vec![Some(700.0)]),
            marker,
        ],
        fills: Vec::new(),
        objects: alpa_indicators::ScriptObjects::default(),
    };
    let (lo, hi) = visible_bounds(&output, &config, 0, 1).expect("bounds");
    assert!(lo > 100.0, "the marker's 1.0 signal set lo to {lo}");
    assert!((hi - 700.0).abs() < 1e-9);
}

#[test]
fn hidden_plots_do_not_stretch_the_pane() {
    let mut config = IndicatorKind::Macd.default_config();
    let output = Output {
        pane: Pane::Separate,
        range: None,
        lines: vec![
            LineValues::new(LineRole::Main, vec![Some(1.0)]),
            LineValues::new(LineRole::Signal, vec![Some(1_000.0)]),
        ],
        fills: Vec::new(),
        objects: alpa_indicators::ScriptObjects::default(),
    };
    let wide = pane_range(&output, 0, 1, &config).1;
    assert!(wide >= 1_000.0);

    config.plots = vec![
        PlotConfig::default(),
        PlotConfig {
            visible: Some(false),
            ..PlotConfig::default()
        },
    ];
    let narrow = pane_range(&output, 0, 1, &config).1;
    assert!(narrow < wide);
    assert!(narrow <= 1.5, "the hidden line no longer sets the ceiling");
}
