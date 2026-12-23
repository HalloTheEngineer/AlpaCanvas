//! Motion preferences and transient chart animation state.
//!
//! Preferences are persisted with the rest of the desktop state; the
//! animation structs here only live for the duration of a gesture or a
//! series change.

use serde::{Deserialize, Serialize};
use std::time::Instant;

/// Which interface and chart animations are enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionPrefs {
    /// Ease wheel zoom and cursor anchoring.
    pub zoom: bool,
    /// Ease the F/fit action.
    pub fit: bool,
    /// Keep panning briefly after a drag is released.
    pub momentum: bool,
    /// Ease wheel and trackpad movement in scroll containers.
    pub scroll: bool,
    /// Ease automatic price range changes.
    pub auto_scale: bool,
    /// Crossfade between tab pages.
    pub page_fade: bool,
    /// Slide between watchlists and ease rows when sorting changes their order.
    pub watchlist_animations: bool,
    /// Animate hover and selection colours.
    pub hover: bool,
    /// Fade chart content when the series changes.
    pub series_fade: bool,
}

impl Default for MotionPrefs {
    fn default() -> Self {
        Self {
            zoom: true,
            fit: true,
            momentum: true,
            scroll: true,
            auto_scale: true,
            page_fade: true,
            watchlist_animations: true,
            hover: true,
            series_fade: true,
        }
    }
}

/// Cubic ease-out used by short interface transitions.
pub(crate) fn ease_out_cubic(progress: f64) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    1.0 - (1.0 - progress).powi(3)
}

/// Exponential approach towards a target.
///
/// Tau is the time to cover about 63% of the remaining distance, so a
/// 55 ms tau settles in roughly 160 ms.
pub(crate) fn approach(current: f64, target: f64, dt: f64, tau: f64) -> f64 {
    if !current.is_finite() || !target.is_finite() {
        return target;
    }
    if tau <= 0.0 || dt <= 0.0 {
        return current;
    }
    current + (target - current) * (1.0 - (-dt / tau).exp())
}

/// Price mapping of a free zoom, carried while the window eases.
///
/// The range is derived from the animated visible count instead of easing its
/// endpoints on their own, so both axes scale by the same factor on every
/// frame and the pointer's price does not drift.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RangeZoom {
    pub base: (f64, f64),
    pub anchor: f64,
    pub base_visible: f64,
    pub log: bool,
}

/// Animated viewport state. The sampled values are what the renderer and hit
/// testing see; the target values live in AppState.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ViewAnim {
    pub visible: f64,
    pub offset: f64,
    pub target_visible: f64,
    pub target_offset: f64,
    pub range: Option<(f64, f64)>,
    pub target_range: Option<(f64, f64)>,
    /// Interpolate a Y-only range tween in log space on a logarithmic axis.
    pub log_range: bool,
    pub range_zoom: Option<RangeZoom>,
    pub last: Instant,
}

impl ViewAnim {
    pub(crate) fn new(
        visible: f64,
        offset: f64,
        target_visible: f64,
        target_offset: f64,
        range: Option<(f64, f64)>,
        target_range: Option<(f64, f64)>,
    ) -> Self {
        Self {
            visible,
            offset,
            target_visible,
            target_offset,
            range,
            target_range,
            log_range: false,
            range_zoom: None,
            last: Instant::now(),
        }
    }

    /// Advance the sample. Returns true while still moving.
    pub(crate) fn step(&mut self, now: Instant) -> bool {
        const TAU: f64 = 0.055;
        const RANGE_TAU: f64 = 0.07;
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f64()
            .clamp(0.0, 0.05);
        self.last = now;
        self.visible = approach(self.visible, self.target_visible, dt, TAU);
        self.offset = approach(self.offset, self.target_offset, dt, TAU);
        if let Some(zoom) = self.range_zoom {
            // Free zoom: the price axis follows the same curve as the time
            // axis, so the factor is identical on both at every frame.
            let factor = self.visible / zoom.base_visible.max(1.0);
            self.range = alpa_chart::zoom_price_range(zoom.base, zoom.anchor, factor, zoom.log);
        } else {
            match (self.range, self.target_range) {
                (Some((lo, hi)), Some((target_lo, target_hi))) => {
                    self.range = Some(
                        if self.log_range
                            && lo > 0.0
                            && hi > 0.0
                            && target_lo > 0.0
                            && target_hi > 0.0
                        {
                            (
                                approach(lo.ln(), target_lo.ln(), dt, RANGE_TAU).exp(),
                                approach(hi.ln(), target_hi.ln(), dt, RANGE_TAU).exp(),
                            )
                        } else {
                            (
                                approach(lo, target_lo, dt, RANGE_TAU),
                                approach(hi, target_hi, dt, RANGE_TAU),
                            )
                        },
                    );
                }
                (_, target) => self.range = target,
            }
        }
        let range_settled = if self.range_zoom.is_some() {
            // The range is derived from the visible count, so it lands on the
            // target with it instead of needing its own comparison.
            true
        } else {
            match (self.range, self.target_range) {
                (Some((lo, hi)), Some((target_lo, target_hi))) => {
                    (lo - target_lo).abs() < 1e-6 && (hi - target_hi).abs() < 1e-6
                }
                (left, right) => left == right,
            }
        };
        let settled = (self.visible - self.target_visible).abs() < 0.02
            && (self.offset - self.target_offset).abs() < 0.02
            && range_settled;
        if settled {
            self.visible = self.target_visible;
            self.offset = self.target_offset;
            self.range = self.target_range;
        }
        !settled
    }
}

