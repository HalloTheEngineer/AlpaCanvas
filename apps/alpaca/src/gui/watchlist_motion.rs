//! Watchlist transition and sorted-row motion.

use crate::gui::{AppState, WatchListUi};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{ListBox, ListBoxRow};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use alpa_theme::Token;
use gtk4::{gdk, graphene, subclass::prelude::*};
use std::time::{Duration, Instant};

const REORDER_DURATION: Duration = Duration::from_millis(120);
const MAX_STAGGER_TOTAL: Duration = Duration::from_millis(60);
const MAX_ROW_STAGGER: Duration = Duration::from_millis(12);

#[derive(Clone, Default)]
pub(crate) struct ListMotion {
    generation: Rc<StdCell<u64>>,
    active: Rc<StdCell<bool>>,
}

impl ListMotion {
    fn begin(&self) -> u64 {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        self.active.set(true);
        generation
    }

    fn cancel(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.active.set(false);
    }

    fn finish(&self, generation: u64) {
        if self.generation.get() == generation {
            self.active.set(false);
        }
    }
}

#[derive(Clone, Default)]
struct ListPositions {
    order: Vec<String>,
    y: HashMap<String, f64>,
}

#[derive(Clone, Default)]
pub(crate) struct SortPositions {
    lists: HashMap<u64, ListPositions>,
}

mod imp {
    use super::*;

    pub struct AnimatedRow {
        pub offset: StdCell<f64>,
        pub animating: StdCell<bool>,
    }

    impl Default for AnimatedRow {
        fn default() -> Self {
            Self {
                offset: StdCell::new(0.0),
                animating: StdCell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AnimatedRow {
        const NAME: &'static str = "AlpaAnimatedWatchlistRow";
        type Type = super::AnimatedRow;
        type ParentType = gtk4::ListBoxRow;
    }

    impl ObjectImpl for AnimatedRow {}

    impl WidgetImpl for AnimatedRow {
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let offset = self.offset.get();
            if !self.animating.get() && offset.abs() < 0.01 {
                self.parent_snapshot(snapshot);
                return;
            }
            // Normal rows are transparent and GTK paints selection at the
            // layout allocation. During FLIP, paint every participating row
            // (including stationary rows) and move the child and selection
            // together so crossings occlude instead of blending text.
            snapshot.save();
            if offset.abs() >= 0.01 {
                snapshot.translate(&graphene::Point::new(0.0, offset as f32));
            }
            let token = if self.obj().is_selected() {
                Token::RowSelected
            } else if self
                .obj()
                .state_flags()
                .contains(gtk4::StateFlags::PRELIGHT)
            {
                Token::PanelPressed
            } else {
                Token::Panel
            };
            let (red, green, blue, alpha) = crate::gui::theme::rgba(token);
            snapshot.append_color(
                &gdk::RGBA::new(red as f32, green as f32, blue as f32, alpha as f32),
                &graphene::Rect::new(
                    0.0,
                    0.0,
                    self.obj().width() as f32,
                    self.obj().height() as f32,
                ),
            );
            if let Some(child) = self.obj().child() {
                self.obj().snapshot_child(&child, snapshot);
            }
            snapshot.restore();
        }
    }

    impl ListBoxRowImpl for AnimatedRow {}
}

glib::wrapper! {
    pub struct AnimatedRow(ObjectSubclass<imp::AnimatedRow>)
        @extends gtk4::ListBoxRow, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Actionable;
}

impl AnimatedRow {
    pub(crate) fn new() -> Self {
        glib::Object::builder().build()
    }

    fn offset(&self) -> f64 {
        self.imp().offset.get()
    }

    fn animating(&self) -> bool {
        self.imp().animating.get()
    }

    fn set_animated(&self, animating: bool) {
        self.imp().animating.set(animating);
        self.queue_draw();
    }

    fn set_motion(&self, offset: f64) {
        self.imp().offset.set(offset);
        self.queue_draw();
    }

