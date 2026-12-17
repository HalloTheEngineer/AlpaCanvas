//! TradingView's heatmap colour buckets.
//!
//! The stock heatmap uses seven flat colours, not a gradient. Auto mode picks
//! the bucket edges from the visible moves: the 95th percentile of the
//! magnitudes is snapped to a round step and split into three ranges per side
//! around a neutral middle. Manual mode derives the same seven buckets from a
//! fixed outer percentage.

/// Steps TradingView snaps the 95th percentile to, in percent.
const STEPS: [f64; 16] = [
    0.3, 0.6, 0.9, 1.2, 1.5, 3.0, 3.5, 6.5, 8.0, 9.5, 15.5, 30.5, 45.5, 60.5, 75.5, 90.5,
];

/// Below this effective extremum TradingView uses evenly spaced buckets.
const SYMMETRIC_LIMIT: f64 = 3.25;

/// Seven colour buckets matching TradingView's heatmap scale.
///
/// Bucket 3 is neutral. Buckets 0-2 are the strongest, medium, and mild losses;
/// 4-6 are the mild, medium, and strongest gains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatmapScale {
    /// Positive cut-offs for the mild, medium, and strong buckets.
    edges: [f64; 3],
    /// Positive bucket centres, used as the legend labels.
    centers: [f64; 3],
}

impl HeatmapScale {
    /// The buckets for a fixed outer percentage: the last legend label is
    /// `limit`, the neutral band is `limit / 6`, and each bucket spans a third
    /// of `limit`.
    pub fn fixed(limit: f64) -> Self {
        let limit = if limit.is_finite() && limit > 0.0 {
            limit
        } else {
            3.0
        };
        let step = limit / 3.0;
        Self {
            edges: [step / 2.0, 3.0 * step / 2.0, 5.0 * step / 2.0],
            centers: [step, 2.0 * step, limit],
        }
    }

    /// Buckets derived from the values on the map, as TradingView does.
    pub fn auto(values: impl IntoIterator<Item = f64>) -> Self {
        let mut magnitudes: Vec<f64> = values
            .into_iter()
            .filter(|value| value.is_finite())
            .map(f64::abs)
            .collect();
        let extremum = effective_extremum(&mut magnitudes);
        let step = nearest_step(extremum);
        if extremum <= SYMMETRIC_LIMIT {
            let width = step / 3.0;
            Self {
                edges: [width / 2.0, 3.0 * width / 2.0, 5.0 * width / 2.0],
                centers: [width, 2.0 * width, step],
            }
        } else {
            let width = (step - 0.5) / 3.0;
            Self {
                edges: [0.5, 0.5 + width, 0.5 + 2.0 * width],
                centers: [0.5 + width / 2.0, 0.5 + 1.5 * width, 0.5 + 2.5 * width],
            }
        }
    }

    /// Bucket index for a percentage move; missing values land on neutral.
    pub fn index(&self, value: f64) -> usize {
        if !value.is_finite() {
            return 3;
        }
        if value < -self.edges[2] {
            0
        } else if value < -self.edges[1] {
            1
        } else if value < -self.edges[0] {
            2
        } else if value < self.edges[0] {
            3
        } else if value < self.edges[1] {
            4
        } else if value < self.edges[2] {
            5
        } else {
            6
        }
    }

    /// Positive cut-offs for the mild, medium, and strong buckets.
    pub fn edges(&self) -> [f64; 3] {
        self.edges
    }

    /// Positive bucket centres, in percent.
    pub fn centers(&self) -> [f64; 3] {
        self.centers
    }
}

/// TradingView's effective extremum: the 95th percentile of the magnitudes,
/// or the maximum when there are at most ten values.
fn effective_extremum(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    if values.len() <= 10 {
        return values.iter().copied().fold(0.0, f64::max);
    }
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let index = ((values.len() as f64 * 0.95).floor() as usize).saturating_sub(1);
    values[index.min(values.len() - 1)]
}

/// Nearest step in TradingView's list; ties go to the larger step.
fn nearest_step(value: f64) -> f64 {
    let mut best = STEPS[0];
    let mut distance = f64::INFINITY;
    for step in STEPS {
        let next = (step - value).abs();
        if next <= distance {
            best = step;
            distance = next;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(left: [f64; 3], right: [f64; 3]) {
        for (left, right) in left.into_iter().zip(right) {
            assert!((left - right).abs() < 1e-9, "{left} != {right}");
        }
    }

    #[test]
    fn fixed_buckets_split_the_limit_into_thirds() {
        let scale = HeatmapScale::fixed(3.0);
        assert_close(scale.edges(), [0.5, 1.5, 2.5]);
        assert_close(scale.centers(), [1.0, 2.0, 3.0]);
        assert_eq!(scale.index(0.0), 3);
        assert_eq!(scale.index(-0.5), 3);
        assert_eq!(scale.index(0.5), 4);
        assert_eq!(scale.index(-1.0), 2);
        assert_eq!(scale.index(3.0), 6);
        assert_eq!(scale.index(-9.0), 0);
    }

    #[test]
    fn auto_matches_tradingsview_on_a_volatile_day() {
        let mut values: Vec<f64> = (1..=94).map(|index| f64::from(index) * 0.01).collect();
        values.extend(std::iter::repeat_n(6.0, 6));
        let scale = HeatmapScale::auto(values);
        assert_close(scale.edges(), [0.5, 2.5, 4.5]);
        assert_close(scale.centers(), [1.5, 3.5, 5.5]);
        assert_eq!(scale.index(0.4), 3);
        assert_eq!(scale.index(0.5), 4);
        assert_eq!(scale.index(2.5), 5);
        assert_eq!(scale.index(4.5), 6);
        // Bucket ranges are upper-exclusive, so the exact edge lands in the
        // next bucket on the way down but stays in the last one on the way up.
        assert_eq!(scale.index(-4.5), 1);
        assert_eq!(scale.index(-4.6), 0);
    }

    #[test]
    fn auto_scales_to_year_long_moves() {
        let values = (1..=80).map(f64::from);
        let scale = HeatmapScale::auto(values);
        assert_close(scale.centers(), [13.0, 38.0, 63.0]);
        assert_close(scale.edges(), [0.5, 25.5, 50.5]);
    }

    #[test]
    fn auto_uses_even_buckets_when_the_map_is_calm() {
        let values = (1..=40).map(|index| f64::from(index) * 0.05);
        let scale = HeatmapScale::auto(values);
        assert_close(scale.edges(), [0.25, 0.75, 1.25]);
        assert_close(scale.centers(), [0.5, 1.0, 1.5]);
    }

    #[test]
    fn auto_handles_empty_and_flat_maps() {
        let scale = HeatmapScale::auto(std::iter::empty());
        assert_close(scale.centers(), [0.1, 0.2, 0.3]);
        let scale = HeatmapScale::auto([0.0, 0.0, f64::NAN, f64::INFINITY]);
        assert_close(scale.centers(), [0.1, 0.2, 0.3]);
    }

    #[test]
    fn auto_ignores_non_finite_values() {
        let mut values: Vec<f64> = (1..=80).map(f64::from).collect();
        values.extend([f64::NAN, f64::INFINITY, f64::NEG_INFINITY]);
        let scale = HeatmapScale::auto(values);
        assert_close(scale.centers(), [13.0, 38.0, 63.0]);
    }
}
