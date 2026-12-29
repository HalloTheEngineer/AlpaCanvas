mod pan;
mod zoom;

use super::viewport::{price_at_fraction, sample_window, zoom_to_anchor_f64};
use super::*;
use alpa_domain::Timeframe;
use chrono::{TimeZone, Utc};
use rust_decimal::Decimal;

#[test]
fn session_marker_labels_skip_collisions_and_overflow() {
    let plot = Rect {
        x: 10.0,
        y: 26.0,
        w: 500.0,
        h: 300.0,
    };
    let place = super::render::marker_label_x;
    assert_eq!(place(10.0, 30.0, &plot, f64::NEG_INFINITY), Some(13.0));
    // Too close to the previous label.
    assert_eq!(place(40.0, 30.0, &plot, 43.0), None);
    // Would run past the right edge of the plot.
    assert_eq!(place(480.0, 30.0, &plot, f64::NEG_INFINITY), None);
}

#[test]
fn clock_ticks_share_the_break_marker_boundary() {
    use alpa_chart::SessionMarker;
    let markers = vec![
        SessionMarker {
            x: 100.0,
            label: "Dec 03".to_string(),
        },
        SessionMarker {
            x: 300.0,
            label: "OPEN".to_string(),
        },
    ];
    let on_break = super::render::tick_on_session_break;
    // Ticks are laid out on the same boundary as the break marker.
    assert!(on_break(100.0, &markers, 8.0));
    assert!(on_break(300.0, &markers, 8.0));
    // Half a slot away is a different boundary, not the break.
    assert!(!on_break(104.0, &markers, 8.0));
    assert!(!on_break(250.0, &markers, 8.0));
    assert!(!on_break(100.0, &markers, 0.0));
}

#[test]
fn clock_labels_keep_the_break_when_its_neighbour_collides() {
    let plot = Rect {
        x: 0.0,
        y: 26.0,
        w: 600.0,
        h: 300.0,
    };
    let ticks = [
        super::render::ClockLabelTick {
            x: 100.0,
            width: 30.0,
            on_break: false,
        },
        // The last bar before a day break and the next open are one slot
        // apart, so their labels would merge.
        super::render::ClockLabelTick {
            x: 380.0,
            width: 30.0,
            on_break: false,
        },
        super::render::ClockLabelTick {
            x: 400.0,
            width: 30.0,
            on_break: true,
        },
    ];
    let placed = super::render::place_clock_labels(&ticks, &plot);
    assert_eq!(placed[0], Some((100.0, Align::Center)));
    assert_eq!(placed[1], None);
    assert_eq!(placed[2], Some((400.0, Align::Center)));
}

#[test]
fn clock_labels_keep_both_when_they_clear() {
    let plot = Rect {
        x: 0.0,
        y: 26.0,
        w: 600.0,
        h: 300.0,
    };
    let ticks = [
        super::render::ClockLabelTick {
            x: 100.0,
            width: 30.0,
            on_break: false,
        },
        super::render::ClockLabelTick {
            x: 400.0,
            width: 30.0,
            on_break: true,
        },
    ];
    let placed = super::render::place_clock_labels(&ticks, &plot);
    assert_eq!(
        placed,
        [Some((100.0, Align::Center)), Some((400.0, Align::Center))]
    );
}

#[test]
fn clock_labels_clamp_to_the_plot_edges() {
    let plot = Rect {
        x: 10.0,
        y: 26.0,
        w: 500.0,
        h: 300.0,
    };
    let ticks = [
        super::render::ClockLabelTick {
            x: 15.0,
            width: 40.0,
            on_break: false,
        },
        super::render::ClockLabelTick {
            x: 505.0,
            width: 40.0,
            on_break: false,
        },
    ];
    let placed = super::render::place_clock_labels(&ticks, &plot);
    assert_eq!(placed[0], Some((10.0, Align::Left)));
    assert_eq!(placed[1], Some((510.0, Align::Right)));

    // A label wider than the plot has nowhere to go.
    let wide_plot = Rect {
        x: 10.0,
        y: 26.0,
        w: 80.0,
        h: 300.0,
    };
    let wide = [super::render::ClockLabelTick {
        x: 50.0,
        width: 120.0,
        on_break: true,
    }];
    assert_eq!(super::render::place_clock_labels(&wide, &wide_plot), [None]);
}