    fn cancel(&self) {
        self.imp().offset.set(0.0);
        self.imp().animating.set(false);
        self.queue_draw();
    }
}

pub(crate) fn enabled(state: &AppState) -> bool {
    state.settings.motion.watchlist_animations
        && gtk4::Settings::default().is_some_and(|settings| settings.is_gtk_enable_animations())
}

fn rows(list: &ListBox) -> Vec<ListBoxRow> {
    let mut rows = Vec::new();
    let mut child = list.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Ok(row) = widget.downcast::<ListBoxRow>() {
            rows.push(row);
        }
    }
    rows
}

fn reset_rows(list: &ListBox) {
    for row in rows(list) {
        if let Ok(row) = row.downcast::<AnimatedRow>() {
            row.cancel();
        }
    }
}

pub(crate) fn cancel(list: &ListBox, motion: &ListMotion) {
    motion.cancel();
    list.remove_css_class("watch-list-moving");
    reset_rows(list);
}

pub(crate) fn cancel_all(watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>, stack: &gtk4::Stack) {
    for ui in watches.borrow().values() {
        cancel(&ui.list_box, &ui.motion);
    }
    if stack.is_transition_running() {
        if let Some(name) = stack.visible_child_name() {
            stack.set_visible_child_full(&name, gtk4::StackTransitionType::None);
        }
    }
}

pub(crate) fn capture(watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>) -> SortPositions {
    let mut captured = SortPositions::default();
    for (id, ui) in watches.borrow().iter() {
        let mut position = ListPositions::default();
        if ui.list_box.is_mapped() {
            for row in rows(&ui.list_box) {
                if !row.is_mapped() {
                    continue;
                }
                let symbol = row.widget_name().to_string();
                let offset = row
                    .downcast_ref::<AnimatedRow>()
                    .map(AnimatedRow::offset)
                    .unwrap_or(0.0);
                position
                    .y
                    .insert(symbol.clone(), row.allocation().y() as f64 + offset);
                position.order.push(symbol);
            }
        }
        captured.lists.insert(*id, position);
    }
    captured
}

fn reorder_offset(delta: f64, elapsed: Duration) -> f64 {
    let progress = (elapsed.as_secs_f64() / REORDER_DURATION.as_secs_f64()).clamp(0.0, 1.0);
    delta * (1.0 - super::motion::ease_out_cubic(progress))
}

fn row_stagger(len: usize) -> Duration {
    // A direct pair swap is one gesture; larger reshuffles get bounded stagger.
    if len <= 2 {
        return Duration::ZERO;
    }
    let nanos = (MAX_STAGGER_TOTAL.as_nanos() / (len - 1) as u128).min(MAX_ROW_STAGGER.as_nanos());
    Duration::from_nanos(nanos as u64)
}

struct MovingRow {
    row: AnimatedRow,
    delta: f64,
    delay: Duration,
}

#[derive(Default)]
struct Animation {
    started: Option<Instant>,
    warmup: u8,
    rows: Vec<AnimatedRow>,
    moving: Vec<MovingRow>,
}

fn animate_list(list: &ListBox, motion: &ListMotion, before: ListPositions) {
    let current_order = rows(list)
        .iter()
        .map(|row| row.widget_name().to_string())
        .collect::<Vec<_>>();
    if before.order.is_empty() || before.order == current_order || !list.is_mapped() {
        return;
    }
    // Only a real order change supersedes the previous visual generation.
    cancel(list, motion);
    let generation = motion.begin();
    let state = Rc::new(RefCell::new(Animation::default()));
    let motion = motion.clone();
    list.add_tick_callback(move |list, _| {
        let mut state = state.borrow_mut();
        if motion.generation.get() != generation {
            return glib::ControlFlow::Break;
        }
        let Some(started_at) = state.started else {
            // Sorting invalidates layout as well as child order. Leave one frame
            // for the new allocations before measuring the visual deltas.
            state.warmup += 1;
            if state.warmup < 2 {
                return glib::ControlFlow::Continue;
            }
            list.add_css_class("watch-list-moving");
            let mut prepared = Vec::new();
            let mut pending = Vec::new();
            for row in rows(list) {
                let Ok(row) = row.downcast::<AnimatedRow>() else {
                    continue;
                };
                if !row.is_mapped() {
                    continue;
                }
                let Some(previous_y) = before.y.get(row.widget_name().as_str()) else {
                    continue;
                };
                let delta = *previous_y - row.allocation().y() as f64;
                row.set_animated(true);
                row.set_motion(delta);
                prepared.push(row.clone());
                if delta.abs() >= 0.5 {
                    pending.push((row, delta));
                }
            }
            if pending.is_empty() {
                list.remove_css_class("watch-list-moving");
                for row in prepared {
                    row.cancel();
                }
                motion.finish(generation);
                return glib::ControlFlow::Break;
            }
            state.rows = prepared;
            let stagger = row_stagger(pending.len());
            state.moving = pending
                .into_iter()
                .enumerate()
                .map(|(index, (row, delta))| MovingRow {
                    row,
                    delta,
                    delay: stagger.mul_f64(index as f64),
                })
                .collect();
            state.started = Some(Instant::now());
            return glib::ControlFlow::Continue;
        };
        let elapsed = started_at.elapsed();
        let total = REORDER_DURATION + state.moving.last().map(|row| row.delay).unwrap_or_default();
        if elapsed >= total {
            list.remove_css_class("watch-list-moving");
            for row in &state.rows {
                row.cancel();
            }
            motion.finish(generation);
            return glib::ControlFlow::Break;
        }
        for moving in &state.moving {
            let local = elapsed.saturating_sub(moving.delay);
            moving.row.set_motion(reorder_offset(moving.delta, local));
        }
        glib::ControlFlow::Continue
    });
}

/// Animate the visual transition after the caller has applied the new sort.
pub(crate) fn animate_sorted(
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    before: SortPositions,
) {
    for (id, ui) in watches.borrow().iter() {
        animate_list(
            &ui.list_box,
            &ui.motion,
            before.lists.get(id).cloned().unwrap_or_default(),
        );
    }
}

pub(crate) fn status(list: &ListBox, motion: &ListMotion) -> serde_json::Value {
    let mut offsets = serde_json::Map::new();
    let mut offset_max: f64 = 0.0;
    for row in rows(list) {
        let Ok(row) = row.downcast::<AnimatedRow>() else {
            continue;
        };
        let offset = row.offset();
        offset_max = offset_max.max(offset.abs());
        offsets.insert(
            row.widget_name().to_string(),
            serde_json::json!({
                "offset": offset,
                "animating": row.animating(),
                "y": row.allocation().y(),
            }),
        );
    }
    serde_json::json!({
        "generation": motion.generation.get(),
        "active": motion.active.get(),
        "offset_max": offset_max,
        "rows": offsets,
    })
}

#[cfg(test)]
mod tests {
    use super::{reorder_offset, row_stagger, MAX_STAGGER_TOTAL, REORDER_DURATION};
    use std::time::Duration;

    #[test]
    fn reorder_offsets_ease_from_the_old_position_to_zero() {
        assert_eq!(reorder_offset(90.0, Duration::ZERO), 90.0);
        assert_eq!(reorder_offset(-90.0, Duration::ZERO), -90.0);
        assert!(reorder_offset(90.0, Duration::from_millis(60)).abs() < 90.0);
        assert_eq!(reorder_offset(90.0, Duration::from_millis(120)), 0.0);
        assert_eq!(reorder_offset(90.0, Duration::from_millis(500)), 0.0);
    }

    #[test]
    fn stagger_is_bounded_for_short_and_long_lists() {
        assert_eq!(row_stagger(0), Duration::ZERO);
        assert_eq!(row_stagger(1), Duration::ZERO);
        assert_eq!(row_stagger(2), Duration::ZERO);
        assert!(row_stagger(8) > Duration::ZERO);
        assert!(row_stagger(8) * 7 <= MAX_STAGGER_TOTAL);
        assert!(row_stagger(100) * 99 <= MAX_STAGGER_TOTAL);
        assert_eq!(
            REORDER_DURATION + MAX_STAGGER_TOTAL,
            Duration::from_millis(180)
        );
    }
}