/// Horizontal pan inertia after releasing a chart drag.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PanMomentum {
    /// Fractional offset in slots.
    pub offset: f64,
    /// Slots per second.
    pub velocity: f64,
    pub last: Instant,
}

impl PanMomentum {
    /// Returns true while the pan is still moving.
    pub(crate) fn step(&mut self, now: Instant) -> bool {
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f64()
            .clamp(0.0, 0.05);
        self.last = now;
        if dt <= 0.0 {
            return true;
        }
        self.offset += self.velocity * dt;
        self.velocity *= (-dt / 0.16).exp();
        self.velocity.abs() >= 0.05
    }
}

/// Blend from the previous automatic price range to the current one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RangeBlend {
    pub from: (f64, f64),
    pub started: Instant,
}

impl RangeBlend {
    pub(crate) const DURATION: f64 = 0.18;

    /// Blend progress in 0..=1, or None once the blend is over.
    pub(crate) fn progress(&self, now: Instant) -> Option<f64> {
        let elapsed = now.saturating_duration_since(self.started).as_secs_f64();
        if elapsed >= Self::DURATION {
            return None;
        }
        Some(ease_out_cubic(elapsed / Self::DURATION))
    }

    /// Blend the previous range towards the new target.
    pub(crate) fn mix(&self, to: (f64, f64), now: Instant) -> Option<(f64, f64)> {
        let progress = self.progress(now)?;
        let (from_lo, from_hi) = self.from;
        let (to_lo, to_hi) = to;
        let lo = from_lo + (to_lo - from_lo) * progress;
        let hi = from_hi + (to_hi - from_hi) * progress;
        (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
    }

    /// Blend in log space for a logarithmic price axis.
    pub(crate) fn mix_log(&self, to: (f64, f64), now: Instant) -> Option<(f64, f64)> {
        if self.from.0 <= 0.0 || to.0 <= 0.0 {
            return self.mix(to, now);
        }
        let progress = self.progress(now)?;
        let from_lo = self.from.0.ln();
        let from_hi = self.from.1.ln();
        let to_lo = to.0.ln();
        let to_hi = to.1.ln();
        let lo = (from_lo + (to_lo - from_lo) * progress).exp();
        let hi = (from_hi + (to_hi - from_hi) * progress).exp();
        (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
    }
}

/// Fade chart content in after a series change.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SeriesFade {
    pub started: Instant,
}

impl SeriesFade {
    pub(crate) const DURATION: f64 = 0.2;

    pub(crate) fn progress(&self, now: Instant) -> Option<f64> {
        let elapsed = now.saturating_duration_since(self.started).as_secs_f64();
        (elapsed < Self::DURATION).then(|| ease_out_cubic(elapsed / Self::DURATION))
    }

    pub(crate) fn alpha(&self, now: Instant) -> f64 {
        self.progress(now).unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cubic_ease_hits_both_ends() {
        assert!((ease_out_cubic(0.0)).abs() < 1e-9);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-9);
        let mid = ease_out_cubic(0.5);
        assert!(mid > 0.5 && mid < 1.0);
    }

    #[test]
    fn approach_converges_without_overshoot() {
        let mut value = 0.0;
        for _ in 0..40 {
            value = approach(value, 100.0, 0.016, 0.055);
            assert!((0.0..=100.0).contains(&value));
        }
        assert!((value - 100.0).abs() < 0.1);
    }

    #[test]
    fn view_animation_settles_on_the_target() {
        let now = Instant::now();
        let mut anim = ViewAnim::new(100.0, 0.0, 120.0, -4.0, None, None);
        anim.last = now - Duration::from_millis(16);
        let mut guard = 0;
        while anim.step(now) && guard < 60 {
            anim.last = now - Duration::from_millis(16);
            guard += 1;
        }
        assert!(guard < 60);
        assert_eq!(anim.visible, 120.0);
        assert_eq!(anim.offset, -4.0);
    }

