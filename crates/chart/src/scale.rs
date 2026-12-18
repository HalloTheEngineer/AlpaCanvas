//! Price-axis scale math and ticks.

use super::{nice_step, PriceTick, Rect};

/// Mapping used by the price axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PriceScale {
    #[default]
    Linear,
    Log,
}

impl PriceScale {
    /// Use a logarithmic scale only when every value is positive.
    pub fn effective(self, lo: f64, hi: f64) -> Self {
        if self == Self::Log && lo > 0.0 && hi > lo && (hi / lo).ln().is_finite() {
            Self::Log
        } else {
            Self::Linear
        }
    }
}

/// Scale a price range around an anchor by `scale`.
///
/// The anchor keeps the same fraction of the range, so a wheel zoom can hold
/// the price under the pointer still while the range grows or shrinks. A log
/// range scales geometrically; a range touching zero or a negative price falls
/// back to linear.
pub fn zoom_price_range(
    range: (f64, f64),
    anchor: f64,
    scale: f64,
    log: bool,
) -> Option<(f64, f64)> {
    let (lo, hi) = range;
    if !(lo.is_finite()
        && hi.is_finite()
        && hi > lo
        && anchor.is_finite()
        && scale.is_finite()
        && scale > 0.0)
    {
        return None;
    }
    if log && lo > 0.0 && anchor > 0.0 {
        let lo = lo.ln();
        let hi = hi.ln();
        let anchor = anchor.ln().clamp(lo, hi);
        let next = (
            (anchor - (anchor - lo) * scale).exp(),
            (anchor + (hi - anchor) * scale).exp(),
        );
        return (next.0.is_finite() && next.1.is_finite() && next.1 > next.0).then_some(next);
    }
    let anchor = anchor.clamp(lo, hi);
    let next = (
        anchor - (anchor - lo) * scale,
        anchor + (hi - anchor) * scale,
    );
    (next.0.is_finite() && next.1.is_finite() && next.1 > next.0).then_some(next)
}

pub(crate) fn price_to_y(price: f64, lo: f64, hi: f64, plot: &Rect, scale: PriceScale) -> f64 {
    if hi <= lo {
        return plot.y + plot.h / 2.0;
    }
    match scale.effective(lo, hi) {
        PriceScale::Log => {
            if price <= 0.0 {
                return plot.bottom();
            }
            let range = (hi / lo).ln();
            let ratio = (price / lo).ln() / range;
            plot.bottom() - ratio * plot.h
        }
        PriceScale::Linear => plot.y + (hi - price) / (hi - lo) * plot.h,
    }
}

pub(crate) fn y_to_price(
    y: f64,
    lo: f64,
    hi: f64,
    plot: &Rect,
    scale: PriceScale,
    clamp: bool,
) -> f64 {
    if plot.h <= 0.0 {
        return lo;
    }
    let mut ratio = (plot.bottom() - y) / plot.h;
    if clamp {
        ratio = ratio.clamp(0.0, 1.0);
    }
    match scale.effective(lo, hi) {
        PriceScale::Log if lo > 0.0 => lo * (ratio * (hi / lo).ln()).exp(),
        _ => lo + ratio * (hi - lo),
    }
}

pub(crate) fn price_ticks(lo: f64, hi: f64, plot: &Rect, scale: PriceScale) -> Vec<PriceTick> {
    match scale.effective(lo, hi) {
        PriceScale::Log => log_price_ticks(lo, hi, plot),
        PriceScale::Linear => linear_price_ticks(lo, hi, plot),
    }
}

fn linear_price_ticks(lo: f64, hi: f64, plot: &Rect) -> Vec<PriceTick> {
    let span = hi - lo;
    if !span.is_finite() || span <= 0.0 {
        return Vec::new();
    }
    let step = nice_step(span / 5.0);
    let mut ticks = Vec::new();
    let mut price = (lo / step).ceil() * step;
    while price < hi && ticks.len() < 9 {
        ticks.push(PriceTick {
            y: price_to_y(price, lo, hi, plot, PriceScale::Linear),
            price,
        });
        price += step;
    }
    ticks
}

fn log_price_ticks(lo: f64, hi: f64, plot: &Rect) -> Vec<PriceTick> {
    if lo <= 0.0 || hi <= lo {
        return linear_price_ticks(lo, hi, plot);
    }
    // A very narrow range is effectively linear, and one-decade ticks would
    // be mostly empty. Fall back rather than showing a single label.
    if (hi / lo).ln() < 0.08 {
        return linear_price_ticks(lo, hi, plot);
    }
    let first = lo.log10().floor() as i32 - 1;
    let last = hi.log10().ceil() as i32 + 1;
    let mut all = Vec::new();
    for decade in first..=last {
        let base = 10f64.powi(decade);
        for multiplier in [1.0, 2.0, 5.0] {
            let price = multiplier * base;
            if price >= lo && price <= hi {
                all.push(price);
            }
        }
    }
    all.sort_by(f64::total_cmp);
    all.dedup_by(|left, right| (*left - *right).abs() <= f64::EPSILON);
    let candidates = if all.len() > 9 {
        all.into_iter()
            .filter(|price| {
                let exponent = price.log10().round();
                (price / 10f64.powf(exponent) - 1.0).abs() < 0.001
            })
            .collect::<Vec<_>>()
    } else {
        all
    };
    if candidates.len() < 2 {
        return linear_price_ticks(lo, hi, plot);
    }
    candidates
        .into_iter()
        .map(|price| PriceTick {
            y: price_to_y(price, lo, hi, plot, PriceScale::Log),
            price,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plot() -> Rect {
        Rect {
            x: 10.0,
            y: 20.0,
            w: 400.0,
            h: 300.0,
        }
    }

    #[test]
    fn log_mapping_round_trips() {
        let plot = plot();
        for price in [1.0, 5.0, 50.0, 300.0, 1_000.0] {
            let y = price_to_y(price, 1.0, 1_000.0, &plot, PriceScale::Log);
            let back = y_to_price(y, 1.0, 1_000.0, &plot, PriceScale::Log, true);
            assert!((back - price).abs() / price < 1e-9);
        }
    }

    #[test]
    fn log_mapping_is_monotonic_and_centered() {
        let plot = plot();
        let low = price_to_y(10.0, 10.0, 1_000.0, &plot, PriceScale::Log);
        let mid = price_to_y(100.0, 10.0, 1_000.0, &plot, PriceScale::Log);
        let high = price_to_y(1_000.0, 10.0, 1_000.0, &plot, PriceScale::Log);
        assert!(low > mid && mid > high);
        assert!((mid - (plot.y + plot.h / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn non_positive_ranges_fall_back_to_linear() {
        assert_eq!(PriceScale::Log.effective(0.0, 10.0), PriceScale::Linear);
        assert_eq!(PriceScale::Log.effective(-5.0, 10.0), PriceScale::Linear);
    }

    #[test]
    fn log_ticks_stay_inside_the_range() {
        let plot = plot();
        let ticks = price_ticks(8.0, 1_200.0, &plot, PriceScale::Log);
        assert!(ticks.len() >= 2);
        assert!(ticks
            .iter()
            .all(|tick| tick.price >= 8.0 && tick.price <= 1_200.0));
        assert!(ticks.windows(2).all(|pair| pair[0].y > pair[1].y));
    }
}
