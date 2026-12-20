use super::super::gestures::pan_offset;
use super::super::viewport::{view_slice, window_slice_f64, zoom_to_anchor_f64};

#[test]
fn pan_offsets_are_not_limited_to_one_screen() {
    assert_eq!(pan_offset(100.0, -95.0, 500, 100.0), -119.0);
    assert_eq!(pan_offset(100.0, 495.0, 500, -100.0), 519.0);
}

#[test]
fn zoom_anchoring_also_crosses_the_old_offset_barriers() {
    let (visible, offset) = zoom_to_anchor_f64(50.0, -500.0, 100, 60.0, 0.5);
    assert_eq!(visible, 60.0);
    assert_eq!(offset, -505.0);
}

#[test]
fn blank_padding_adds_up_at_every_offset() {
    for len in [0, 5, 100] {
        for visible in [1, 20, 200] {
            for offset in [-1_000, -20, 0, 20, 1_000] {
                let view = view_slice(len, visible, offset);
                assert_eq!(
                    view.pad_start + view.data_len + view.pad_end,
                    view.visible,
                    "len={len} visible={visible} offset={offset}",
                );
            }
        }
    }
}

#[test]
fn continuous_blank_slices_keep_their_direction_at_multiple_scales() {
    for visible in [20.0, 35.0, 200.0] {
        let future = window_slice_f64(6, 6.0 + visible * 2.0, visible);
        assert_eq!(future.data_len, 0);
        assert_eq!(future.pad_start, 0.0);
        assert_eq!(future.pad_end, visible);
        assert_eq!(future.first, 6.0 + visible * 2.0);

        let past = window_slice_f64(6, -visible * 2.0, visible);
        assert_eq!(past.data_len, 0);
        assert_eq!(past.pad_start, visible);
        assert_eq!(past.pad_end, 0.0);
        assert_eq!(past.first, -visible * 2.0);
    }

    let wide = window_slice_f64(5, -10.0, 20.0);
    assert_eq!(wide.data_len, 5);
    assert_eq!(wide.pad_start, 10.0);
    assert_eq!(wide.pad_end, 5.0);
}

#[test]
fn older_pages_keep_the_newest_relative_viewport_anchored() {
    let before = view_slice(100, 50, 500);
    let after = view_slice(140, 50, 500);
    assert_eq!(after.first - 40, before.first);
    assert_eq!(after.data_len, before.data_len);
    assert_eq!(after.pad_start, before.pad_start);
    assert_eq!(after.pad_end, before.pad_end);
}

#[test]
fn fully_blank_views_keep_their_direction_and_visible_width() {
    let future = view_slice(100, 50, -500);
    assert_eq!(future.start, 100);
    assert_eq!(future.first, 550);
    assert_eq!(future.data_len, 0);
    assert_eq!(future.pad_start, 0);
    assert_eq!(future.pad_end, 50);
    assert_eq!(future.visible, 50);

    let past = view_slice(100, 50, 500);
    assert_eq!(past.start, 0);
    assert_eq!(past.first, -450);
    assert_eq!(past.data_len, 0);
    assert_eq!(past.pad_start, 50);
    assert_eq!(past.pad_end, 0);
    assert_eq!(past.visible, 50);
}
