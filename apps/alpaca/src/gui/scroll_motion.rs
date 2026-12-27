//! Smooth wheel scrolling shared by every ScrolledWindow.
//!
//! Controllers run in the bubble phase so custom child handlers and nested
//! scrollers get first chance to consume an event. Scrollbar dragging,
//! keyboard input, and programmatic adjustment changes remain native.

use gtk4::{
    gdk, glib, prelude::*, Adjustment, EventControllerScroll, EventControllerScrollFlags,
    PolicyType, ScrolledWindow,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const TAU: f64 = 0.045;
const EPSILON: f64 = 0.5;
const EXTERNAL_EPSILON: f64 = 1.0;
const MAX_FRAME_DT: f64 = 0.05;
const DEFAULT_WHEEL_STEP: f64 = 48.0;
const SURFACE_SCROLL_FACTOR: f64 = 2.5;

struct RegistryEntry {
    id: usize,
    name: Option<String>,
    scroll: glib::WeakRef<ScrolledWindow>,
    state: Weak<RefCell<MotionState>>,
}

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(true) };
    static SETTINGS_HOOK: Cell<bool> = const { Cell::new(false) };
    static REGISTRY: RefCell<Vec<RegistryEntry>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn set_enabled(enabled: bool) {
    ENABLED.with(|current| current.set(enabled));
    if !enabled {
        cancel_all();
    }
}

fn cancel_all() {
    REGISTRY.with(|registry| {
        registry.borrow_mut().retain(|entry| {
            let Some(state) = entry.state.upgrade() else {
                return false;
            };
            state.borrow_mut().cancel();
            entry.scroll.upgrade().is_some()
        });
    });
}

fn ensure_settings_hook() {
    if SETTINGS_HOOK.with(Cell::get) {
        return;
    }
    let Some(settings) = gtk4::Settings::default() else {
        return;
    };
    settings.connect_notify_local(Some("gtk-enable-animations"), |settings, _| {
        if !settings.is_gtk_enable_animations() {
            cancel_all();
        }
    });
    SETTINGS_HOOK.with(|hook| hook.set(true));
}

fn enabled() -> bool {
    ENABLED.with(Cell::get)
        && gtk4::Settings::default().is_some_and(|settings| settings.is_gtk_enable_animations())
}

pub(crate) fn scrolled_window() -> ScrolledWindow {
    let scroll = ScrolledWindow::new();
    install(&scroll);
    scroll
}

