use super::*;

#[test]
fn padded_empty_layout_keeps_its_scale_and_slot_grid() {
    let layout = layout_with_pads_volume_scale(
        &[],
        800.0,
        600.0,
        Timeframe::Day1,
        Some((100.0, 200.0)),
        false,
        None,
        None,
        0.0,
        50.0,
        true,
        PriceScale::Linear,
    );
    assert_eq!(layout.bar_count, 50);
    assert!(layout.slot > 0.0);
    assert_eq!((layout.lo, layout.hi), (100.0, 200.0));
    assert!(!layout.price_ticks.is_empty());
    assert!(layout.candles.is_empty());
    assert_eq!(layout.index_at(100.0, 100.0), None);
}

#[test]
fn global_indices_use_the_raw_viewport_start() {
    let mut layout = layout_with_pads_volume_scale(
        &[],
        800.0,
        600.0,
        Timeframe::Day1,
        Some((100.0, 200.0)),
        false,
        None,
        None,
        0.0,
        50.0,
        true,
        PriceScale::Linear,
    );
    layout.first_slot = 550.0;
    let x = layout.plot.x + layout.slot * 2.5;
    assert_eq!(layout.global_bar_index_at(x), Some(552));
}

#[test]
fn timestamp_ticks_match_real_bar_ticks() {
    let bars = sample();
    let times: Vec<_> = bars.iter().map(|bar| bar.time).collect();
    let plot = Rect {
        x: 10.0,
        y: 26.0,
        w: 600.0,
        h: 400.0,
    };
    let from_bars = time_ticks(&bars, plot.w, 20.0, &plot, Timeframe::Day1);
    let from_times = time_ticks_for_times(&times, plot.w, 20.0, &plot, Timeframe::Day1);
    assert_eq!(from_bars.len(), from_times.len());
    for (left, right) in from_bars.iter().zip(&from_times) {
        assert_eq!(left.x, right.x);
        assert_eq!(left.label, right.label);
    }
}

#[test]
fn unpadded_empty_layout_remains_inert() {
    let layout = layout(&[], 800.0, 600.0, Timeframe::Day1);
    assert_eq!(layout.bar_count, 0);
    assert_eq!(layout.slot, 0.0);
    assert!(layout.price_ticks.is_empty());
}
