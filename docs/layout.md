# Layout and window chrome

AlpaCanvas has two shells. This page describes the default **Classic** look.
Settings **Appearance → Layout** switches to the compact TradingView-style look,
where the drawing rail sits on the left, the watchlist on the right, and the
Account positions/orders table spans the bottom below the equity chart. See
[`looks.md`](looks.md) for the switch, storage, and pane placement.

![Account equity with the Classic positions pane](account.png)

## Side rails and panes

The Positions/Orders selectors and table belong to the **Account** tab. In
Classic, Account has a thin left rail with the Positions and Orders selectors;
the table opens beside the equity chart. Price charts, Heatmap, News, Screener,
Overview, and the launcher hide both the selectors and the table, so the active
page reclaims that space. Switching back to Account restores the saved table
tab, open/collapsed state, and dimensions.

The separate **Right rail** is independent of the Account table and keeps its
own saved state. It contains color-coded watchlist entries and a permanent **+**
to create a watchlist.
Clicking a color-coded entry selects that list and opens the right pane.
Clicking the selected entry again closes the pane. Right-click a watchlist entry
to rename or delete it.

On Account, clicking a Positions or Orders icon opens its pane. Clicking the
active icon again collapses it; clicking the other icon switches table tabs
without a horizontal tab header. The TradingView-style look places these same
selectors in the Account bottom-panel header instead. `Ctrl+Shift+P` toggles the
table only while Account is active and does nothing on every other tab.
`Ctrl+Shift+W` continues to toggle the watchlist independently.

In the Classic look the right-pane header reads `Watchlists - <name>` for the
selected list; the TradingView-style look replaces that text with a
`● <name> ▾` picker. Either header's **+** appends the current chart symbol to
the selected list. The watchlist content shows only the selected list.

The active pane toggle is highlighted while its pane is open, and the selected
watchlist entry is highlighted in the rail. A first Classic launch starts with
both content panes collapsed; after that their state is restored (see
[Persistence](#persistence)). Hiding the Account table on another tab does not
change its saved open state.

The top account statistics strip is independent of this pane. **Equity**, **Day
P&L**, **Buying Power**, **Positions**, and **Market** keep their existing
placement and values when switching tabs or collapsing the table.

## Resizing

Each content pane has a narrow divider next to the active chart or page:

- On Account, drag the left divider to resize the Classic positions/orders pane.
- Drag the right divider to resize the watchlist pane.
- Dragging follows the pointer one-to-one.
- A pane can grow until the chart reaches its minimum width; there is no fixed
  pane maximum.
- A pane stops shrinking when its own content reaches its minimum width. The
  table scrolls horizontally and watchlist labels ellipsize so the pane can
  become quite narrow.

When a pane is collapsed, it leaves the layout entirely after the close tween.
The Account equity chart then uses all remaining width. Leaving Account also
hides the table immediately, including when a close or open tween is running,
without overwriting its saved dimensions.

When the window is resized, the chart viewport shrinks first. Once the chart
reaches its minimum, the window's minimum width prevents further shrinking
rather than clipping a pane.

The chart toolbar uses compact timeframe labels and hides or ellipsizes long
labels at narrow widths so the chart can shrink cleanly.

## Persistence

Window size, maximized state, and pane preferences survive a restart and are
stored in the `[layout]` table in `ui.toml`. Resizing the watchlist divider saves
your preferred width. On restart or in a smaller window, the drawer may narrow
to leave room for the chart; it returns to your preferred width when there is
space again. Closing or collapsing the drawer also keeps that preference.
Layout changes are written after a short pause and flushed at window close.

| Key | Meaning |
|---|---|
| `window_width`, `window_height` | Last unmaximized window size |
| `window_maximized` | Open maximized next launch |
| `watch_open`, `watch_width` | Right watchlist pane visibility and width |
| `watch_scroll` | Right pane vertical scroll offset |
| `selected_list` | Active watchlist name |
| `table_open` | Saved Account table open/collapsed state |
| `table_width`, `table_height` | Classic Account left pane width / TradingView Account bottom pane height |
| `table_tab` | Saved Account table tab: `"positions"` or `"orders"` |

The window position is not restored; the desktop decides where a new window
appears.

Without a `[layout]` table the look decides the start state: Classic opens no
panes and TradingView opens the watchlist and the Account bottom table. Fields
are read one by one, so a partial or malformed table keeps the rest of
`ui.toml`; unknown keys are ignored and out-of-range values are clamped.
These table settings are restored only when Account is active; other tabs never
show the pane or rewrite its saved size merely by being visible.

```toml
[layout]
window_width = 1400
window_height = 900
window_maximized = false
watch_open = true
watch_width = 320
watch_scroll = 0
table_open = true
table_height = 320
table_width = 348
table_tab = "positions"
selected_list = "Main"
```

The window size is clamped to 600–16384 pixels, the watchlist pane to
180–4000, and the table pane to 120–4000. Watchlist scroll offsets clamp to
zero and above.

## Window chrome

By default, every window is borderless with the same custom chrome:

- app icon and title
- draggable title area
- close button
- resize edges

This applies to the main window, Settings, About, price alerts, sign-in,
custom equity ranges, the full positions/orders window, and watchlist
prompts.

Secondary windows expose only a close action. The main window keeps minimize,
maximize, and close.

Set `ALPA_NATIVE_DECORATIONS=1` to use the desktop's native title bar for the
main window and every secondary window.
