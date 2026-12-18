use super::*;
use chrono::{TimeDelta, TimeZone};
use rust_decimal::Decimal;
use std::str::FromStr;

fn bar(time: &str, open: f64, high: f64, low: f64, close: f64, volume: u64) -> Bar {
    Bar {
        time: DateTime::parse_from_rfc3339(time)
            .unwrap()
            .with_timezone(&Utc),
        open: Decimal::from_str(&open.to_string()).unwrap(),
        high: Decimal::from_str(&high.to_string()).unwrap(),
        low: Decimal::from_str(&low.to_string()).unwrap(),
        close: Decimal::from_str(&close.to_string()).unwrap(),
        volume,
        trade_count: None,
        vwap: None,
    }
}

fn sample() -> Vec<Bar> {
    vec![
        bar("2025-05-01T13:30:00Z", 100.0, 102.0, 99.0, 101.0, 1000),
        bar("2025-05-01T13:31:00Z", 101.0, 103.0, 100.0, 102.5, 2000),
        bar("2025-05-01T13:32:00Z", 102.5, 104.0, 101.5, 102.0, 1500),
    ]
}

#[test]
fn padded_layout_maps_bars_to_their_slots_and_ignores_blank_space() {
    let layout = layout_with_pads(
        &sample(),
        800.0,
        600.0,
        Timeframe::Min1,
        None,
        false,
        None,
        2,
        3,
    );
    assert_eq!(layout.bar_count, 8);
    assert_eq!(layout.pad_start, 2.0);
    assert_eq!(layout.pad_end, 3.0);
    let slot = layout.slot;
    assert!((layout.candles[0].center_x - (layout.plot.x + 2.5 * slot)).abs() < 1e-9);
    assert_eq!(
        layout.index_at_x(layout.plot.x + 1.5 * slot),
        None,
        "left padding is not a bar"
    );
    assert_eq!(layout.index_at_x(layout.plot.x + 2.5 * slot), Some(0));
    assert_eq!(layout.index_at_x(layout.plot.x + 4.5 * slot), Some(2));
    assert_eq!(
        layout.index_at_x(layout.plot.x + 5.5 * slot),
        None,
        "right padding is not a bar"
    );
}

#[test]
fn padded_layout_resolves_blank_slots_by_offset() {
    let layout = layout_with_pads(
        &sample(),
        800.0,
        600.0,
        Timeframe::Min1,
        None,
        false,
        None,
        2,
        3,
    );
    let slot = layout.slot;
    assert_eq!(layout.slot_at_x(layout.plot.x + 1.5 * slot), Some(1));
    assert_eq!(layout.bar_index_at(layout.plot.x + 1.5 * slot), Some(-1));
    assert_eq!(layout.bar_index_at(layout.plot.x + 2.5 * slot), Some(0));
    assert_eq!(layout.bar_index_at(layout.plot.x + 5.5 * slot), Some(3));
    assert_eq!(layout.bar_index_at(layout.plot.x + 7.5 * slot), Some(5));
    assert!((layout.slot_center_x(0) - (layout.plot.x + 0.5 * slot)).abs() < 1e-9);
    assert!((layout.slot_center_x(7) - layout.candles[2].center_x - 3.0 * slot).abs() < 1e-9);
    assert_eq!(layout.slot_at_x(layout.plot.x - 1.0), None);
    assert_eq!(layout.slot_at_x(layout.plot.right() + 1.0), None);
}

#[test]
fn manual_price_range_overrides_auto_fit() {
    let layout = layout_with_range(
        &sample(),
        800.0,
        600.0,
        Timeframe::Min1,
        Some((50.0, 150.0)),
    );
    assert_eq!(layout.lo, 50.0);
    assert_eq!(layout.hi, 150.0);
    assert!(layout
        .candles
        .iter()
        .all(|candle| { candle.body.y >= layout.plot.y && candle.body.y <= layout.plot.bottom() }));

    let fallback = layout_with_range(
        &sample(),
        800.0,
        600.0,
        Timeframe::Min1,
        Some((150.0, 50.0)),
    );
    assert!(fallback.hi > fallback.lo);
}

