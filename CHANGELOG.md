# Changelog

## 0.40.0 — 2026-12-11

### Added

- `bgcolor()` background shading on price overlays: a condition shades the
  full chart height, any other series shades from that price to the top of the
  chart, and `color` and `offset` work like the other drawings.
- `tr()` true range, using the same gap-aware definition as `atr()`.

### Improved

- Background bands draw behind candles, lines, levels, and markers, count as
  one drawing, and add nothing to the chart legend.
- `plotchar()` now points to `plotshape()` instead of reporting only that it
  is unsupported.
- Compile and evaluation messages for drawings include `bgcolor()`.

## 0.39.1 — 2026-12-11

### Changed

- Internal code cleanup only. No behavior or settings change.

### Improved

- Split the watchlist row builder into `watchlist_row.rs` and the
  `watchlist.delete_symbol` key handling into a helper, taking
  `watchlist.rs` from 800 to 680 lines.
- Moved the portfolio, equity-history, and benchmark update handlers into
  `updates_equity.rs`, taking `updates.rs` from 793 to 683 lines.
- Moved the watchlist quote flush and the one-second account tick out of
  `build()` into `timers.rs`, taking `mod.rs` from 800 to 778 lines.

## 0.39.0 — 2026-12-11

### Added

- Up to three keys per action, edited as binding chips: click a chip to
  replace it, use `+` to add another, and `×` to remove a binding.
- Explicit positions/orders and watchlist pane toggles, with defaults
  `Ctrl+Shift+P` and `Ctrl+Shift+W`. Each opens a closed pane, closes it only
  when it is open and focused, and otherwise focuses it without closing.
- Remappable watchlist-row deletion as `watchlist.delete_symbol`, defaulting
  to `Delete`, while a selected drawing still takes precedence.

### Improved

- Resetting one action restores all of its defaults; reset-all restores every
  action.
- New bindings are checked for conflicts across all keys already assigned to
  an action, and each action is capped at three keys.
- Watchlist deletion is ignored while an editable field has focus, so typing
  `Delete` does not remove rows.

### Notes

- `Delete` is shared by drawing deletion and watchlist deletion; focus decides