    #[test]
    fn y_only_zoom_eases_range_without_moving_the_window() {
        let now = Instant::now();
        let base = (100.0, 200.0);
        let target = alpa_chart::zoom_price_range(base, 150.0, 2.0, false).expect("target");
        let mut anim = ViewAnim::new(100.0, 25.0, 100.0, 25.0, Some(base), Some(target));
        anim.last = now - Duration::from_millis(16);

        assert!(anim.step(now));
        assert_eq!(anim.visible, 100.0);
        assert_eq!(anim.offset, 25.0);
        let (lo, hi) = anim.range.expect("range");
        assert!(lo < base.0 && lo > target.0);
        assert!(hi > base.1 && hi < target.1);
        assert!(((lo + hi) / 2.0 - 150.0).abs() < 1e-9);

        let mut guard = 0;
        while anim.step(now) && guard < 180 {
            assert_eq!(anim.visible, 100.0);
            assert_eq!(anim.offset, 25.0);
            let (lo, hi) = anim.range.expect("range");
            assert!(((lo + hi) / 2.0 - 150.0).abs() < 1e-9);
            anim.last = now - Duration::from_millis(16);
            guard += 1;
        }
        assert!(guard < 180);
        assert_eq!(anim.range, Some(target));
    }

    #[test]
    fn y_only_log_zoom_preserves_the_pointer_anchor() {
        let now = Instant::now();
        let base = (100.0, 1_000.0);
        let fraction = 0.25;
        let price_at =
            |range: (f64, f64)| (range.1.ln() - fraction * (range.1.ln() - range.0.ln())).exp();
        let anchor = price_at(base);
        let target = alpa_chart::zoom_price_range(base, anchor, 1.8, true).expect("target");
        let mut anim = ViewAnim::new(100.0, 25.0, 100.0, 25.0, Some(base), Some(target));
        anim.log_range = true;
        anim.last = now - Duration::from_millis(16);

        let mut guard = 0;
        while anim.step(now) && guard < 180 {
            assert_eq!(anim.visible, 100.0);
            assert_eq!(anim.offset, 25.0);
            let current_anchor = price_at(anim.range.expect("range"));
            assert!((current_anchor - anchor).abs() < anchor * 1e-9);
            anim.last = now - Duration::from_millis(16);
            guard += 1;
        }
        assert!(guard < 180);
        assert_eq!(anim.range, Some(target));
    }

    #[test]
    fn free_zoom_animates_both_axes_with_one_factor() {
        let now = Instant::now();
        let base = (100.0, 200.0);
        let anchor = 140.0;
        let base_visible = 300.0;
        let target = alpa_chart::zoom_price_range(base, anchor, 2.0, false).expect("target");
        let mut anim = ViewAnim::new(300.0, 0.0, 600.0, -100.0, Some(base), Some(target));
        anim.range_zoom = Some(RangeZoom {
            base,
            anchor,
            base_visible,
            log: false,
        });
        anim.last = now - Duration::from_millis(16);
        let base_fraction = (base.1 - anchor) / (base.1 - base.0);
        let mut guard = 0;
        while anim.step(now) && guard < 60 {
            let (lo, hi) = anim.range.expect("range");
            let ratio = (hi - lo) / (base.1 - base.0);
            assert!(
                (ratio - anim.visible / base_visible).abs() < 1e-9,
                "{ratio} vs {}",
                anim.visible / base_visible
            );
            let fraction = (hi - anchor) / (hi - lo);
            assert!((fraction - base_fraction).abs() < 1e-9);
            anim.last = now - Duration::from_millis(16);
            guard += 1;
        }
        assert!(guard < 60);
        let (lo, hi) = anim.range.expect("range");
        assert!((lo - target.0).abs() < 1e-9 && (hi - target.1).abs() < 1e-9);
    }

    #[test]
    fn momentum_decays_and_stops() {
        let now = Instant::now();
        let mut momentum = PanMomentum {
            offset: 0.0,
            velocity: 40.0,
            last: now - Duration::from_millis(16),
        };
        let mut moving = momentum.step(now);
        let mut guard = 0;
        while moving && guard < 200 {
            momentum.last = now - Duration::from_millis(16);
            moving = momentum.step(now);
            guard += 1;
        }
        assert!(guard < 200);
        assert!(momentum.offset > 0.0);
        assert!(momentum.velocity.abs() < 0.05);
    }

    #[test]
    fn range_blend_drifts_from_old_to_new() {
        let now = Instant::now();
        let blend = RangeBlend {
            from: (100.0, 200.0),
            started: now - Duration::from_millis(90),
        };
        let (lo, hi) = blend.mix((110.0, 220.0), now).expect("blend");
        assert!(lo > 100.0 && lo < 110.0);
        assert!(hi > 200.0 && hi < 220.0);
        let done = RangeBlend {
            from: blend.from,
            started: now - Duration::from_millis(500),
        };
        assert!(done.mix((110.0, 220.0), now).is_none());
    }
}