#[test]
fn intraday_ticks_snap_to_round_clock_steps() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 1, 9, 30, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let bars = (0..78)
        .map(|index| Bar {
            time: start + TimeDelta::minutes(index * 5),
            open: Decimal::from(100),
            high: Decimal::from(101),
            low: Decimal::from(99),
            close: Decimal::from(100),
            volume: 10,
            trade_count: None,
            vwap: None,
        })
        .collect::<Vec<_>>();
    let layout = layout(&bars, 1_000.0, 600.0, Timeframe::Min5);
    let labels = layout
        .time_ticks
        .iter()
        .map(|tick| tick.label.as_str())
        .collect::<Vec<_>>();
    assert!(labels.iter().all(|label| label.ends_with(":00")));
    assert!(labels.contains(&"10:00"));
    assert!(!labels.contains(&"10:25"));
}

#[test]
fn time_ticks_sit_on_bar_boundaries() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 1, 9, 30, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let bars = (0..78)
        .map(|index| Bar {
            time: start + TimeDelta::minutes(index * 5),
            open: Decimal::from(100),
            high: Decimal::from(101),
            low: Decimal::from(99),
            close: Decimal::from(100),
            volume: 10,
            trade_count: None,
            vwap: None,
        })
        .collect::<Vec<_>>();
    let layout = layout(&bars, 1_000.0, 600.0, Timeframe::Min5);
    let slot = layout.slot;
    for tick in &layout.time_ticks {
        let slots = (tick.x - layout.plot.x) / slot;
        assert!(
            (slots - slots.round()).abs() < 1e-9,
            "a clock line must sit on a bar boundary"
        );
    }
    let ten = layout
        .time_ticks
        .iter()
        .find(|tick| tick.label == "10:00")
        .expect("the 10:00 bar gets a tick");
    assert!((ten.x - (layout.plot.x + 6.0 * slot)).abs() < 1e-9);
}

#[test]
fn day_break_markers_share_the_time_tick_boundary() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 1, 4, 0, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let bars = (0..49)
        .map(|index| Bar {
            time: start + TimeDelta::minutes(index * 30),
            open: Decimal::from(100),
            high: Decimal::from(101),
            low: Decimal::from(99),
            close: Decimal::from(100),
            volume: 10,
            trade_count: None,
            vwap: None,
        })
        .collect::<Vec<_>>();
    let layout = layout(&bars, 1_200.0, 600.0, Timeframe::Min30);
    let slot = layout.slot;
    let marker = layout
        .session_markers
        .iter()
        .find(|marker| marker.label == "Dec 02")
        .expect("the second day starts a new break");
    assert!((marker.x - (layout.plot.x + 48.0 * slot)).abs() < 1e-9);
    let tick = layout
        .time_ticks
        .iter()
        .find(|tick| tick.label == "04:00" && (tick.x - marker.x).abs() < 0.5)
        .expect("the day opens on an even 04:00 clock line");
    assert!((tick.x - marker.x).abs() < 1e-9);
}

#[test]
fn fallback_clock_ticks_anchor_to_the_session_open() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 8, 9, 30, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let bars = (0..21)
        .map(|index| {
            let day = index / 7;
            let hour = index % 7;
            Bar {
                time: start + TimeDelta::days(day) + TimeDelta::hours(hour),
                open: Decimal::from(100),
                high: Decimal::from(101),
                low: Decimal::from(99),
                close: Decimal::from(100),
                volume: 10,
                trade_count: None,
                vwap: None,
            }
        })
        .collect::<Vec<_>>();
    // A view scrolled to 11:30 on the first day used to phase the whole grid
    // to 11:30, hiding the 09:30 session open on the next day.
    let layout = layout(&bars[2..], 700.0, 600.0, Timeframe::Hour1);
    let slot = layout.slot;
    let marker = layout
        .session_markers
        .iter()
        .find(|marker| marker.label == "Dec 09")
        .expect("the second day starts a new break");
    assert!((marker.x - (layout.plot.x + 5.0 * slot)).abs() < 1e-9);
    let tick = layout
        .time_ticks
        .iter()
        .find(|tick| tick.label == "09:30" && (tick.x - marker.x).abs() < 0.5)
        .expect("the session open gets a clock tick even when the view starts mid-session");
    assert!((tick.x - marker.x).abs() < 1e-9);
}

