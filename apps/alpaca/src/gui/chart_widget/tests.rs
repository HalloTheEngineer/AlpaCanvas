use super::*;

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
fn zoom_clamps_to_the_loaded_data() {
    assert_eq!(zoom_window(600, 0.87, 100), 87);
    assert_eq!(zoom_window(600, 1.15, 100), 100);
    assert_eq!(zoom_window(140, 0.87, 100), 87);
    assert_eq!(zoom_window(5, 0.87, 5), 5);
    assert_eq!(zoom_window(300, 0.87, 0), 300);
}

#[test]
fn zoom_keeps_the_normal_floor_and_ceiling() {
    assert_eq!(zoom_window(20, 0.87, 1_000), 20);
    assert_eq!(zoom_window(20, 1.15, 1_000), 23);
    assert_eq!(zoom_window(590, 1.15, 5_000), MAX_VISIBLE);
}

#[test]
fn axis_drag_scales_around_the_pointer_anchor() {
    let active = AxisDrag {
        lo: 100.0,
        hi: 200.0,
        anchor: 150.0,
    };
    let (lo, hi) = axis_scale_range(active, -50.0, 400.0).expect("range");
    assert!(lo < 150.0 && hi > 150.0);
    assert!(hi - lo < 100.0);

    let (lo, hi) = axis_scale_range(active, 50.0, 400.0).expect("range");
    assert!(hi - lo > 100.0);

    assert!(axis_scale_range(active, f64::NAN, 400.0).is_none());
}

#[test]
fn vertical_drag_pans_the_manual_price_range() {
    let (lo, hi) = pan_price_range((100.0, 200.0), 40.0, 400.0).expect("range");
    assert!((lo - 110.0).abs() < 1e-9);
    assert!((hi - 210.0).abs() < 1e-9);

    let (lo, hi) = pan_price_range((100.0, 200.0), -40.0, 400.0).expect("range");
    assert!((lo - 90.0).abs() < 1e-9);
    assert!((hi - 190.0).abs() < 1e-9);

    assert!(pan_price_range((100.0, 100.0), 10.0, 400.0).is_none());
    assert!(pan_price_range((100.0, 200.0), f64::NAN, 400.0).is_none());
    assert!(pan_price_range((100.0, 200.0), 10.0, 0.0).is_none());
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
    assert_eq!(max_offset(260, 260), 0);
    assert_eq!(max_offset(10, 20), 0);
    assert_eq!(max_offset(300, 140), 160);
}
