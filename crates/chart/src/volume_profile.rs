//! Volume-at-price calculations for visible and fixed chart ranges.
//!
//! OHLCV bars do not contain tick-level volume. Each bar's volume is therefore
//! prorated across the price rows overlapped by its high-low range. Visible
//! ranges can clip that volume at their price bounds; fixed ranges derive
//! bounds from all selected bars and conserve their full volume.

use alpa_domain::Bar;
use chrono::{DateTime, Utc};

pub const MAX_PROFILE_ROWS: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProfileRow {
    pub low: f64,
    pub high: f64,
    pub center: f64,
    pub volume: f64,
    pub up_volume: f64,
    pub down_volume: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolumeProfile {
    pub rows: Vec<ProfileRow>,
    pub low: f64,
    pub high: f64,
    pub poc: usize,
    pub value_area_start: usize,
    pub value_area_end: usize,
    pub total_volume: f64,
    pub max_row_volume: f64,
}

impl VolumeProfile {
    pub fn poc_price(&self) -> f64 {
        self.rows[self.poc].center
    }

    pub fn value_area_low(&self) -> f64 {
        self.rows[self.value_area_start].low
    }

    pub fn value_area_high(&self) -> f64 {
        self.rows[self.value_area_end].high
    }

    pub fn row_at_price(&self, price: f64) -> Option<&ProfileRow> {
        if !price.is_finite() || price < self.low || price > self.high {
            return None;
        }
        if self.low == self.high {
            return (price == self.low).then(|| &self.rows[0]);
        }
        let width = (self.high - self.low) / self.rows.len() as f64;
        let index = ((price - self.low) / width).floor() as isize;
        let index = index.clamp(0, self.rows.len() as isize - 1) as usize;
        self.rows.get(index)
    }
}

/// Compute a profile over explicit price bounds.
///
/// Volume outside low..=high is excluded. The value-area percentage must be
/// in 1..=100, and row_count must be in 1..=MAX_PROFILE_ROWS.
pub fn compute(
    bars: &[Bar],
    row_count: usize,
    low: f64,
    high: f64,
    value_area_percent: f64,
) -> Option<VolumeProfile> {
    compute_inner(bars.iter(), row_count, low, high, value_area_percent)
}

/// Compute an inclusive time range, deriving price bounds from its bars.
pub fn compute_fixed(
    bars: &[Bar],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    row_count: usize,
    value_area_percent: f64,
) -> Option<VolumeProfile> {
    let (start, end) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let selected = bars
        .iter()
        .filter(|bar| bar.time >= start && bar.time <= end)
        .collect::<Vec<_>>();
    let low = selected
        .iter()
        .map(|bar| crate::to_f64(bar.low))
        .fold(f64::INFINITY, f64::min);
    let high = selected
        .iter()
        .map(|bar| crate::to_f64(bar.high))
        .fold(f64::NEG_INFINITY, f64::max);
    compute_inner(selected, row_count, low, high, value_area_percent)
}

fn compute_inner<'a>(
    bars: impl IntoIterator<Item = &'a Bar>,
    row_count: usize,
    low: f64,
    high: f64,
    value_area_percent: f64,
) -> Option<VolumeProfile> {
    if !(1..=MAX_PROFILE_ROWS).contains(&row_count)
        || !low.is_finite()
        || !high.is_finite()
        || low > high
        || !value_area_percent.is_finite()
        || !(1.0..=100.0).contains(&value_area_percent)
    {
        return None;
    }

    if low == high {
        return compute_zero_width(bars, low, value_area_percent);
    }

    let width = (high - low) / row_count as f64;
    let mut rows = (0..row_count)
        .map(|index| {
            let row_low = low + index as f64 * width;
            let row_high = if index + 1 == row_count {
                high
            } else {
                low + (index + 1) as f64 * width
            };
            ProfileRow {
                low: row_low,
                high: row_high,
                center: (row_low + row_high) / 2.0,
                ..ProfileRow::default()
            }
        })
        .collect::<Vec<_>>();

    for bar in bars {
        let volume = bar.volume as f64;
        if volume <= 0.0 {
            continue;
        }
        let bar_low = crate::to_f64(bar.low);
        let bar_high = crate::to_f64(bar.high);
        let up = bar.close >= bar.open;
        if bar_high <= bar_low {
            if bar_low >= low && bar_low <= high {
                let index = row_index(low, high, row_count, bar_low);
                add_volume(&mut rows[index], volume, up);
            }
            continue;
        }

        let first = row_index(low, high, row_count, bar_low);
        let last = row_index(low, high, row_count, bar_high);
        for row in rows.iter_mut().take(last + 1).skip(first) {
            let overlap = bar_high.min(row.high) - bar_low.max(row.low);
            if overlap > 0.0 {
                let share = volume * overlap / (bar_high - bar_low);
                add_volume(row, share, up);
            }
        }
    }

    finish(rows, low, high, value_area_percent)
}

