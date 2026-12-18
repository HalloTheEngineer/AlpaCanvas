use super::*;

#[test]
fn automatic_range_refits_each_supplied_window() {
    let layout = |bars: &[alpa_domain::Bar]| {
        layout_with_pads_volume_scale(
            bars,
            800.0,
            600.0,
            Timeframe::Min1,
            None,
            false,
            None,
            None,
            0.0,
            0.0,
            true,
            PriceScale::Linear,
        )
    };
    let early = layout(&[bar(
        "2025-05-01T13:30:00Z",
        100.0,
        120.0,
        90.0,
        110.0,
        1_000,
    )]);
    let late = layout(&[bar(
        "2025-05-01T13:31:00Z",
        300.0,
        320.0,
        290.0,
        310.0,
        1_000,
    )]);

    assert!(early.lo < 90.0 && early.hi > 120.0);
    assert!(late.lo < 290.0 && late.hi > 320.0);
    assert!(late.lo > early.hi);
}

#[test]
fn manual_range_is_exact_even_when_data_leaves_the_pane() {
    let bars = vec![bar(
        "2025-05-01T13:30:00Z",
        100.0,
        120.0,
        90.0,
        110.0,
        1_000,
    )];
    let narrow = layout_with_pads_volume_scale(
        &bars,
        800.0,
        600.0,
        Timeframe::Min1,
        Some((100.0, 110.0)),
        false,
        None,
        None,
        0.0,
        0.0,
        true,
        PriceScale::Linear,
    );
    assert_eq!((narrow.lo, narrow.hi), (100.0, 110.0));
    assert!(narrow.price_to_y(90.0) > narrow.plot.bottom());
    assert!(narrow.price_to_y(120.0) < narrow.plot.y);

    let wide = layout_with_pads_volume_scale(
        &bars,
        800.0,
        600.0,
        Timeframe::Min1,
        Some((10.0, 1_000.0)),
        false,
        None,
        None,
        0.0,
        0.0,
        true,
        PriceScale::Linear,
    );
    assert!((wide.lo - 10.0).abs() < 1e-9);
    assert!((wide.hi - 1_000.0).abs() < 1e-9);
}

#[test]
fn a_manual_range_can_move_completely_off_screen() {
    let bars = vec![bar(
        "2025-05-01T13:30:00Z",
        100.0,
        120.0,
        90.0,
        110.0,
        1_000,
    )];
    let manual = layout_with_pads_volume_scale(
        &bars,
        800.0,
        600.0,
        Timeframe::Min1,
        Some((400.0, 500.0)),
        false,
        None,
        None,
        0.0,
        0.0,
        true,
        PriceScale::Linear,
    );
    // The range moved above the data; nothing pulls it back.
    assert_eq!((manual.lo, manual.hi), (400.0, 500.0));
    assert!(manual.price_to_y(110.0) > manual.plot.bottom());
    assert!(manual.price_to_y(90.0) > manual.plot.bottom());

    let below = layout_with_pads_volume_scale(
        &bars,
        800.0,
        600.0,
        Timeframe::Min1,
        Some((10.0, 40.0)),
        false,
        None,
        None,
        0.0,
        0.0,
        true,
        PriceScale::Linear,
    );
    assert_eq!((below.lo, below.hi), (10.0, 40.0));
    assert!(below.price_to_y(120.0) < below.plot.y);
}

#[test]
fn log_layout_uses_a_logarithmic_mapping_and_extended_prices() {
    let bars = vec![bar(
        "2025-05-01T13:30:00Z",
        100.0,
        1_000.0,
        10.0,
        100.0,
        1_000,
    )];
    let log = layout_with_pads_volume_scale(
        &bars,
        800.0,
        600.0,
        Timeframe::Day1,
        None,
        false,
        None,
        None,
        0.0,
        0.0,
        false,
        PriceScale::Log,
    );
    assert_eq!(log.scale, PriceScale::Log);
    assert!(log.price_to_y(10.0) > log.price_to_y(100.0));
    assert!(log.price_to_y(100.0) > log.price_to_y(1_000.0));
    let below = log.y_to_price_extended(log.plot.bottom() + 40.0);
    assert!(below < log.lo);

    let linear = layout_with_pads_volume(
        &bars,
        800.0,
        600.0,
        Timeframe::Day1,
        None,
        false,
        None,
        0,
        0,
        false,
    );
    assert_eq!(linear.scale, PriceScale::Linear);
}