#[test]
fn clock_labels_without_a_break_drop_only_the_collision() {
    let plot = Rect {
        x: 0.0,
        y: 26.0,
        w: 600.0,
        h: 300.0,
    };
    let ticks = [
        super::render::ClockLabelTick {
            x: 100.0,
            width: 30.0,
            on_break: false,
        },
        super::render::ClockLabelTick {
            x: 120.0,
            width: 30.0,
            on_break: false,
        },
        super::render::ClockLabelTick {
            x: 400.0,
            width: 30.0,
            on_break: false,
        },
    ];
    let placed = super::render::place_clock_labels(&ticks, &plot);
    assert_eq!(placed[0], Some((100.0, Align::Center)));
    assert_eq!(placed[1], None);
    assert_eq!(placed[2], Some((400.0, Align::Center)));
}

#[test]
fn extended_price_line_covers_pre_post_and_closed() {
    use alpa_chart::MarketSession;
    let place = super::render::extended_price_line;
    assert_eq!(
        place(
            false,
            Timeframe::Min5,
            MarketSession::PreMarket,
            Some(101.0),
            100.0
        ),
        Some(101.0)
    );
    assert_eq!(
        place(
            true,
            Timeframe::Min5,
            MarketSession::PreMarket,
            Some(101.0),
            100.0
        ),
        None
    );
    assert_eq!(
        place(
            true,
            Timeframe::Day1,
            MarketSession::AfterHours,
            Some(101.0),
            100.0
        ),
        Some(101.0)
    );
    assert_eq!(
        place(
            false,
            Timeframe::Min5,
            MarketSession::Closed,
            Some(101.0),
            100.0
        ),
        Some(101.0)
    );
    assert_eq!(
        place(
            false,
            Timeframe::Min5,
            MarketSession::Regular,
            Some(101.0),
            100.0
        ),
        None
    );
    assert_eq!(
        place(
            false,
            Timeframe::Min5,
            MarketSession::PreMarket,
            None,
            100.0
        ),
        Some(100.0)
    );
}

#[test]
fn fixed_close_line_is_only_drawn_for_a_different_extended_price() {
    let fixed = super::render::fixed_close_line;
    assert_eq!(fixed(Some(101.0), 100.0), Some(100.0));
    assert_eq!(fixed(Some(100.0), 100.0), None);
    assert_eq!(fixed(None, 100.0), None);
}

#[test]
fn ctrl_zoom_anchors_the_bar_and_price_under_the_pointer() {
    // The bar under the cursor stays under the cursor as the window shrinks.
    let (visible, offset) = zoom_at(300, 100, 1_000, 1.15, 150.0);
    assert_eq!(visible, 345);
    let before = (1_000 - 100 - 300) as f64 + 150.0;
    let after = (1_000 - offset - visible as i64) as f64 + 150.0 * 345.0 / 300.0;
    assert!((before - after).abs() < 1.0);

    // Anchoring at the right edge now reveals the small amount of future
    // padding implied by the fractional cursor instead of silently sliding.
    let (visible, offset) = zoom_at(300, 0, 1_000, 1.15, 150.0);
    assert_eq!(visible, 345);
    assert_eq!(offset, -23);

    let range = zoom_price_range((100.0, 200.0), 150.0, 0.9, false).expect("range");
    assert!((range.0 - 105.0).abs() < 1e-6);
    assert!((range.1 - 195.0).abs() < 1e-6);
    assert!(zoom_price_range((100.0, 200.0), 150.0, 0.0, false).is_none());
}

#[test]
fn wheel_up_zooms_in_and_wheel_down_zooms_out() {
    let zoom_in = scroll_zoom_factor(-1.0);
    let zoom_out = scroll_zoom_factor(1.0);
    assert!(zoom_in < 1.0);
    assert!(zoom_out > 1.0);
    assert_eq!(zoom_window(300, zoom_in, 1_000), 261);
    assert_eq!(zoom_window(261, zoom_out, 1_000), 300);
}