#[test]
fn session_anchor_ignores_a_day_with_a_missing_open() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 7, 9, 30, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let mut bars = Vec::new();
    // The first two days open at 09:30; the third is missing its opening bar.
    for day in 0..2 {
        for hour in 0..7 {
            bars.push(Bar {
                time: start + TimeDelta::days(day) + TimeDelta::hours(hour),
                open: Decimal::from(100),
                high: Decimal::from(101),
                low: Decimal::from(99),
                close: Decimal::from(100),
                volume: 10,
                trade_count: None,
                vwap: None,
            });
        }
    }
    for hour in 1..5 {
        bars.push(Bar {
            time: start + TimeDelta::days(2) + TimeDelta::hours(hour),
            open: Decimal::from(100),
            high: Decimal::from(101),
            low: Decimal::from(99),
            close: Decimal::from(100),
            volume: 10,
            trade_count: None,
            vwap: None,
        });
    }
    // A view that starts mid-session still anchors to 09:30, and the gapped
    // day's 10:30 cannot drag the whole grid away from the other breaks.
    assert_eq!(session_anchor(&bars[2..]), 9 * 3_600 + 30 * 60);
}

#[test]
fn fallback_clock_ticks_anchor_to_the_extended_session_open() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 1, 4, 0, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let bars = (0..32)
        .map(|index| {
            let day = index / 16;
            let hour = index % 16;
            Bar {
                time: start + TimeDelta::days(day) + TimeDelta::hours(hour),
                open: Decimal::from(100),
                high: Decimal::from(101),
                low: Decimal::from(99),
                close: Decimal::from(100),
                volume: 10,
                trade_count: None,
                vwap: None,
            }
        })
        .collect::<Vec<_>>();
    // Extended-hours data opens at 04:00. A view that starts at 11:00 must
    // still put the next day's 04:00 break on the clock grid.
    let layout = layout(&bars[7..], 800.0, 600.0, Timeframe::Hour1);
    let slot = layout.slot;
    let marker = layout
        .session_markers
        .iter()
        .find(|marker| marker.label == "Dec 02")
        .expect("the second day starts a new break");
    assert!((marker.x - (layout.plot.x + 9.0 * slot)).abs() < 1e-9);
    let tick = layout
        .time_ticks
        .iter()
        .find(|tick| tick.label == "04:00" && (tick.x - marker.x).abs() < 0.5)
        .expect("the extended session open gets a clock tick");
    assert!((tick.x - marker.x).abs() < 1e-9);
}

#[test]
fn hourly_ticks_anchor_to_half_past_bars() {
    let start = New_York
        .with_ymd_and_hms(2026, 12, 1, 9, 30, 0)
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let bars = (0..20)
        .map(|index| Bar {
            time: start + TimeDelta::hours(index),
            open: Decimal::from(100),
            high: Decimal::from(101),
            low: Decimal::from(99),
            close: Decimal::from(100),
            volume: 10,
            trade_count: None,
            vwap: None,
        })
        .collect::<Vec<_>>();
    let layout = layout(&bars, 1_000.0, 600.0, Timeframe::Hour1);
    let labels = layout
        .time_ticks
        .iter()
        .map(|tick| tick.label.as_str())
        .collect::<Vec<_>>();
    assert!(labels.iter().all(|label| label.ends_with(":30")));
    assert!(labels.contains(&"10:30") || labels.contains(&"11:30"));
}

