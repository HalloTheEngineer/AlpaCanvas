use super::*;
use alpa_domain::Bar;
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use std::str::FromStr;

fn bar(time: &str, open: &str, high: &str, low: &str, close: &str, volume: u64) -> Bar {
    Bar {
        time: DateTime::parse_from_rfc3339(time)
            .unwrap()
            .with_timezone(&Utc),
        open: Decimal::from_str(open).unwrap(),
        high: Decimal::from_str(high).unwrap(),
        low: Decimal::from_str(low).unwrap(),
        close: Decimal::from_str(close).unwrap(),
        volume,
        trade_count: None,
        vwap: None,
    }
}

fn closes(values: &[f64]) -> Vec<Bar> {
    let start = Utc.with_ymd_and_hms(2025, 5, 1, 13, 30, 0).unwrap();
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let time = start + chrono::Duration::minutes(index as i64);
            Bar {
                time,
                open: Decimal::from_str(&format!("{value}")).unwrap(),
                high: Decimal::from_str(&format!("{}", value + 0.5)).unwrap(),
                low: Decimal::from_str(&format!("{}", value - 0.5)).unwrap(),
                close: Decimal::from_str(&format!("{value}")).unwrap(),
                volume: 100 + index as u64,
                trade_count: None,
                vwap: None,
            }
        })
        .collect()
}

fn main_values(output: &Output) -> Vec<Option<f64>> {
    output.lines[0].values.clone()
}

fn close_to(left: Option<f64>, right: f64) -> bool {
    left.is_some_and(|value| (value - right).abs() < 1e-9)
}

fn same_output(left: &Output, right: &Output) {
    assert_eq!(left.lines.len(), right.lines.len());
    for (left, right) in left.lines.iter().zip(&right.lines) {
        assert_eq!(left.role, right.role);
        assert_eq!(left.values.len(), right.values.len());
        for (a, b) in left.values.iter().zip(&right.values) {
            match (a, b) {
                (None, None) => {}
                (Some(a), Some(b)) => assert!((a - b).abs() < 1e-9, "{a} != {b}"),
                _ => panic!("line alignment differs"),
            }
        }
    }
}

#[test]
fn sma_has_the_expected_warmup() {
    let output = compute(
        &IndicatorParams::Sma { period: 3 },
        &closes(&[1.0, 2.0, 3.0, 4.0, 5.0]),
    );
    assert_eq!(
        main_values(&output),
        vec![None, None, Some(2.0), Some(3.0), Some(4.0)]
    );
    assert_eq!(output.lines[0].style, LineStyle::Plot(PlotStyle::Line));
    assert_eq!(output.lines[0].color, PlotColor::Theme);
    assert_eq!(output.lines[0].width, None);
}

#[test]
fn ema_seeds_with_a_sma_then_smooths() {
    let output = compute(
        &IndicatorParams::Ema { period: 3 },
        &closes(&[1.0, 2.0, 3.0, 4.0, 5.0]),
    );
    assert_eq!(
        main_values(&output),
        vec![None, None, Some(2.0), Some(3.0), Some(4.0)]
    );
}

#[test]
fn wma_weights_newer_values_more() {
    let output = compute(
        &IndicatorParams::Wma { period: 3 },
        &closes(&[1.0, 2.0, 3.0, 4.0]),
    );
    let values = main_values(&output);
    assert!(close_to(values[2], 14.0 / 6.0));
    assert!(close_to(values[3], 20.0 / 6.0));
}

#[test]
fn rsi_uses_wilder_smoothing() {
    let output = compute(
        &IndicatorParams::Rsi { period: 2 },
        &closes(&[1.0, 2.0, 3.0, 2.0, 2.0, 4.0]),
    );
    let values = main_values(&output);
    assert_eq!(values[0], None);
    assert_eq!(values[1], None);
    assert!(close_to(values[2], 100.0));
    assert!(close_to(values[3], 50.0));
    assert!(close_to(values[4], 50.0));
    assert!(close_to(values[5], 90.0));
}

#[test]
fn bollinger_bands_use_population_deviation() {
    let output = compute(
        &IndicatorParams::Bollinger {
            period: 3,
            deviations: 2.0,
        },
        &closes(&[1.0, 2.0, 3.0]),
    );
    assert_eq!(output.lines.len(), 3);
    let deviation = (2.0_f64 / 3.0).sqrt();
    assert!(close_to(output.lines[0].values[2], 2.0 + 2.0 * deviation));
    assert!(close_to(output.lines[1].values[2], 2.0));
    assert!(close_to(output.lines[2].values[2], 2.0 - 2.0 * deviation));
}