pub(crate) fn install(scroll: &ScrolledWindow) {
    ensure_settings_hook();
    let state = Rc::new(RefCell::new(MotionState::new(scroll)));
    let controller = EventControllerScroll::new(
        EventControllerScrollFlags::VERTICAL | EventControllerScrollFlags::HORIZONTAL,
    );
    controller.set_propagation_phase(gtk4::PropagationPhase::Bubble);
    let controller_state = state.clone();
    let weak_scroll = scroll.downgrade();
    controller.connect_scroll(move |controller, dx, dy| {
        if !enabled() {
            controller_state.borrow_mut().cancel();
            return glib::Propagation::Proceed;
        }
        let Some(scroll) = weak_scroll.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let (horizontal_policy, vertical_policy) = scroll.policy();
        let (dx, dy) = if controller
            .current_event_state()
            .contains(gdk::ModifierType::SHIFT_MASK)
        {
            (dy, dx)
        } else {
            (dx, dy)
        };
        let mut handled = false;
        {
            let mut state = controller_state.borrow_mut();
            if policy_allows(horizontal_policy) {
                let delta = scaled_delta(controller, dx, &state.horizontal);
                handled |= state.horizontal.nudge(delta);
            }
            if policy_allows(vertical_policy) {
                let delta = scaled_delta(controller, dy, &state.vertical);
                handled |= state.vertical.nudge(delta);
            }
        }
        if handled {
            ensure_tick(&scroll, &controller_state);
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    scroll.add_controller(controller);

    let weak = glib::WeakRef::new();
    weak.set(Some(scroll));
    REGISTRY.with(|registry| {
        registry
            .borrow_mut()
            .retain(|entry| entry.scroll.upgrade().is_some() && entry.state.upgrade().is_some());
        registry.borrow_mut().push(RegistryEntry {
            id: scroll.as_ptr() as usize,
            name: None,
            scroll: weak,
            state: Rc::downgrade(&state),
        });
    });
}

fn policy_allows(policy: PolicyType) -> bool {
    matches!(
        policy,
        PolicyType::Automatic | PolicyType::Always | PolicyType::External
    )
}

struct MotionState {
    horizontal: Axis,
    vertical: Axis,
    tick: Option<gtk4::TickCallbackId>,
    last_frame: Option<i64>,
}

impl MotionState {
    fn new(scroll: &ScrolledWindow) -> Self {
        Self {
            horizontal: Axis::new(scroll.hadjustment()),
            vertical: Axis::new(scroll.vadjustment()),
            tick: None,
            last_frame: None,
        }
    }

    fn reset(&mut self) {
        self.horizontal.stop();
        self.vertical.stop();
        self.last_frame = None;
    }

    fn cancel(&mut self) {
        self.reset();
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
    }
}

struct Axis {
    adjustment: Adjustment,
    target: f64,
    last_value: f64,
    active: bool,
}

impl Axis {
    fn new(adjustment: Adjustment) -> Self {
        let value = adjustment.value();
        Self {
            adjustment,
            target: value,
            last_value: value,
            active: false,
        }
    }

    fn stop(&mut self) {
        let value = self.adjustment.value();
        self.target = value;
        self.last_value = value;
        self.active = false;
    }

    fn nudge(&mut self, delta: f64) -> bool {
        let update = nudge_value(
            self.adjustment.value(),
            self.last_value,
            self.target,
            self.active,
            delta,
            bounds(&self.adjustment),
        );
        self.target = update.target;
        self.active = update.active;
        self.last_value = update.value;
        update.handled
    }

    fn advance(&mut self, dt: f64) -> bool {
        let update = advance_value(
            self.adjustment.value(),
            self.last_value,
            self.target,
            self.active,
            dt,
            bounds(&self.adjustment),
        );
        if (update.value - self.adjustment.value()).abs() > f64::EPSILON {
            self.adjustment.set_value(update.value);
        }
        self.target = update.target;
        self.active = update.active;
        self.last_value = update.value;
        self.active
    }
}

fn ensure_tick(scroll: &ScrolledWindow, state: &Rc<RefCell<MotionState>>) {
    if state.borrow().tick.is_some() {
        return;
    }
    let weak = Rc::downgrade(state);
    let id = scroll.add_tick_callback(move |_scroll, clock| {
        let Some(state) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let mut state = state.borrow_mut();
        if !enabled() {
            state.reset();
            state.tick = None;
            return glib::ControlFlow::Break;
        }
        let now = clock.frame_time();
        let dt = state
            .last_frame
            .replace(now)
            .map_or(1.0 / 60.0, |previous| (now - previous) as f64 / 1_000_000.0);
        let horizontal = state.horizontal.advance(dt);
        let vertical = state.vertical.advance(dt);
        if horizontal || vertical {
            glib::ControlFlow::Continue
        } else {
            state.tick = None;
            state.last_frame = None;
            glib::ControlFlow::Break
        }
    });
    state.borrow_mut().tick = Some(id);
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct AxisUpdate {
    value: f64,
    target: f64,
    active: bool,
    handled: bool,
}

fn nudge_value(
    current: f64,
    last_value: f64,
    target: f64,
    active: bool,
    delta: f64,
    bounds: (f64, f64),
) -> AxisUpdate {
    if delta == 0.0 || !delta.is_finite() {
        return AxisUpdate {
            value: current,
            target,
            active,
            handled: false,
        };
    }
    let externally_moved = (current - last_value).abs() > EXTERNAL_EPSILON;
    let base = if active && !externally_moved {
        clamp_value(target, bounds)
    } else {
        current
    };
    let target = clamp_value(base + delta, bounds);
    let handled = (target - base).abs() > f64::EPSILON
        || (active && !externally_moved && (target - current).abs() > EPSILON);
    AxisUpdate {
        value: current,
        target,
        active: handled,
        handled,
    }
}

fn advance_value(
    current: f64,
    last_value: f64,
    target: f64,
    active: bool,
    dt: f64,
    bounds: (f64, f64),
) -> AxisUpdate {
    if !active {
        return AxisUpdate {
            value: current,
            target,
            active: false,
            handled: false,
        };
    }
    if (current - last_value).abs() > EXTERNAL_EPSILON {
        return AxisUpdate {
            value: current,
            target: current,
            active: false,
            handled: false,
        };
    }
    let target = clamp_value(target, bounds);
    let dt = if dt.is_finite() && dt > 0.0 {
        dt.min(MAX_FRAME_DT)
    } else {
        1.0 / 60.0
    };
    // A scrollable child may round the adjustment to pixels during layout.
    // Integrate from the last requested position so subpixel steps accumulate.
    let next = crate::gui::motion::approach(clamp_value(last_value, bounds), target, dt, TAU);
    let done = (target - next).abs() <= EPSILON;
    AxisUpdate {
        value: if done { target } else { next },
        target,
        active: !done,
        handled: !done,
    }
}

fn bounds(adjustment: &Adjustment) -> (f64, f64) {
    let lower = adjustment.lower();
    let upper = (adjustment.upper() - adjustment.page_size()).max(lower);
    (lower, upper)
}

fn clamp_value(value: f64, bounds: (f64, f64)) -> f64 {
    if value.is_finite() {
        value.clamp(bounds.0, bounds.1)
    } else {
        bounds.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeltaUnit {
    Wheel,
    Surface,
}

fn scaled_delta(controller: &EventControllerScroll, raw: f64, axis: &Axis) -> f64 {
    let unit = scroll_unit(controller);
    let step = wheel_step(&axis.adjustment);
    // GTK 4.8 added explicit scroll units and a surface multiplier. On
    // older runtimes native ScrolledWindow used its wheel step for smooth
    // deltas too, so retain that behavior without referencing 4.8 symbols.
    let surface_factor = if supports_scroll_units() {
        SURFACE_SCROLL_FACTOR
    } else {
        step
    };
    normalize_delta(raw, step, unit, surface_factor)
}

fn supports_scroll_units() -> bool {
    let major = gtk4::major_version();
    major > 4 || (major == 4 && gtk4::minor_version() >= 8)
}

fn wheel_step(adjustment: &Adjustment) -> f64 {
    native_wheel_step(
        adjustment.page_size(),
        adjustment.step_increment(),
        crate::gui::theme::ui_factor(),
    )
}

fn native_wheel_step(page_size: f64, step_increment: f64, ui_factor: f64) -> f64 {
    if page_size.is_finite() && page_size > 0.0 {
        page_size.powf(2.0 / 3.0)
    } else if step_increment.is_finite() && step_increment > 0.0 {
        step_increment
    } else {
        DEFAULT_WHEEL_STEP * ui_factor
    }
}

fn normalize_delta(raw: f64, step: f64, unit: DeltaUnit, surface_factor: f64) -> f64 {
    if raw == 0.0 || !raw.is_finite() {
        return 0.0;
    }
    let scale = match unit {
        DeltaUnit::Wheel => step,
        DeltaUnit::Surface => surface_factor,
    };
    if !scale.is_finite() || scale <= 0.0 {
        return 0.0;
    }
    let scaled = raw * scale;
    if scaled.is_finite() {
        scaled
    } else {
        0.0
    }
}

fn scroll_unit(controller: &EventControllerScroll) -> DeltaUnit {
    let Some(event) = controller.current_event() else {
        return DeltaUnit::Wheel;
    };
    let Some(scroll) = event.downcast_ref::<gdk::ScrollEvent>() else {
        return DeltaUnit::Wheel;
    };
    // GDK guarantees that non-smooth events use wheel units. GTK 4.6 has
    // no unit getter for smooth events; device sources provide a compatible
    // fallback for the usual high-resolution wheel versus touchpad cases.
    if scroll.direction() != gdk::ScrollDirection::Smooth {
        return DeltaUnit::Wheel;
    }
    let source = event.device().map(|device| device.source());
    if matches!(
        source,
        Some(gdk::InputSource::Touchpad) | Some(gdk::InputSource::Trackpoint)
    ) {
        DeltaUnit::Surface
    } else {
        DeltaUnit::Wheel
    }
}

fn probe_rect(scroll: &ScrolledWindow) -> Option<serde_json::Value> {
    let window = scroll.root()?.downcast::<gtk4::Window>().ok()?;
    scroll.compute_bounds(&window).map(|bounds| {
        serde_json::json!({
            "x": bounds.x(),
            "y": bounds.y(),
            "width": bounds.width(),
            "height": bounds.height(),
        })
    })
}

fn axis_status(axis: &Axis) -> serde_json::Value {
    let (lower, upper) = bounds(&axis.adjustment);
    serde_json::json!({
        "value": axis.adjustment.value(),
        "target": axis.target,
        "active": axis.active,
        "lower": lower,
        "maximum": upper,
        "step": axis.adjustment.step_increment(),
        "page_size": axis.adjustment.page_size(),
    })
}

pub(crate) fn probe(scroll: &ScrolledWindow, name: &str) {
    if !crate::gui::dev_actions::enabled() {
        return;
    }
    let id = scroll.as_ptr() as usize;
    REGISTRY.with(|registry| {
        for entry in registry.borrow_mut().iter_mut() {
            if entry.id == id {
                entry.name = Some(name.to_string());
            }
        }
    });
}

pub(crate) fn dev_status() -> serde_json::Value {
    let mut output = Vec::new();
    REGISTRY.with(|registry| {
        registry.borrow_mut().retain(|entry| {
            let Some(scroll) = entry.scroll.upgrade() else {
                return false;
            };
            let Some(state) = entry.state.upgrade() else {
                return false;
            };
            if let Some(name) = entry.name.clone() {
                let state = state.borrow();
                output.push(serde_json::json!({
                    "name": name,
                    "mapped": scroll.is_mapped(),
                    "rect": probe_rect(&scroll),
                    "horizontal": axis_status(&state.horizontal),
                    "vertical": axis_status(&state.vertical),
                }));
            }
            true
        });
    });
    serde_json::Value::Array(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: (f64, f64) = (0.0, 500.0);

    #[test]
    fn wheel_and_surface_deltas_keep_their_native_units() {
        assert_eq!(
            normalize_delta(2.0, 24.0, DeltaUnit::Wheel, SURFACE_SCROLL_FACTOR),
            48.0
        );
        assert_eq!(
            normalize_delta(2.0, 24.0, DeltaUnit::Surface, SURFACE_SCROLL_FACTOR),
            5.0
        );
        assert_eq!(
            normalize_delta(f64::NAN, 24.0, DeltaUnit::Wheel, SURFACE_SCROLL_FACTOR),
            0.0
        );
        assert_eq!(
            normalize_delta(0.0, 24.0, DeltaUnit::Wheel, SURFACE_SCROLL_FACTOR),
            0.0
        );
        assert_eq!(
            normalize_delta(1.0, f64::NAN, DeltaUnit::Wheel, SURFACE_SCROLL_FACTOR),
            0.0
        );
    }

    #[test]
    fn wheel_step_matches_native_page_size_scaling() {
        let expected = 489.0_f64.powf(2.0 / 3.0);
        let actual = native_wheel_step(489.0, 48.9, 1.0);
        assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
        assert_eq!(native_wheel_step(0.0, 24.0, 1.0), 24.0);
        assert_eq!(native_wheel_step(0.0, 0.0, 1.25), 60.0);
    }

    #[test]
    fn wheel_nudges_accumulate_and_clamp_at_the_boundary() {
        let first = nudge_value(0.0, 0.0, 0.0, false, 40.0, BOUNDS);
        assert!(first.handled && first.active);
        assert_eq!(first.target, 40.0);

        let second = nudge_value(10.0, 10.0, first.target, first.active, 40.0, BOUNDS);
        assert_eq!(second.target, 80.0);

        let reverse = nudge_value(20.0, 20.0, second.target, second.active, -100.0, BOUNDS);
        assert!(reverse.handled && reverse.active);
        assert_eq!(reverse.target, 0.0);

        let edge = nudge_value(500.0, 500.0, 500.0, false, 20.0, BOUNDS);
        assert!(!edge.handled && !edge.active);
        assert_eq!(edge.target, 500.0);

        let inward = nudge_value(500.0, 500.0, 500.0, false, -20.0, BOUNDS);
        assert!(inward.handled && inward.active);
        assert_eq!(inward.target, 480.0);

        let idle = nudge_value(20.0, 20.0, 80.0, true, 0.0, BOUNDS);
        assert!(!idle.handled && idle.active);
        assert_eq!(idle.target, 80.0);
    }

    #[test]
    fn external_movement_rebases_or_cancels_an_animation() {
        let nudged = nudge_value(40.0, 0.0, 100.0, true, 10.0, BOUNDS);
        assert_eq!(nudged.target, 50.0);

        let advanced = advance_value(40.0, 0.0, 100.0, true, 1.0 / 60.0, BOUNDS);
        assert!(!advanced.active);
        assert_eq!(advanced.value, 40.0);
        assert_eq!(advanced.target, 40.0);
    }

    #[test]
    fn invalid_frame_times_use_a_bounded_default_step() {
        let invalid = advance_value(0.0, 0.0, 100.0, true, f64::NAN, BOUNDS);
        let expected = crate::gui::motion::approach(0.0, 100.0, 1.0 / 60.0, TAU);
        assert_eq!(invalid.value, expected);

        let long = advance_value(0.0, 0.0, 100.0, true, 10.0, BOUNDS);
        let expected = crate::gui::motion::approach(0.0, 100.0, MAX_FRAME_DT, TAU);
        assert_eq!(long.value, expected);
    }

    #[test]
    fn animation_settles_when_layout_rounds_the_adjustment_to_pixels() {
        let target = 18.72;
        let mut requested: f64 = 0.0;
        for _ in 0..60 {
            let update = advance_value(
                requested.floor(),
                requested,
                target,
                true,
                1.0 / 60.0,
                BOUNDS,
            );
            requested = update.value;
            if !update.active {
                assert_eq!(requested, target);
                return;
            }
        }
        panic!("scroll position did not settle: {requested}");
    }

    #[test]
    fn frames_move_incrementally_and_settle_exactly_on_target() {
        let first = advance_value(0.0, 0.0, 100.0, true, 1.0 / 60.0, BOUNDS);
        assert!(first.value > 0.0 && first.value < 100.0);
        assert!(first.active);

        let mut current = first.value;
        let mut active = first.active;
        for _ in 0..240 {
            let update = advance_value(current, current, 100.0, active, 1.0 / 60.0, BOUNDS);
            current = update.value;
            active = update.active;
            if !active {
                break;
            }
        }
        assert!(!active);
        assert_eq!(current, 100.0);
    }
}