#[test]
fn candle_centres_are_evenly_spaced() {
    let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
    let centres: Vec<f64> = layout
        .candles
        .iter()
        .map(|candle| candle.center_x)
        .collect();
    assert_eq!(centres.len(), 3);
    let gap = centres[1] - centres[0];
    assert!((centres[2] - centres[1] - gap).abs() < 1e-9);
    assert!(centres[0] > layout.plot.x);
    assert!(centres[2] < layout.plot.right());
}

#[test]
fn price_range_contains_extremes_with_padding() {
    let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
    assert!(layout.lo < 99.0);
    assert!(layout.hi > 104.0);
    for tick in &layout.price_ticks {
        assert!(tick.price >= layout.lo && tick.price <= layout.hi);
        assert!(tick.y >= layout.plot.y - 0.001);
        assert!(tick.y <= layout.plot.bottom() + 0.001);
    }
}

#[test]
fn live_mark_extends_the_automatic_price_range() {
    let layout = layout_with_range_sessions_and_mark(
        &sample(),
        800.0,
        600.0,
        Timeframe::Min1,
        None,
        true,
        Some(120.0),
    );
    assert!(layout.hi > 120.0);
    assert!(layout.price_to_y(120.0) < layout.plot.bottom());

    // A manual range is a minimum window: it keeps the user's spread but
    // grows so the mark and the bars stay inside the pane.
    let manual = layout_with_range_sessions_and_mark(
        &sample(),
        800.0,
        600.0,
        Timeframe::Min1,
        Some((90.0, 110.0)),
        true,
        Some(120.0),
    );
    assert!(manual.lo <= 90.0, "lo {}", manual.lo);
    assert!(manual.hi > 120.0, "hi {}", manual.hi);
}

#[test]
fn hiding_volume_preserves_the_full_height_price_canvas() {
    let bars = sample();
    let wide = layout_with_pads_volume(
        &bars,
        900.0,
        600.0,
        Timeframe::Day1,
        None,
        true,
        None,
        0,
        0,
        true,
    );
    let tall = layout_with_pads_volume(
        &bars,
        900.0,
        600.0,
        Timeframe::Day1,
        None,
        true,
        None,
        0,
        0,
        false,
    );
    assert_eq!(tall.volume.h, 0.0);
    assert!(tall.volume_bars.is_empty());
    assert_eq!(tall.plot, wide.plot);
    assert_eq!(tall.plot.bottom(), tall.volume.y);
}

#[test]
fn volume_overlays_the_full_height_price_canvas() {
    let bars = sample();
    let layout = layout(&bars, 800.0, 600.0, Timeframe::Min1);
    let full_height = 600.0 - TOP - BOTTOM;
    assert_eq!(layout.plot.h, full_height);
    assert_eq!(layout.plot.bottom(), layout.volume.bottom());
    assert_eq!(layout.volume.y, layout.plot.bottom() - layout.volume.h);
    assert!(layout
        .plot
        .contains(layout.volume.x + 1.0, layout.volume.y + 1.0));
}

#[test]
fn volume_bars_fit_inside_the_volume_pane() {
    let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
    for volume in &layout.volume_bars {
        assert!(volume.rect.y >= layout.volume.y - 0.001);
        assert!(volume.rect.bottom() <= layout.volume.bottom() + 0.001);
        assert!(volume.rect.h >= 1.0);
    }
    assert!(layout.volume_bars[1].rect.h > layout.volume_bars[0].rect.h);
}

#[test]
fn newest_bar_fills_the_plot_to_the_price_axis() {
    let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
    let last = layout.candles.last().expect("candles");
    assert!(last.body.right() < layout.plot.right());
    assert!(last.body.right() > layout.plot.right() - layout.slot);
    assert_eq!(
        layout.index_at(layout.plot.right() - 4.0, 100.0),
        Some(last.index)
    );
    assert_eq!(
        layout.index_at(last.center_x, last.body.y + last.body.h / 2.0),
        Some(last.index)
    );
}