#[test]
fn atr_seeds_from_true_ranges() {
    let bars = vec![
        bar("2025-05-01T13:30:00Z", "0", "2", "0", "1", 10),
        bar("2025-05-01T13:31:00Z", "1", "3", "1", "2", 10),
        bar("2025-05-01T13:32:00Z", "2", "4", "2", "3", 10),
        bar("2025-05-01T13:33:00Z", "3", "6", "2", "4", 10),
    ];
    let output = compute(&IndicatorParams::Atr { period: 2 }, &bars);
    let values = main_values(&output);
    assert_eq!(values[0], None);
    assert_eq!(values[1], None);
    assert!(close_to(values[2], 2.0));
    assert!(close_to(values[3], 3.0));
}

#[test]
fn vwap_resets_on_the_next_trading_day() {
    let bars = vec![
        bar("2025-05-01T14:00:00Z", "0", "2", "0", "1", 10),
        bar("2025-05-01T15:00:00Z", "2", "4", "2", "3", 10),
        bar("2025-05-02T14:00:00Z", "2", "4", "2", "3", 10),
    ];
    let output = compute(&IndicatorParams::Vwap, &bars);
    let values = main_values(&output);
    assert!(close_to(values[0], 1.0));
    assert!(close_to(values[1], 2.0));
    assert!(close_to(values[2], 3.0));
}

#[test]
fn volume_ma_smooths_volume() {
    let bars = vec![
        bar("2025-05-01T13:30:00Z", "1", "1", "1", "1", 10),
        bar("2025-05-01T13:31:00Z", "1", "1", "1", "1", 20),
        bar("2025-05-01T13:32:00Z", "1", "1", "1", "1", 30),
        bar("2025-05-01T13:33:00Z", "1", "1", "1", "1", 40),
    ];
    let output = compute(&IndicatorParams::VolumeMa { period: 3 }, &bars);
    let values = main_values(&output);
    assert_eq!(values[0], None);
    assert_eq!(values[1], None);
    assert!(close_to(values[2], 20.0));
    assert!(close_to(values[3], 30.0));
}

#[test]
fn macd_lines_align_and_histogram_is_the_difference() {
    let bars = closes(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]);
    let output = compute(
        &IndicatorParams::Macd {
            fast: 2,
            slow: 4,
            signal: 2,
        },
        &bars,
    );
    assert_eq!(output.lines.len(), 3);
    let macd = output.line(LineRole::Main).unwrap();
    let signal = output.line(LineRole::Signal).unwrap();
    let histogram = output.line(LineRole::Histogram).unwrap();
    assert_eq!(macd[..3], [None, None, None]);
    assert!(macd[3].is_some());
    assert_eq!(signal[..4], [None, None, None, None]);
    assert!(signal[4].is_some());
    for index in 4..bars.len() {
        let (Some(macd), Some(signal), Some(histogram)) =
            (macd[index], signal[index], histogram[index])
        else {
            panic!("expected aligned MACD values at {index}");
        };
        assert!((histogram - (macd - signal)).abs() < 1e-9);
    }
}

fn random_bars(count: usize) -> Vec<Bar> {
    let mut state = 0x1234_5678_u64;
    let mut value = 100.0;
    let start = Utc.with_ymd_and_hms(2025, 5, 1, 13, 30, 0).unwrap();
    (0..count)
        .map(|index| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let step = ((state >> 33) as f64 / u32::MAX as f64 - 0.5) * 2.0;
            value = (value + step).max(1.0);
            let volume = 100 + (state % 500);
            let time = start + chrono::Duration::minutes(index as i64);
            Bar {
                time,
                open: Decimal::from_str(&format!("{value:.4}")).unwrap(),
                high: Decimal::from_str(&format!("{:.4}", value + 0.4)).unwrap(),
                low: Decimal::from_str(&format!("{:.4}", value - 0.4)).unwrap(),
                close: Decimal::from_str(&format!("{value:.4}")).unwrap(),
                volume,
                trade_count: None,
                vwap: None,
            }
        })
        .collect()
}

fn all_params() -> Vec<IndicatorParams> {
    vec![
        IndicatorParams::Sma { period: 7 },
        IndicatorParams::Ema { period: 9 },
        IndicatorParams::Wma { period: 7 },
        IndicatorParams::Vwap,
        IndicatorParams::Rsi { period: 14 },
        IndicatorParams::Macd {
            fast: 12,
            slow: 26,
            signal: 9,
        },
        IndicatorParams::Bollinger {
            period: 20,
            deviations: 2.0,
        },
        IndicatorParams::Atr { period: 14 },
        IndicatorParams::VolumeMa { period: 20 },
        IndicatorParams::Supertrend {
            period: 10,
            multiplier: 3.0,
        },
        IndicatorParams::Ichimoku,
        IndicatorParams::Wvf,
        IndicatorParams::Ultimate { strict: false },
    ]
}

