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

The right-pane header reads `Watchlists - <name>` for the selected list. Its
**+** appends the current chart symbol to that list. The watchlist content
shows only the selected list.

The active pane toggle is highlighted while its pane is open, and the selected
watchlist entry is highlighted in the rail. The panes are session-only: every
launch starts with both collapsed, and pane widths reset to their defaults.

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
