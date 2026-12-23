# Keybinds

Every application shortcut is remappable from **Settings → Shortcuts**.
Bindings are stored in `ui.toml`.

![Keybind editor](keybinds.png)

## Defaults

| Action | Default |
|---|---|
| Open asset search | `Ctrl+F`, `/` |
| Open settings | `Ctrl+,`, `F1` |
| Rerender and refresh chart and quotes | `Ctrl+R`, `F5` |
| Toggle chart / equity view | `Ctrl+E` |
| Open developer panel | `Ctrl+Shift+D` |
| Open price alerts | `A` |
| Open drawing menu | `D` |
| Drawing tools | `V` cursor, `H` horizontal, `T` trend, `R` rectangle, `B` Fibonacci |
| Undo / redo drawings | `Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y` |
| Delete selected drawing | `Delete` |
| Clear chart interaction | `Esc` |
| Fit chart, including the candle-offset margin | `F` |
| Replay play / pause | `Space` |
| Replay previous / next bar | `Left`, `Right` |
| Chart timeframes | `1` 1m, `2` 5m, `3` 15m, `4` 1h, `5` 1D |
| Equity ranges | `1` 1D, `2` 1W, `3` 1M, `4` 3M, `5` 1Y, `6` ALL |
| Toggle positions/orders pane | `Ctrl+Shift+P` |
| Toggle watchlist pane | `Ctrl+Shift+W` |
| Delete focused watchlist symbol | `Delete` |

Chart and equity shortcuts may share a key because only one view is active.
Global actions cannot reuse a key that another action uses.

## Editing

1. Open Settings.
2. Choose **Shortcuts** in the sidebar.
3. Click a binding chip to replace that key, or **+** to add another.
4. Press the new key combination. `Esc` cancels.
5. If another action already uses that combination, the change is rejected.
6. Use the **×** button beside a chip to remove that binding.

Each action supports up to three bindings. Adding a key appends it; replacing a
chip leaves the action's other bindings alone. Use the reset button on a row to
restore all of that action's defaults, or **Reset all** to restore every
action. For example, search starts with `Ctrl+F` and `/`; adding `Ctrl+K`
keeps both defaults.

All bindings require a non-modifier key. Modifier-only presses are ignored.

## Focus rules

- **Global** actions such as refresh, settings, developer panel, and view
  switching work even while a text field has focus.
- **App** actions such as search, alerts, drawing undo, and watchlist deletion
  are ignored while an editable widget has focus, so typing `/` or letters
  does not trigger navigation. Chart actions follow the same rule.
- `Delete` removes the focused watchlist row when the watchlist has focus and
  removes the selected drawing when the chart has focus. Both actions are
  remappable and can share a key.
- `Esc` cancels an armed Volume Profile fixed-range selection, then cancels
  replay start selection or exits active replay, before clearing other chart
  interactions. Replay playback shortcuts are handled only while replay is
  active; outside replay, Space and arrow keys keep their normal GTK behavior.
- `Esc` closes every dialog from the shared dialog helper. Sign-in, the
  keybind capture, and the theme editor keep their own Escape behavior. Esc
  also closes the asset-search modal and restores the previously focused widget.
- Wheel gestures remain pointer input and are not remappable. Plain scroll
  zooms the time axis, **Shift+scroll** pans horizontally (including trackpad
  swipes), **Ctrl+scroll** free-zooms both axes, and **Alt+scroll** zooms only
  the price axis. Scrolling over the right price axis also zooms Y only. Cmd is
  accepted alongside Ctrl on macOS. XY or Y-only gestures visibly turn Auto off
  when necessary.

## Configuration

Bindings are written as action IDs:

```toml
[keybinds]
"app.search" = ["Ctrl+F", "/"]
"chart.fit" = ["F"]
"pane.toggle_table" = ["Ctrl+Shift+P"]
"pane.toggle_watchlist" = ["Ctrl+Shift+W"]
"watchlist.delete_symbol" = ["Delete"]
"timeframe.1min" = ["1"]
"equity.range_all" = ["6"]
```

Unknown action IDs and invalid bindings are ignored; missing actions keep
their defaults. Editing the file while the app is running takes effect after a
restart or by reopening the settings dialog after saving.