#[test]
fn incremental_updates_match_batch_results() {
    let bars = random_bars(120);
    for params in all_params() {
        let batch = compute(&params, &bars);
        let mut incremental = Incremental::new(&params, &bars[..60]);
        for bar in &bars[60..] {
            incremental.append(bar);
        }
        same_output(&batch, &incremental.output());

        let mut modified = bars.clone();
        let last = modified.last_mut().unwrap();
        last.high += Decimal::from_str("3.0").unwrap();
        last.close += Decimal::from_str("1.5").unwrap();
        last.volume += 500;
        incremental.replace_last(last);
        same_output(&compute(&params, &modified), &incremental.output());
    }
}

#[test]
fn an_empty_series_replace_appends_instead_of_panicking() {
    let params = IndicatorParams::Sma { period: 3 };
    let mut incremental = Incremental::new(&params, &[]);
    incremental.replace_last(&bar("2025-05-01T13:30:00Z", "1", "1", "1", "1", 1));
    assert_eq!(main_values(&incremental.output()), vec![None]);
}

#[test]
fn configs_round_trip_through_toml() {
    let raw = r##"
id = "ema-21"
kind = "ema"
period = 21
color = "#89b4fa"
width = 2.0
visible = true
"##;
    let config: IndicatorConfig = toml::from_str(raw).unwrap();
    assert_eq!(config.params, IndicatorParams::Ema { period: 21 });
    assert_eq!(config.color.as_deref(), Some("#89b4fa"));
    let encoded = toml::to_string(&config).unwrap();
    let decoded: IndicatorConfig = toml::from_str(&encoded).unwrap();
    assert_eq!(config, decoded);
}

#[test]
fn invalid_configs_are_rejected() {
    assert!(IndicatorParams::Sma { period: 1 }.validate().is_err());
    assert!(IndicatorParams::Sma { period: 501 }.validate().is_err());
    assert!(IndicatorParams::Macd {
        fast: 26,
        slow: 12,
        signal: 9
    }
    .validate()
    .is_err());
    assert!(IndicatorParams::Bollinger {
        period: 20,
        deviations: 0.0
    }
    .validate()
    .is_err());
    let config = IndicatorConfig {
        id: String::new(),
        params: IndicatorParams::Ema { period: 21 },
        label: None,
        color: Some("red".to_string()),
        width: 1.5,
        visible: true,
        plots: Vec::new(),
    };
    assert!(config.validate().is_err());
}

#[test]
fn native_plot_specs_match_the_emitted_lines() {
    let bars = closes(&(1..=80).map(f64::from).collect::<Vec<_>>());
    for kind in IndicatorKind::ALL {
        if kind == IndicatorKind::Script {
            continue;
        }
        let config = kind.default_config();
        let output = compute(&config.params, &bars);
        let lines = output
            .lines
            .iter()
            .filter(|line| !matches!(line.style, LineStyle::Shape(_)))
            .count();
        assert_eq!(lines, kind.plots().len(), "{}", kind.id());
    }
}

#[test]
fn default_plot_lines_match_the_plot_rows() {
    for kind in IndicatorKind::ALL {
        let defaults = default_plot_lines(&kind.default_config().params);
        if kind == IndicatorKind::Script {
            assert!(defaults.is_empty(), "{}", kind.id());
            continue;
        }
        assert_eq!(defaults.len(), kind.plots().len(), "{}", kind.id());
        assert!(
            defaults
                .iter()
                .all(|line| !matches!(line.style, LineStyle::Shape(_))),
            "{}",
            kind.id()
        );
    }
}

#[test]
fn ultimate_plot_defaults_are_ordered_and_skip_markers() {
    let bars = closes(&(1..=120).map(f64::from).collect::<Vec<_>>());
    let output = compute(&IndicatorParams::Ultimate { strict: false }, &bars);
    let plots = output.plot_lines().collect::<Vec<_>>();
    assert_eq!(plots.len(), IndicatorKind::Ultimate.plots().len());
    assert_eq!(
        plots.iter().map(|line| line.color).collect::<Vec<_>>(),
        vec![
            PlotColor::Teal,
            PlotColor::Purple,
            PlotColor::Blue,
            PlotColor::Red,
            PlotColor::Green,
            PlotColor::Red,
            PlotColor::Purple,
            PlotColor::Orange,
        ]
    );
    assert!(plots.iter().all(|line| line.width.is_some()));
}