#[test]
fn ctrl_zoom_cycles_are_reversible_on_both_axes() {
    // Wheel in and out use reciprocal factors, so a round trip restores the
    // exact window instead of drifting a little on every cycle.
    let zoom_in = 1.15;
    let zoom_out = 1.0 / zoom_in;
    let visible = zoom_window(300, zoom_in, 1_000);
    assert_eq!(visible, 345);
    assert_eq!(zoom_window(visible, zoom_out, 1_000), 300);

    let range = zoom_price_range((100.0, 200.0), 150.0, 0.87, false).expect("range");
    let back = zoom_price_range(range, 150.0, 1.0 / 0.87, false).expect("range");
    assert!((back.0 - 100.0).abs() < 1e-9);
    assert!((back.1 - 200.0).abs() < 1e-9);
}

#[test]
fn ctrl_zoom_scales_price_by_the_actual_window_ratio() {
    // A clamp at MIN_VISIBLE must not keep scaling the price axis.
    let (visible, _) = zoom_at(20, 10, 1_000, 0.87, 10.0);
    assert_eq!(visible, 20);
    let scale = visible as f64 / 20.0;
    assert_eq!(scale, 1.0);
}

#[test]
fn zoom_keeps_the_normal_floor_and_ceiling() {
    assert_eq!(zoom_window(20, 0.87, 1_000), 20);
    assert_eq!(zoom_window(20, 1.15, 1_000), 23);
    assert_eq!(zoom_window(1_900, 1.15, 5_000), MAX_VISIBLE);
    // The cap is wide enough to show a couple of years of daily bars.
    let cap = MAX_VISIBLE;
    assert!(cap >= 2_000);
}

#[test]
fn axis_drag_scales_around_the_pointer_anchor() {
    let active = AxisDrag {
        lo: 100.0,
        hi: 200.0,
        anchor: 150.0,
    };
    let (lo, hi) = axis_scale_range(active, -50.0, 400.0, false).expect("range");
    assert!(lo < 150.0 && hi > 150.0);
    assert!(hi - lo < 100.0);

    let (lo, hi) = axis_scale_range(active, 50.0, 400.0, false).expect("range");
    assert!(hi - lo > 100.0);

    assert!(axis_scale_range(active, f64::NAN, 400.0, false).is_none());
}

#[test]
fn vertical_drag_pans_the_manual_price_range() {
    let (lo, hi) = pan_price_range((100.0, 200.0), 40.0, 400.0, false).expect("range");
    assert!((lo - 110.0).abs() < 1e-9);
    assert!((hi - 210.0).abs() < 1e-9);

    let (lo, hi) = pan_price_range((100.0, 200.0), -40.0, 400.0, false).expect("range");
    assert!((lo - 90.0).abs() < 1e-9);
    assert!((hi - 190.0).abs() < 1e-9);

    assert!(pan_price_range((100.0, 100.0), 10.0, 400.0, false).is_none());
    assert!(pan_price_range((100.0, 200.0), f64::NAN, 400.0, false).is_none());
    assert!(pan_price_range((100.0, 200.0), 10.0, 0.0, false).is_none());

    // A long drag is not clamped: the series can leave the pane entirely.
    let (lo, hi) = pan_price_range((100.0, 200.0), 4_000.0, 400.0, false).expect("range");
    assert!((lo - 1_100.0).abs() < 1e-9);
    assert!((hi - 1_200.0).abs() < 1e-9);
}

#[test]
fn price_tags_use_dark_text_on_bright_backgrounds() {
    let dark = contrast_foreground((1.0, 1.0, 1.0), (1.0, 1.0, 1.0));
    assert!(dark.0 < 0.1 && dark.1 < 0.1 && dark.2 < 0.1);
    let light = contrast_foreground((0.1, 0.1, 0.1), (0.9, 0.9, 0.9));
    assert!((light.0 - 0.9).abs() < 1e-9);
}

#[test]
fn fit_and_offset_helpers_handle_short_series() {
    assert_eq!(fit_window(260), 260);
    assert_eq!(fit_window(0), MIN_VISIBLE);
    assert_eq!(fit_window(5_000), MAX_VISIBLE);
}