#[test]
fn hit_test_maps_x_to_index() {
    let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
    for candle in &layout.candles {
        let y = candle.body.y + candle.body.h / 2.0;
        assert_eq!(layout.index_at(candle.center_x, y), Some(candle.index));
    }
    assert_eq!(layout.index_at(0.0, 0.0), None);
    assert_eq!(layout.index_at(799.0, 10.0), None);
}

#[test]
fn layouts_extended_hour_session_bands() {
    let bars = vec![
        bar("2025-05-01T12:00:00Z", 100.0, 101.0, 99.0, 100.5, 10),
        bar("2025-05-01T13:30:00Z", 100.5, 102.0, 100.0, 101.5, 20),
        bar("2025-05-01T21:00:00Z", 101.5, 103.0, 101.0, 102.5, 30),
    ];
    let layout = layout(&bars, 800.0, 600.0, Timeframe::Min5);
    assert_eq!(layout.sessions[0], MarketSession::PreMarket);
    assert_eq!(layout.sessions[1], MarketSession::Regular);
    assert_eq!(layout.sessions[2], MarketSession::AfterHours);
    assert_eq!(layout.session_bands.len(), 3);
    assert!(layout.session_markers.len() >= 2);
}

#[test]
fn early_close_bars_use_short_sessions() {
    let bars = vec![
        bar("2024-11-29T17:00:00Z", 100.0, 101.0, 99.0, 100.5, 10),
        bar("2024-11-29T18:30:00Z", 100.5, 102.0, 100.0, 101.5, 20),
        bar("2024-11-29T22:30:00Z", 101.5, 103.0, 101.0, 102.5, 30),
    ];
    let layout = layout(&bars, 800.0, 600.0, Timeframe::Min5);
    assert_eq!(layout.sessions[0], MarketSession::Regular);
    assert_eq!(layout.sessions[1], MarketSession::AfterHours);
    assert_eq!(layout.sessions[2], MarketSession::Closed);
    assert_eq!(layout.session_bands.len(), 2);
}

#[test]
fn holiday_bars_have_no_session_bands() {
    let bars = vec![bar("2026-11-26T15:00:00Z", 100.0, 101.0, 99.0, 100.5, 10)];
    let layout = layout(&bars, 800.0, 600.0, Timeframe::Min5);
    assert_eq!(layout.sessions, vec![MarketSession::Closed]);
    assert!(layout.session_bands.is_empty());
}

#[test]
fn session_annotation_can_be_disabled_for_crypto() {
    let bars = vec![bar("2025-05-01T12:00:00Z", 100.0, 101.0, 99.0, 100.5, 10)];
    let layout = layout_with_range_sessions(&bars, 800.0, 600.0, Timeframe::Min5, None, false);
    assert!(layout.sessions.is_empty());
    assert!(layout.session_bands.is_empty());
    assert!(layout.session_markers.is_empty());
}

#[test]
fn empty_bars_are_safe() {
    let layout = layout(&[], 800.0, 600.0, Timeframe::Day1);
    assert!(layout.candles.is_empty());
    assert!(layout.price_ticks.is_empty());
    assert_eq!(layout.index_at(100.0, 100.0), None);
}

#[test]
fn nice_steps_are_round() {
    assert!((nice_step(0.83) - 1.0).abs() < 1e-9);
    assert!((nice_step(1.6) - 2.0).abs() < 1e-9);
    assert!((nice_step(2.3) - 2.5).abs() < 1e-9);
    assert!((nice_step(4.0) - 5.0).abs() < 1e-9);
    assert!((nice_step(7.0) - 10.0).abs() < 1e-9);
    assert!((nice_step(0.031) - 0.05).abs() < 1e-9);
}

#[test]
fn y_axis_round_trips() {
    let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
    for price in [layout.lo, 100.0, 101.5, layout.hi] {
        let y = layout.price_to_y(price);
        let back = layout.y_to_price(y);
        assert!((back - price).abs() < 1e-6);
    }
}