fn compute_zero_width<'a>(
    bars: impl IntoIterator<Item = &'a Bar>,
    price: f64,
    value_area_percent: f64,
) -> Option<VolumeProfile> {
    let mut row = ProfileRow {
        low: price,
        high: price,
        center: price,
        ..ProfileRow::default()
    };
    for bar in bars {
        let bar_low = crate::to_f64(bar.low);
        let bar_high = crate::to_f64(bar.high);
        if bar_low <= price && bar_high >= price {
            add_volume(&mut row, bar.volume as f64, bar.close >= bar.open);
        }
    }
    finish(vec![row], price, price, value_area_percent)
}

fn row_index(low: f64, high: f64, row_count: usize, price: f64) -> usize {
    let width = (high - low) / row_count as f64;
    let index = ((price - low) / width).floor() as isize;
    index.clamp(0, row_count as isize - 1) as usize
}

fn add_volume(row: &mut ProfileRow, volume: f64, up: bool) {
    row.volume += volume;
    if up {
        row.up_volume += volume;
    } else {
        row.down_volume += volume;
    }
}

fn finish(
    rows: Vec<ProfileRow>,
    low: f64,
    high: f64,
    value_area_percent: f64,
) -> Option<VolumeProfile> {
    let total_volume = rows.iter().map(|row| row.volume).sum::<f64>();
    if !total_volume.is_finite() || total_volume <= 0.0 {
        return None;
    }
    let max_row_volume = rows.iter().map(|row| row.volume).fold(0.0_f64, f64::max);
    let mut poc = 0;
    for index in 1..rows.len() {
        if rows[index].volume > rows[poc].volume {
            poc = index;
        }
    }

    let target = total_volume * value_area_percent / 100.0;
    let mut start = poc;
    let mut end = poc;
    let mut covered = rows[poc].volume;
    while covered < target && (start > 0 || end + 1 < rows.len()) {
        let lower = start
            .checked_sub(1)
            .map(|index| rows[index].volume)
            .unwrap_or(-1.0);
        let upper = if end + 1 < rows.len() {
            rows[end + 1].volume
        } else {
            -1.0
        };
        if upper >= lower {
            end += 1;
            covered += rows[end].volume;
        } else {
            start -= 1;
            covered += rows[start].volume;
        }
    }

    Some(VolumeProfile {
        rows,
        low,
        high,
        poc,
        value_area_start: start,
        value_area_end: end,
        total_volume,
        max_row_volume,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn decimal(value: f64) -> Decimal {
        Decimal::from_str(&value.to_string()).unwrap()
    }

    fn bar(time: &str, open: f64, high: f64, low: f64, close: f64, volume: u64) -> Bar {
        Bar {
            time: DateTime::parse_from_rfc3339(time)
                .unwrap()
                .with_timezone(&Utc),
            open: decimal(open),
            high: decimal(high),
            low: decimal(low),
            close: decimal(close),
            volume,
            trade_count: None,
            vwap: None,
        }
    }

    fn fixture() -> Vec<Bar> {
        vec![
            bar("2026-01-01T15:00:00Z", 10.0, 20.0, 0.0, 15.0, 100),
            bar("2026-01-02T15:00:00Z", 25.0, 30.0, 10.0, 20.0, 200),
            bar("2026-01-03T15:00:00Z", 40.0, 50.0, 30.0, 45.0, 10_000),
        ]
    }

    fn close_enough(left: f64, right: f64) {
        assert!((left - right).abs() < 1e-8, "{left} != {right}");
    }

    #[test]
    fn prorates_high_low_volume_and_computes_value_area() {
        let profile = compute(&fixture()[..2], 3, 0.0, 30.0, 70.0).unwrap();
        assert_eq!(profile.rows.len(), 3);
        close_enough(profile.rows[0].volume, 50.0);
        close_enough(profile.rows[1].volume, 150.0);
        close_enough(profile.rows[2].volume, 100.0);
        close_enough(profile.rows[0].up_volume, 50.0);
        close_enough(profile.rows[1].up_volume, 50.0);
        close_enough(profile.rows[1].down_volume, 100.0);
        close_enough(profile.rows[2].down_volume, 100.0);
        close_enough(profile.total_volume, 300.0);
        assert_eq!(profile.poc, 1);
        close_enough(profile.poc_price(), 15.0);
        assert_eq!((profile.value_area_start, profile.value_area_end), (1, 2));
        close_enough(profile.value_area_low(), 10.0);
        close_enough(profile.value_area_high(), 30.0);
    }

    #[test]
    fn explicit_price_bounds_clip_volume() {
        let profile = compute(&fixture()[..2], 2, 5.0, 25.0, 70.0).unwrap();
        close_enough(profile.rows[0].volume, 100.0);
        close_enough(profile.rows[1].volume, 125.0);
        close_enough(profile.total_volume, 225.0);
        assert!(profile.total_volume < 300.0);
    }

    #[test]
    fn fixed_range_is_inclusive_and_ignores_later_bars() {
        let bars = fixture();
        let start = bars[0].time;
        let end = bars[1].time;
        let profile = compute_fixed(&bars, end, start, 3, 70.0).unwrap();
        close_enough(profile.total_volume, 300.0);
        close_enough(profile.low, 0.0);
        close_enough(profile.high, 30.0);

        let mut changed_future = bars.clone();
        changed_future[2].volume = 9_999_999;
        changed_future[2].high = decimal(5_000.0);
        let other = compute_fixed(&changed_future, start, end, 3, 70.0).unwrap();
        assert_eq!(profile, other);
        assert!(compute_fixed(&bars, bars[2].time, bars[2].time, 3, 70.0).is_some());
    }

    #[test]
    fn zero_width_and_zero_volume_are_defined() {
        let bars = vec![bar("2026-01-01T15:00:00Z", 10.0, 10.0, 10.0, 10.0, 50)];
        let profile = compute(&bars, 40, 10.0, 10.0, 70.0).unwrap();
        assert_eq!(profile.rows.len(), 1);
        close_enough(profile.total_volume, 50.0);
        close_enough(profile.poc_price(), 10.0);
        close_enough(profile.value_area_low(), 10.0);
        close_enough(profile.value_area_high(), 10.0);
        assert_eq!(profile.row_at_price(10.0), Some(&profile.rows[0]));
        assert!(profile.row_at_price(10.01).is_none());

        let zero = vec![bar("2026-01-01T15:00:00Z", 10.0, 11.0, 9.0, 10.0, 0)];
        assert!(compute(&zero, 40, 9.0, 11.0, 70.0).is_none());
        assert!(compute(&[], 40, 9.0, 11.0, 70.0).is_none());
    }

    #[test]
    fn poc_and_value_area_ties_are_deterministic() {
        let bars = vec![
            bar("2026-01-01T15:00:00Z", 10.0, 10.0, 10.0, 10.0, 100),
            bar("2026-01-02T15:00:00Z", 20.0, 20.0, 20.0, 20.0, 100),
            bar("2026-01-03T15:00:00Z", 30.0, 30.0, 30.0, 30.0, 100),
        ];
        let profile = compute(&bars, 4, 0.0, 40.0, 70.0).unwrap();
        assert_eq!(profile.poc, 1);
        assert_eq!((profile.value_area_start, profile.value_area_end), (1, 3));
        close_enough(profile.value_area_low(), 10.0);
        close_enough(profile.value_area_high(), 40.0);
        assert_eq!(profile.row_at_price(0.0).unwrap().center, 5.0);
        assert_eq!(profile.row_at_price(40.0).unwrap().center, 35.0);
    }

    #[test]
    fn invalid_inputs_return_no_profile() {
        let bars = fixture();
        assert!(compute(&bars, 0, 0.0, 30.0, 70.0).is_none());
        assert!(compute(&bars, MAX_PROFILE_ROWS + 1, 0.0, 30.0, 70.0).is_none());
        assert!(compute(&bars, 3, 30.0, 0.0, 70.0).is_none());
        assert!(compute(&bars, 3, 0.0, 30.0, 0.0).is_none());
        assert!(compute(&bars, 3, 0.0, 30.0, 101.0).is_none());
    }
}