#[test]
fn view_padding_lets_the_chart_pan_past_both_ends() {
    let latest = view_slice(100, 50, 0);
    assert_eq!(latest.start, 50);
    assert_eq!(latest.first, 50);
    assert_eq!(latest.data_len, 50);
    assert_eq!(latest.pad_start, 0);
    assert_eq!(latest.pad_end, 0);

    // Dragging left reveals empty space after the newest bar.
    let future = view_slice(100, 50, -20);
    assert_eq!(future.start, 70);
    assert_eq!(future.first, 70);
    assert_eq!(future.data_len, 30);
    assert_eq!(future.pad_start, 0);
    assert_eq!(future.pad_end, 20);

    // Dragging right past the oldest bar leaves empty space on the left.
    let past = view_slice(100, 50, 70);
    assert_eq!(past.start, 0);
    assert_eq!(past.first, -20);
    assert_eq!(past.data_len, 30);
    assert_eq!(past.pad_start, 20);
    assert_eq!(past.pad_end, 0);
}

#[test]
fn zooming_a_padded_view_keeps_the_anchor() {
    // Start with 20 blank future slots and zoom in around the middle.
    let (visible, offset) = zoom_at(50, -20, 100, 0.8, 40.0);
    assert!(visible < 50);
    assert!(offset < 0, "the future view survives zooming");

    // Zooming out around a cursor in the middle keeps that bar fixed and
    // reveals future padding instead of sliding the anchor left.
    let (visible, offset) = zoom_at(50, 0, 100, 1.2, 25.0);
    assert!(visible > 50);
    assert!(offset < 0, "future padding appears");

    // At the left edge the left border stays pinned while blank slots appear
    // after the newest bar.
    let (visible, offset) = zoom_at(50, 0, 100, 1.2, 0.0);
    assert_eq!(visible, 60);
    assert_eq!(offset, -10);
    assert!(offset <= 0);
}
/// Drawn left edge of a sampled window, in bar index.
fn sampled_start(len: usize, visible: f64, offset: f64) -> i64 {
    let (visible, offset) = sample_window(len, visible, offset);
    len as i64 - offset - visible as i64
}

#[test]
fn animated_zoom_samples_one_monotone_left_edge() {
    // The frame loop eases visible and offset with the same curve, so the
    // drawn left edge moves linearly between the two windows. Rounding the
    // visible count and the offset separately would make that edge step a bar
    // back and forth on every frame; one rounding decision keeps it monotone.
    let len = 1_000;
    let edges = |current: f64, offset: f64, next: f64| {
        let (target_visible, target_offset) = zoom_to_anchor_f64(current, offset, len, next, 0.3);
        (0..=80)
            .map(|step| {
                let k = step as f64 / 80.0;
                let visible = current + (target_visible - current) * k;
                let offset = offset + (target_offset - offset) * k;
                sampled_start(len, visible, offset)
            })
            .collect::<Vec<_>>()
    };

    let zoom_in = edges(300.0, 0.0, 261.0);
    assert!(
        zoom_in.windows(2).all(|pair| pair[1] >= pair[0]),
        "{zoom_in:?}"
    );

    let zoom_out = edges(300.0, 0.0, 345.0);
    assert!(
        zoom_out.windows(2).all(|pair| pair[1] <= pair[0]),
        "{zoom_out:?}"
    );

    // The sampled window is still a window: one bar at most per frame step.
    assert!(zoom_in.windows(2).all(|pair| pair[1] - pair[0] <= 1));
    assert!(zoom_out.windows(2).all(|pair| pair[0] - pair[1] <= 1));

    // Rounding visible and offset separately is what used to flicker; this
    // guard fails if the sampling ever goes back to it.
    let naive_flickers = |current: f64, offset: f64, next: f64, rising: bool| {
        let (target_visible, target_offset) = zoom_to_anchor_f64(current, offset, len, next, 0.3);
        let edges = (0..=80)
            .map(|step| {
                let k = step as f64 / 80.0;
                let visible = current + (target_visible - current) * k;
                let offset = offset + (target_offset - offset) * k;
                len as i64 - offset.round() as i64 - visible.round() as i64
            })
            .collect::<Vec<_>>();
        edges.windows(2).any(|pair| {
            if rising {
                pair[1] < pair[0]
            } else {
                pair[1] > pair[0]
            }
        })
    };
    assert!(naive_flickers(300.0, 0.0, 261.0, true));
    assert!(naive_flickers(300.0, 0.0, 345.0, false));
}

