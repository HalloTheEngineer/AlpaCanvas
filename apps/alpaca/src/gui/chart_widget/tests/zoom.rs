use super::super::viewport::zoom_to_anchor_f64;
use super::super::*;

#[test]
fn zoom_preserves_the_window_when_it_exceeds_the_loaded_data() {
    assert_eq!(zoom_window(600, 0.87, 100), 522);
    assert_eq!(zoom_window(600, 1.15, 100), 690);
    assert_eq!(zoom_window(140, 0.87, 100), 122);
    assert_eq!(zoom_window(5, 0.87, 5), 5);
    assert_eq!(zoom_window(300, 0.87, 0), 300);
}

#[test]
fn short_series_zoom_is_gradual_and_reversible() {
    let len = 5;
    let initial = fit_window(len) as f64;
    let next = zoom_window_f64(initial, scroll_zoom_factor(-1.0), len);
    assert!(next < initial);
    assert!(
        next > len as f64,
        "one wheel step jumped from {initial} to {next} with only {len} bars loaded"
    );

    let (visible, offset) = zoom_to_anchor_f64(initial, 0.0, len, next, 0.5);
    assert!((visible - next).abs() < f64::EPSILON);
    let back = zoom_window_f64(visible, scroll_zoom_factor(1.0), len);
    let (visible, _) = zoom_to_anchor_f64(visible, offset, len, back, 0.5);
    assert!((visible - initial).abs() < 1e-9);
}

#[test]
fn short_series_zoom_out_uses_blank_padding() {
    let len = 5;
    let (mut visible, mut offset) = (len as f64, 0.0);
    for _ in 0..3 {
        let next = zoom_window_f64(visible, scroll_zoom_factor(1.0), len);
        let (next_visible, next_offset) = zoom_to_anchor_f64(visible, offset, len, next, 0.5);
        assert!(next_visible > visible);
        visible = next_visible;
        offset = next_offset;
    }

    assert!(visible > len as f64);
    assert_eq!(zoom_window_f64(1_900.0, 1.15, len), MAX_VISIBLE as f64);
    let view = view_slice(len, visible.round() as usize, offset.round() as i64);
    assert_eq!(view.visible, visible.round() as usize);
    assert!(view.visible > len);
    assert_eq!(view.data_len, len);
    assert!(view.pad_start + view.pad_end > 0);
}
