# Layout and window chrome

AlpaCanvas has two shells. This page describes the default **Classic** look.
Settings **Appearance → Layout** switches to the compact TradingView-style look,
where the drawing rail sits on the left, the watchlist on the right, and the
positions/orders table spans the bottom below the chart. See
[`looks.md`](looks.md) for the switch, storage, and pane placement.

## Side rails and panes

The main window has two thin vertical rails:

- **Left rail:** Positions and Orders selectors.
- **Right rail:** Color-coded watchlist entries and a permanent **+** to
  create a watchlist.

Both content panes start collapsed. Clicking a rail icon opens its pane.
Clicking the active Positions or Orders icon again collapses the left pane.
Clicking the other left icon switches tabs without a horizontal tab header.
Clicking a color-coded watchlist entry selects that list and opens the right
pane. Clicking the selected entry again closes the pane. Right-click a
watchlist entry to rename or delete it.

In the Classic look the right-pane header reads `Watchlists - <name>` for the
selected list; the TradingView-style look replaces that text with a
`● <name> ▾` picker. Either header's **+** appends the current chart symbol to
the selected list. The watchlist content shows only the selected list.

The active pane toggle is highlighted while its pane is open, and the selected
watchlist entry is highlighted in the rail. A first launch starts with both
panes collapsed; after that their state is restored (see
[Persistence](#persistence)).

## Resizing

Each side pane has a narrow divider next to the chart:

- Drag the left divider to resize the positions/orders pane.
- Drag the right divider to resize the watchlist pane.
- Dragging follows the pointer one-to-one.
- A pane can grow until the chart reaches its minimum width; there is no fixed
  pane maximum.
- A pane stops shrinking when its own content reaches its minimum width. The
  table scrolls horizontally and watchlist labels ellipsize so the pane can
  become quite narrow.

When a pane is collapsed, it leaves the layout entirely after the close tween.
The chart then uses all remaining width.

When the window is resized, the chart viewport shrinks first. Once the chart
reaches its minimum, the window's minimum width prevents further shrinking
rather than clipping a pane.

The chart toolbar uses compact timeframe labels and hides or ellipsizes long
labels at narrow widths so the chart can shrink cleanly.

## Persistence

Window size, maximized state, and every pane choice survive a restart. They
live in a `[layout]` table in `ui.toml`. AlpaCanvas writes them three
quarters of a second after the last drag or resize and again when the window
closes.

| Key | Meaning |
|---|---|
| `window_width`, `window_height` | Last unmaximized window size |
| `window_maximized` | Open maximized next launch |
| `watch_open`, `watch_width` | Right watchlist pane visibility and width |
| `watch_scroll` | Right pane vertical scroll offset |
| `selected_list` | Active watchlist name |
| `table_open` | Table pane visibility |
| `table_width`, `table_height` | Classic left pane width / TradingView bottom pane height |
| `table_tab` | `"positions"` or `"orders"` |

The window position is not restored; the desktop decides where a new window
appears.

Without a `[layout]` table the look decides the start state: Classic opens no
panes and TradingView opens the watchlist and the bottom table. Fields are read
one by one, so a partial or malformed table keeps the rest of `ui.toml`;
unknown keys are ignored and out-of-range values are clamped.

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