#[test]
fn plot_overrides_are_validated() {
    let mut config = IndicatorKind::Sma.default_config();
    config.plots = vec![PlotConfig {
        color: Some("#ff0000".to_string()),
        width: Some(3.0),
        visible: Some(false),
    }];
    assert!(config.validate().is_ok());

    config.plots[0].color = Some("red".to_string());
    assert!(config.validate().is_err());

    config.plots[0].color = Some("#ff0000".to_string());
    config.plots[0].width = Some(9.0);
    assert!(config.validate().is_err());
}

#[test]
fn normalize_assigns_unique_ids_and_caps_panes() {
    let configs = (0..6)
        .map(|_| IndicatorKind::Rsi.default_config())
        .chain(std::iter::once(IndicatorKind::Ema.default_config()))
        .collect();
    let result = normalize(configs);
    assert_eq!(
        result
            .indicators
            .iter()
            .filter(|config| config.pane() == Pane::Separate)
            .count(),
        MAX_PANE_INDICATORS
    );
    assert_eq!(result.indicators.len(), MAX_PANE_INDICATORS + 1);
    let ids = result
        .indicators
        .iter()
        .map(|config| config.id.clone())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), result.indicators.len());
    assert!(result
        .indicators
        .iter()
        .any(|config| config.params.kind() == IndicatorKind::Ema));
}

#[test]
fn kinds_round_trip_their_ids() {
    for kind in IndicatorKind::ALL {
        assert_eq!(IndicatorKind::from_id(kind.id()), Some(kind));
        let config = kind.default_config();
        let encoded = toml::to_string(&config).unwrap();
        let decoded: IndicatorConfig = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.params.kind(), kind);
    }
    assert_eq!(IndicatorKind::from_id("unknown"), None);
}

#[test]
fn script_config_round_trips_and_validates() {
    let mut config = IndicatorKind::Script.default_config();
    config.label = Some("SMA test".to_string());
    if let IndicatorParams::Script { inputs, .. } = &mut config.params {
        inputs.insert("length".to_string(), ScriptInputValue::Int(50));
        inputs.insert("mult".to_string(), ScriptInputValue::Float(2.5));
        inputs.insert("enabled".to_string(), ScriptInputValue::Bool(false));
        inputs.insert(
            "source".to_string(),
            ScriptInputValue::Source("open".to_string()),
        );
    }
    let encoded = toml::to_string(&config).unwrap();
    assert!(encoded.contains("kind = \"script\""));
    assert!(encoded.contains("length = 50"));
    let decoded: IndicatorConfig = toml::from_str(&encoded).unwrap();
    assert_eq!(decoded, config);
    assert!(decoded.validate().is_ok());

    if let IndicatorParams::Script { source, .. } = &mut config.params {
        source.clear();
    }
    assert!(config.validate().is_err());
}

#[test]
fn multiple_script_inputs_round_trip() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Wrapper {
        indicators: Vec<IndicatorConfig>,
    }

    let mut first = IndicatorKind::Script.default_config();
    first.id = "first".to_string();
    first.label = Some("First".to_string());
    if let IndicatorParams::Script { inputs, .. } = &mut first.params {
        inputs.insert("length".to_string(), ScriptInputValue::Int(20));
        inputs.insert(
            "source".to_string(),
            ScriptInputValue::Source("close".to_string()),
        );
    }
    let mut second = IndicatorKind::Script.default_config();
    second.id = "second".to_string();
    second.label = Some("Second".to_string());
    if let IndicatorParams::Script { inputs, .. } = &mut second.params {
        inputs.insert("length".to_string(), ScriptInputValue::Int(50));
        inputs.insert("enabled".to_string(), ScriptInputValue::Bool(true));
    }
    let wrapper = Wrapper {
        indicators: vec![first, second],
    };
    let encoded = toml::to_string(&wrapper).unwrap();
    let decoded: Wrapper = toml::from_str(&encoded).unwrap();
    assert_eq!(decoded.indicators, wrapper.indicators);
}

#[test]
fn script_overlay_controls_pane() {
    let mut config = IndicatorKind::Script.default_config();
    assert_eq!(config.pane(), Pane::Overlay);
    if let IndicatorParams::Script { overlay, .. } = &mut config.params {
        *overlay = false;
    }
    assert_eq!(config.pane(), Pane::Separate);
}
