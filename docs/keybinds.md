# Keybinds

Every application shortcut is remappable from **Settings → Keybinds**.
Bindings are stored in `ui.toml`.

![Keybind editor](keybinds.png)

## Defaults

| Action | Default |
|---|---|
| Focus symbol search | `Ctrl+F`, `/` |
| Open settings | `Ctrl+,`, `F1` |
| Refresh chart and quotes | `Ctrl+R`, `F5` |
| Toggle chart / equity view | `Ctrl+E` |
| Open developer panel | `Ctrl+Shift+D` |
| Open price alerts | `A` |
| Open drawing menu | `D` |
| Drawing tools | `V` cursor, `H` horizontal, `T` trend, `R` rectangle, `B` Fibonacci |
| Undo / redo drawings | `Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y` |
| Delete selected drawing | `Delete` |
| Clear chart interaction | `Esc` |
| Fit chart | `F` |
| Chart timeframes | `1` 1m, `2` 5m, `3` 15m, `4` 1h, `5` 1D |
| Equity ranges | `1` 1D, `2` 1W, `3` 1M, `4` 3M, `5` 1Y, `6` ALL |

Chart and equity shortcuts may share a key because only one view is active.
Global actions cannot reuse a key that another action uses.

## Editing

1. Open Settings.
2. Scroll to **Keybinds**.
3. Click the binding button for an action.
4. Press the new key combination. `Esc` cancels.
5. If another action already uses that combination, the change is rejected.

Use the reset button on a row to restore one default, or **Reset all** to
restore every default. Customizing an action replaces all of its default
bindings; for example, remapping search to `Ctrl+K` removes `/`.

All bindings require a non-modifier key. Modifier-only presses are ignored.

## Focus rules

- **Global** actions such as refresh, settings, developer panel, and view
  switching work even while a text field has focus.
- **App** actions such as search, alerts, and drawing undo are ignored while an
  editable widget has focus, so typing `/` or letters does not trigger
  navigation. Chart actions follow the same rule.
- Dialog-local `Esc` still closes the dialog. `Delete` on a focused watchlist
  row still removes that row.
- Scroll-to-zoom remains a pointer gesture and is not remappable.

## Configuration

Bindings are written as action IDs:

```toml
[keybinds]
"app.search" = ["Ctrl+F", "/"]
"chart.fit" = ["F"]
"timeframe.1min" = ["1"]
"equity.range_all" = ["6"]
```

Unknown action IDs and invalid bindings are ignored; missing actions keep
their defaults. Editing the file while the app is running takes effect after a
restart or by reopening the settings dialog after saving.
