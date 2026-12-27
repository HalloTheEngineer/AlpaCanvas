use super::*;

fn columns() -> WatchColumns {
    WatchColumns::default()
}

/// A start with room to move in both directions.
fn wide() -> WatchColumns {
    WatchColumns {
        chg: 96,
        ext: 96,
        market_cap: 96,
        ..WatchColumns::default()
    }
}

#[test]
fn dragging_a_divider_right_moves_it_right() {
    let start = wide();
    let moved = resized_columns(
        &start,
        WatchColumn::Last,
        WatchColumn::Change,
        12,
        start.last,
        start.chg,
    );
    assert_eq!(moved.last, start.last + 12);
    assert_eq!(moved.chg, start.chg - 12);
    assert_eq!(moved.last + moved.chg, start.last + start.chg);
}

#[test]
fn flexible_last_uses_its_actual_allocation_and_reverses() {
    let start = columns();
    let moved = resized_columns(&start, WatchColumn::Last, WatchColumn::Change, -20, 300, 46);
    assert_eq!(moved.last, WatchColumns::MAX);
    assert_eq!(moved.chg, 66);
    let reversed = resized_columns(&moved, WatchColumn::Last, WatchColumn::Change, 20, 280, 66);
    assert_eq!(reversed.last, WatchColumns::MAX);
    assert_eq!(reversed.chg, 46);
}

#[test]
fn flexible_last_keeps_the_saved_preference_bounded() {
    let start = columns();
    let moved = resized_columns(&start, WatchColumn::Last, WatchColumn::Change, 500, 300, 46);
    assert_eq!(moved.last, WatchColumns::MAX);
    assert_eq!(moved.chg, WatchColumns::MIN);
}

#[test]
fn the_price_column_keeps_room_for_two_decimals() {
    let start = columns();
    let moved = resized_columns(&start, WatchColumn::Last, WatchColumn::Change, -80, 58, 100);
    assert_eq!(moved.last, WatchColumns::LAST_MIN);
    assert_eq!(moved.chg, 102);
    let moved = resized_columns(
        &start,
        WatchColumn::Change,
        WatchColumn::Extended,
        -80,
        58,
        46,
    );
    assert_eq!(moved.chg, WatchColumns::MIN);
    assert_eq!(moved.ext, 62);
}

#[test]
fn neighbors_stop_at_the_configured_limits() {
    let start = wide();
    let moved = resized_columns(&start, WatchColumn::Last, WatchColumn::Change, 40, 158, 60);
    assert_eq!(moved.last, WatchColumns::MAX);
    assert_eq!(moved.chg, WatchColumns::MIN);
}

#[test]
fn any_pair_of_visible_columns_resizes() {
    // A market-cap column added after Ext is resizable against it.
    let start = wide();
    let moved = resized_columns(
        &start,
        WatchColumn::Extended,
        WatchColumn::MarketCap,
        12,
        start.ext,
        start.market_cap,
    );
    assert_eq!(moved.ext, start.ext + 12);
    assert_eq!(moved.market_cap, start.market_cap - 12);
}

#[test]
fn hit_testing_uses_only_the_numeric_content_edges() {
    let boundaries = [
        (WatchBoundary { index: 1 }, 180.0),
        (WatchBoundary { index: 2 }, 260.0),
        (WatchBoundary { index: 3 }, 320.0),
    ];
    assert_eq!(nearest_boundary(&boundaries, 100.0, 10.0), None);
    assert_eq!(
        nearest_boundary(&boundaries, 179.0, 10.0),
        Some(WatchBoundary { index: 1 })
    );
    assert_eq!(
        nearest_boundary(&boundaries, 260.0, 10.0),
        Some(WatchBoundary { index: 2 })
    );
    assert_eq!(nearest_boundary(&boundaries, 220.0, 10.0), None);
}

#[test]
fn dropping_a_column_where_it_already_is_keeps_its_place() {
    let mut columns = columns();
    let before = columns.order()[1];
    assert!(!columns.move_column(before, Some(before)));
    assert_eq!(columns.order()[0], WatchColumn::Last);
    assert_eq!(columns.order()[1], WatchColumn::Change);
}

#[test]
fn dragging_left_lands_before_the_previous_column() {
    let mut columns = columns();
    // Next sits four places along; dragging it onto Chg% must not send it to
    // the end, which is what made a left drag jump to the far right.
    assert!(columns.move_column(WatchColumn::Earnings, Some(WatchColumn::Change)));
    assert_eq!(
        columns.order()[..4],
        [
            WatchColumn::Last,
            WatchColumn::Earnings,
            WatchColumn::Change,
            WatchColumn::Extended
        ]
    );
    assert_eq!(columns.order().len(), WatchColumn::OPTIONAL.len());
}

#[test]
fn moving_a_column_changes_the_order_once() {
    let mut columns = columns();
    assert!(columns.move_column(WatchColumn::MarketCap, Some(WatchColumn::Last)));
    assert_eq!(
        columns.order()[..2],
        [WatchColumn::MarketCap, WatchColumn::Last]
    );
    assert!(!columns.move_column(WatchColumn::MarketCap, Some(WatchColumn::Last)));
    // Symbol can never be reordered or hidden.
    assert!(!columns.move_column(WatchColumn::Symbol, None));
    assert_eq!(columns.visible()[0], WatchColumn::Symbol);
}

#[test]
fn hiding_keeps_a_column_in_place_for_later() {
    let mut columns = columns();
    assert!(columns.move_column(WatchColumn::Volume, Some(WatchColumn::Last)));
    columns.set_hidden(WatchColumn::Volume, true);
    assert!(!columns.visible().contains(&WatchColumn::Volume));
    assert_eq!(columns.order()[0], WatchColumn::Volume);
    columns.set_hidden(WatchColumn::Volume, false);
    assert_eq!(columns.visible()[1], WatchColumn::Volume);
    assert!(columns.needs_metrics());
}

#[test]
fn reset_returns_the_builtin_columns() {
    let mut columns = columns();
    columns.set_hidden(WatchColumn::Change, true);
    columns.move_column(WatchColumn::Earnings, Some(WatchColumn::Last));
    assert!(columns.reset_columns());
    assert!(!columns.reset_columns());
    assert_eq!(
        columns.visible(),
        vec![
            WatchColumn::Symbol,
            WatchColumn::Last,
            WatchColumn::Change,
            WatchColumn::Extended,
            WatchColumn::Earnings,
        ]
    );
}
