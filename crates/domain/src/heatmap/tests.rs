use super::*;

fn tile(
    change: Option<f64>,
    week: Option<f64>,
    month: Option<f64>,
    ytd: Option<f64>,
) -> HeatmapTile {
    HeatmapTile {
        change,
        change_week: week,
        change_month: month,
        change_ytd: ytd,
        ..HeatmapTile::default()
    }
}

#[test]
fn squarify_single_item_fills_the_rect() {
    let rects = squarify(&[5.0], 120.0, 80.0);
    let rect = rects[0].expect("one rect");
    assert!((rect.x - 0.0).abs() < 1e-9);
    assert!((rect.y - 0.0).abs() < 1e-9);
    assert!((rect.width - 120.0).abs() < 1e-9);
    assert!((rect.height - 80.0).abs() < 1e-9);
}

#[test]
fn squarify_rejects_empty_and_invalid_weights() {
    assert!(squarify(&[], 100.0, 100.0).is_empty());
    let rects = squarify(&[0.0, -1.0, f64::NAN, f64::INFINITY], 100.0, 100.0);
    assert!(rects.iter().all(Option::is_none));
    assert!(squarify(&[1.0], 0.0, 100.0)[0].is_none());
    assert!(squarify(&[1.0], 100.0, f64::NAN)[0].is_none());
}

#[test]
fn squarify_places_each_positive_weight_once() {
    let weights = [7.0, 3.0, 2.0, 1.0, 1.0, 0.0];
    let rects = squarify(&weights, 400.0, 300.0);
    assert_eq!(rects.len(), weights.len());
    assert!(rects[5].is_none());
    for rect in rects.iter().take(5) {
        let rect = rect.expect("positive weight placed");
        assert!(rect.width > 0.0);
        assert!(rect.height > 0.0);
    }
}

#[test]
fn squarify_stays_in_bounds_and_does_not_overlap() {
    let weights = [10.0, 8.0, 6.0, 4.0, 3.0, 2.0, 1.0, 1.0, 1.0, 1.0];
    let (width, height) = (640.0, 360.0);
    let rects = squarify(&weights, width, height)
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    for rect in &rects {
        assert!(rect.x >= -1e-6, "{rect:?}");
        assert!(rect.y >= -1e-6, "{rect:?}");
        assert!(rect.right() <= width + 1e-6, "{rect:?}");
        assert!(rect.bottom() <= height + 1e-6, "{rect:?}");
    }
    for (index, a) in rects.iter().enumerate() {
        let area = a.area();
        assert!(area > 0.0);
        for b in rects.iter().skip(index + 1) {
            let overlap = (a.right().min(b.right()) - a.x.max(b.x)).max(0.0)
                * (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
            assert!(overlap < 1e-6, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn squarify_areas_follow_weights() {
    let weights = [9.0, 4.0, 1.0];
    let rects = squarify(&weights, 300.0, 200.0)
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let areas = rects.iter().map(|rect| rect.area()).collect::<Vec<_>>();
    assert!(areas[0] > areas[1]);
    assert!(areas[1] > areas[2]);
    let total: f64 = areas.iter().sum();
    assert!((total - 300.0 * 200.0).abs() < 1e-6, "{total}");
}

#[test]
fn squarify_handles_a_long_tail() {
    let mut weights = vec![100.0];
    weights.extend(std::iter::repeat_n(1.0, 400));
    let rects = squarify(&weights, 800.0, 400.0);
    assert_eq!(rects.iter().flatten().count(), weights.len());
    let total: f64 = rects.iter().flatten().map(|rect| rect.area()).sum();
    assert!((total - 800.0 * 400.0).abs() < 1e-6, "{total}");
}

#[test]
fn color_intensity_clamps_and_ignores_bad_values() {
    assert_eq!(color_intensity(Some(3.0), 3.0), Some(1.0));
    assert_eq!(color_intensity(Some(-6.0), 3.0), Some(-1.0));
    assert_eq!(color_intensity(Some(0.0), 3.0), Some(0.0));
    assert_eq!(color_intensity(None, 3.0), None);
    assert_eq!(color_intensity(Some(f64::NAN), 3.0), None);
    assert_eq!(color_intensity(Some(1.0), 0.0), None);
}

#[test]
fn metrics_read_the_matching_field() {
    let tile = tile(Some(-1.0), Some(2.0), Some(3.0), Some(4.0));
    assert_eq!(HeatmapMetric::Day.value(&tile), Some(-1.0));
    assert_eq!(HeatmapMetric::Week.value(&tile), Some(2.0));
    assert_eq!(HeatmapMetric::Month.value(&tile), Some(3.0));
    assert_eq!(HeatmapMetric::YearToDate.value(&tile), Some(4.0));
    assert_eq!(HeatmapMetric::OpenPnl.value(&tile), None);
    assert_eq!(HeatmapMetric::parse("1w"), Some(HeatmapMetric::Week));
    assert_eq!(HeatmapMetric::parse("YTD"), Some(HeatmapMetric::YearToDate));
    assert_eq!(HeatmapMetric::parse("nope"), None);
}

#[test]
fn weights_fall_back_to_equal_when_sizes_are_missing() {
    let data = HeatmapData {
        tiles: vec![HeatmapTile::default(), HeatmapTile::default()],
        total: 2,
        missing: Vec::new(),
    };
    assert_eq!(data.weights(false), vec![1.0, 1.0]);
    assert_eq!(data.weights(true), vec![1.0, 1.0]);
    let data = HeatmapData {
        tiles: vec![
            HeatmapTile {
                size: 10.0,
                ..HeatmapTile::default()
            },
            HeatmapTile {
                size: f64::NAN,
                ..HeatmapTile::default()
            },
        ],
        total: 2,
        missing: Vec::new(),
    };
    assert_eq!(data.weights(false), vec![10.0, 0.5]);
}

#[test]
fn truncation_tracks_reported_totals() {
    let data = HeatmapData {
        tiles: vec![HeatmapTile::default()],
        total: 3,
        missing: Vec::new(),
    };
    assert!(data.truncated());
    assert!(!data.is_empty());
}