#[test]
fn animated_zoom_slides_the_bars_instead_of_jumping_a_slot() {
    // Drawing the rounded window makes every bar step a whole slot whenever
    // the left edge crosses a bar; at a 50-bar zoom that is tens of pixels and
    // reads as a shudder. The layout takes the fractional window instead, so
    // the bars slide.
    let len = 300;
    let bars = (0..len)
        .map(|index| {
            let minutes = index;
            slot_bar(&format!(
                "2026-12-01T{:02}:{:02}:00Z",
                13 + minutes / 60,
                minutes % 60
            ))
        })
        .collect::<Vec<_>>();
    let (from_visible, from_offset) = (50.0, 0.0);
    let (to_visible, to_offset) = zoom_to_anchor_f64(from_visible, from_offset, len, 43.0, 0.3);
    let anchor = len as f64 - from_offset - from_visible + 0.3 * from_visible;
    let watched = anchor.round() as usize + 10;

    let mut seen = Vec::new();
    let mut anchor_x = None;
    for step in 0..=40 {
        let k = step as f64 / 40.0;
        let visible = from_visible + (to_visible - from_visible) * k;
        let offset = from_offset + (to_offset - from_offset) * k;
        let first = len as f64 - offset - visible;
        let start = first.floor().clamp(0.0, len as f64) as usize;
        let end = ((first + visible).ceil() as i64).clamp(0, len as i64) as usize;
        let layout = alpa_chart::layout_with_pads_volume_scale(
            &bars[start..end],
            1_200.0,
            760.0,
            Timeframe::Min5,
            None,
            false,
            None,
            None,
            start as f64 - first,
            (first + visible) - end as f64,
            true,
            alpa_chart::PriceScale::Linear,
        );
        seen.push(layout.candles[watched - start].center_x);
        // The anchored bar keeps its place to within the half slot its own
        // centre sits inside the window.
        let anchored = layout.candles[anchor.round() as usize - start].center_x;
        let first_x = *anchor_x.get_or_insert(anchored);
        assert!((anchored - first_x).abs() < 3.0, "{anchored}");
    }
    assert!(seen.windows(2).all(|pair| pair[1] >= pair[0]), "{seen:?}");
}

#[test]
fn zooming_out_at_the_live_edge_may_open_future_padding() {
    let len = 2_000;
    let next = zoom_window_f64(140.0, 1.15, len);
    let (_, offset) = zoom_to_anchor_f64(140.0, 0.0, len, next, 0.3);
    // Anchoring at a pointer left of centre reveals blank space after the
    // newest bar instead of sliding the data away from the pointer.
    assert!(offset < 0.0, "offset {offset}");
    assert!(offset > -(next - 1.0));
}

#[test]
fn ctrl_zoom_burst_keeps_both_axes_in_lockstep() {
    // Ctrl free zoom scales the manual range by the same factor as the bar
    // window. Scaling the sampled range instead made the price axis fall
    // behind when several notches arrived during one animation.
    let mut visible = 300.0;
    let mut range = (100.0, 200.0);
    let t = 0.4;
    let anchor = price_at_fraction(range, t, false);
    for _ in 0..5 {
        let next = zoom_window_f64(visible, 1.15, 5_000);
        let scale = next / visible;
        range = zoom_price_range(range, anchor, scale, false).expect("range");
        visible = next;
        let span = range.1 - range.0;
        assert!((span / 100.0 - visible / 300.0).abs() < 1e-9, "{range:?}");
        assert!((price_at_fraction(range, t, false) - anchor).abs() < 1e-9);
    }
    assert!(visible > 500.0);
}

#[test]
fn zoom_target_ignores_the_lagging_frame() {
    // The target window is 100 bars with three blank slots after the newest
    // one, but the frame on screen still shows something else. The pointer
    // sits 30% across the plot, so the bar under it is defined by the target.
    let len = 261;
    let before = len as f64 - (-3.0) - 100.0 + 0.3 * 100.0;
    let (visible, offset) = zoom_to_anchor_f64(100.0, -3.0, len, 261.0, 0.3);
    assert_eq!(visible, 261.0);
    let after = len as f64 - offset - visible + 0.3 * visible;
    assert!((after - before).abs() < 1e-9, "{before} became {after}");
}