#[test]
fn labels_use_new_york_time() {
    // 13:30 UTC is 09:30 EDT.
    let time = DateTime::parse_from_rfc3339("2025-05-01T13:30:00Z")
        .unwrap()
        .with_timezone(&Utc);
    assert_eq!(time_label(time, Timeframe::Min1), "09:30");
    assert_eq!(time_label(time, Timeframe::Day1), "May 01");
}

#[test]
fn volume_formatting() {
    assert_eq!(format_volume(999), "999");
    assert_eq!(format_volume(1500), "1.5K");
    assert_eq!(format_volume(2_400_000), "2.4M");
}

#[test]
fn overlay_bounds_join_the_automatic_range() {
    let bars = vec![
        bar("2025-05-01T13:30:00Z", 100.0, 120.0, 90.0, 110.0, 1_000),
        bar("2025-05-01T13:31:00Z", 110.0, 130.0, 105.0, 125.0, 1_000),
    ];
    let layout = layout_with_pads_volume_scale(
        &bars,
        800.0,
        600.0,
        Timeframe::Min1,
        None,
        false,
        None,
        Some((60.0, 200.0)),
        0.0,
        0.0,
        true,
        PriceScale::Linear,
        true,
    );
    // The cloud reaching below the lowest low and above the highest high is
    // padded with the bars instead of being clipped at the pane edge.
    assert!(layout.lo < 60.0, "lo {}", layout.lo);
    assert!(layout.hi > 200.0, "hi {}", layout.hi);
    assert!(
        layout.lo > 40.0 && layout.hi < 240.0,
        "{}..{}",
        layout.lo,
        layout.hi
    );
}

#[test]
fn manual_range_is_a_minimum_window() {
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
        true,
    );
    assert!(narrow.lo < 90.0, "narrow lo {}", narrow.lo);
    assert!(narrow.hi > 120.0, "narrow hi {}", narrow.hi);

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
        true,
    );
    assert!((wide.lo - 10.0).abs() < 1e-9);
    assert!((wide.hi - 1_000.0).abs() < 1e-9);
}

#[test]
fn a_direct_price_drag_keeps_its_exact_range() {
    let bars = vec![bar(
        "2025-05-01T13:30:00Z",
        100.0,
        120.0,
        90.0,
        110.0,
        1_000,
    )];
    let cropped = layout_with_pads_volume_scale(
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
        false,
    );
    // The drag moved the range above the data; nothing pulls it back.
    assert_eq!((cropped.lo, cropped.hi), (400.0, 500.0));
    assert!(cropped.price_to_y(110.0) > cropped.plot.bottom());
    assert!(cropped.price_to_y(90.0) > cropped.plot.bottom());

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
        false,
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
        true,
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

#[test]
fn zoom_price_range_keeps_the_anchor_fraction() {
    let range = (100.0, 200.0);
    let anchor = 140.0;
    let fraction = (range.1 - anchor) / (range.1 - range.0);
    for scale in [0.5, 0.87, 1.0, 1.15, 2.0] {
        let (lo, hi) = zoom_price_range(range, anchor, scale, false).expect("range");
        assert!(((hi - lo) - (range.1 - range.0) * scale).abs() < 1e-9);
        assert!(((hi - anchor) / (hi - lo) - fraction).abs() < 1e-9);
    }
    assert_eq!(zoom_price_range(range, anchor, 0.0, false), None);
    assert_eq!(zoom_price_range((200.0, 100.0), anchor, 1.0, false), None);
}

#[test]
fn log_zoom_price_range_scales_geometrically() {
    let range: (f64, f64) = (10.0, 1_000.0);
    let anchor: f64 = 100.0;
    let fraction = (range.1.ln() - anchor.ln()) / (range.1.ln() - range.0.ln());
    let (lo, hi) = zoom_price_range(range, anchor, 2.0, true).expect("range");
    assert!((hi / lo - 10_000.0).abs() < 1e-6);
    assert!(((hi.ln() - anchor.ln()) / (hi.ln() - lo.ln()) - fraction).abs() < 1e-9);
}