#[test]
fn a_burst_of_notches_keeps_the_pointer_bar() {
    let len = 2_000;
    let (mut visible, mut offset) = (300.0, 0.0);
    let before = len as f64 - offset - visible + 0.3 * visible;
    for _ in 0..15 {
        let next = zoom_window_f64(visible, 1.15, len);
        let (next_visible, next_offset) = zoom_to_anchor_f64(visible, offset, len, next, 0.3);
        visible = next_visible;
        offset = next_offset;
    }
    assert_eq!(visible, MAX_VISIBLE as f64);
    let after = len as f64 - offset - visible + 0.3 * visible;
    assert!((after - before).abs() < 1e-6, "{before} became {after}");
}

#[test]
fn fractional_anchor_matches_the_integer_helper() {
    for (current, offset, next, cursor) in [
        (300usize, 100i64, 345usize, 150.0),
        (300, 0, 345, 150.0),
        (50, -20, 40, 40.0),
        (50, 0, 60, 25.0),
    ] {
        let (visible, placed) = zoom_to_anchor(current, offset, 1_000, next, cursor);
        let (fractional_visible, fractional_offset) = zoom_to_anchor_f64(
            current as f64,
            offset as f64,
            1_000,
            next as f64,
            cursor / current as f64,
        );
        // The integer helper rounds the left edge first, so compare the window
        // the two produce rather than the offsets, which round at .5 ties.
        let start = 1_000 - placed - visible as i64;
        let fractional_start = (1_000.0 - fractional_offset - fractional_visible).round() as i64;
        assert_eq!(visible, fractional_visible.round() as usize);
        assert_eq!(start, fractional_start);
    }
}

#[test]
fn volume_overlay_shares_price_hit_regions() {
    let bars = vec![slot_bar("2026-12-01T14:30:00Z")];
    let layout_for = |show_volume| {
        alpa_chart::layout_with_pads_volume_scale(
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
            show_volume,
            alpa_chart::PriceScale::Linear,
        )
    };
    let layout = layout_for(true);
    let x = layout.plot.x + 20.0;
    let price_y = (layout.plot.y + layout.volume.y) / 2.0;
    let volume_y = layout.volume.y + layout.volume.h / 2.0;
    assert_eq!(layout.plot.bottom(), layout.volume.bottom());
    assert!(layout.plot.contains(x, volume_y));
    assert!(price_point_contains(&layout, x, price_y));
    assert!(price_point_contains(&layout, x, volume_y));
    assert!(price_axis_contains(
        &layout,
        layout.plot.right() + 2.0,
        price_y
    ));
    assert!(price_axis_contains(
        &layout,
        layout.plot.right() + 2.0,
        volume_y
    ));

    let hidden = layout_for(false);
    assert!(price_point_contains(&hidden, x, hidden.plot.bottom()));
}

fn slot_bar(time: &str) -> alpa_domain::Bar {
    let time = chrono::DateTime::parse_from_rfc3339(time)
        .unwrap()
        .with_timezone(&Utc);
    alpa_domain::Bar {
        time,
        open: Decimal::ONE,
        high: Decimal::ONE,
        low: Decimal::ONE,
        close: Decimal::ONE,
        volume: 0,
        trade_count: None,
        vwap: None,
    }
}

fn slot_clock(timeframe: Timeframe, crypto: bool) -> SeriesClock {
    SeriesClock {
        timeframe,
        crypto,
        replay: false,
    }
}

#[test]
fn blank_slots_extrapolate_intraday_times() {
    let bars = [
        slot_bar("2026-12-01T13:30:00Z"),
        slot_bar("2026-12-01T13:35:00Z"),
    ];
    let clock = slot_clock(Timeframe::Min5, false);
    let at = |index| slot_time(&bars, clock, index).unwrap();
    assert_eq!(
        at(-1),
        Utc.with_ymd_and_hms(2026, 12, 1, 13, 25, 0).unwrap()
    );
    assert_eq!(at(0), bars[0].time);
    assert_eq!(at(1), bars[1].time);
    assert_eq!(at(2), Utc.with_ymd_and_hms(2026, 12, 1, 13, 40, 0).unwrap());
    assert_eq!(slot_of_time(&bars, clock, at(-1)), Some(-1));
    assert_eq!(slot_of_time(&bars, clock, at(2)), Some(2));
    // Each extrapolated time maps back to the slot it came from.
    for index in -4..=6 {
        assert_eq!(slot_of_time(&bars, clock, at(index)), Some(index));
    }
}

#[test]
fn replay_clock_rejects_future_slots_and_times() {
    let bars = [
        slot_bar("2026-12-01T13:30:00Z"),
        slot_bar("2026-12-01T13:35:00Z"),
    ];
    let clock = SeriesClock {
        replay: true,
        ..slot_clock(Timeframe::Min5, false)
    };
    assert_eq!(slot_time(&bars, clock, 1), Some(bars[1].time));
    assert_eq!(slot_time(&bars, clock, 2), None);
    assert!(slot_time(&bars, clock, -1).is_some());
    let future = slot_time(&bars, slot_clock(Timeframe::Min5, false), 2).unwrap();
    assert_eq!(slot_of_time(&bars, clock, future), None);
}

#[test]
fn blank_slots_skip_weekends_on_daily_equity_charts() {
    let bars = [slot_bar("2026-12-04T05:00:00Z")];
    let equity = slot_clock(Timeframe::Day1, false);
    let at = |index| slot_time(&bars, equity, index).unwrap();
    assert_eq!(at(-1), Utc.with_ymd_and_hms(2026, 12, 3, 5, 0, 0).unwrap());
    assert_eq!(at(1), Utc.with_ymd_and_hms(2026, 12, 7, 5, 0, 0).unwrap());
    assert_eq!(at(5), Utc.with_ymd_and_hms(2026, 12, 11, 5, 0, 0).unwrap());
    for index in -6..=6 {
        assert_eq!(slot_of_time(&bars, equity, at(index)), Some(index));
    }

    // Crypto trades through the weekend, so its daily slots step every day.
    let crypto = slot_clock(Timeframe::Day1, true);
    assert_eq!(
        slot_time(&bars, crypto, 1).unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 5, 5, 0, 0).unwrap()
    );

    // Unlimited panning must not overflow chrono or iterate billions of
    // weekdays when a persisted or synthetic offset is extreme.
    assert_eq!(slot_time(&bars, equity, isize::MAX), None);
    assert_eq!(slot_time(&bars, equity, isize::MIN), None);
}

#[test]
fn blank_slots_place_drawings_in_the_padding() {
    let bars = [
        slot_bar("2026-12-01T13:30:00Z"),
        slot_bar("2026-12-01T13:35:00Z"),
        slot_bar("2026-12-01T13:40:00Z"),
    ];
    let layout = alpa_chart::layout_with_pads(
        &bars,
        600.0,
        400.0,
        Timeframe::Min5,
        None,
        false,
        None,
        0,
        3,
    );
    let clock = slot_clock(Timeframe::Min5, false);
    let future = slot_time(&bars, clock, 3).unwrap();
    let x = x_at_time(&bars, &layout, clock, future).unwrap();
    assert!((x - layout.slot_center_x(3)).abs() < 1e-9);
    // A time past the loaded padding does not resolve to a visible slot.
    let far = slot_time(&bars, clock, 12).unwrap();
    assert_eq!(x_at_time(&bars, &layout, clock, far), None);
}

#[test]
fn logarithmic_axis_gestures_are_multiplicative() {
    let active = AxisDrag {
        lo: 100.0,
        hi: 200.0,
        anchor: 150.0,
    };
    let (lo, hi) = axis_scale_range(active, -50.0, 400.0, true).expect("range");
    let factor = (-50.0_f64 / 400.0 * 2.5).exp();
    assert!(((150.0_f64 / lo).ln() - (150.0_f64 / 100.0).ln() * factor).abs() < 1e-9);
    assert!(((hi / 150.0).ln() - (200.0_f64 / 150.0).ln() * factor).abs() < 1e-9);

    let (lo, hi) = pan_price_range((100.0, 200.0), 40.0, 400.0, true).expect("range");
    assert!(((lo / 100.0) - (hi / 200.0)).abs() < 1e-9);

    let range = zoom_price_range((100.0, 200.0), 150.0, 0.9, true).expect("range");
    let back = zoom_price_range(range, 150.0, 1.0 / 0.9, true).expect("range");
    assert!((back.0 - 100.0).abs() < 1e-9);
    assert!((back.1 - 200.0).abs() < 1e-9);
}
