# Layout and window chrome

## Side rails and panes

The main window has two thin vertical rails:

- **Left rail:** Positions and Orders selectors.
- **Right rail:** Watchlists selector.

Both content panes start collapsed. Clicking a rail icon opens its pane.
Clicking the active Positions or Orders icon again collapses the left pane.
Clicking the other left icon switches tabs without a horizontal tab header.
The Watchlists icon toggles the right pane.

The active rail button is highlighted while its pane is open. The panes are
session-only: every launch starts with both collapsed, and pane widths reset to
their defaults.

## Resizing

Each side pane has a narrow divider next to the chart:

- Drag the left divider to resize the positions/orders pane.
- Drag the right divider to resize the watchlist pane.

Panes enforce a minimum width. When the window is resized, the chart viewport
shrinks first. Once the chart reaches its minimum, the window's minimum width
prevents further shrinking rather than clipping a pane. Side-pane content uses
internal scrolling so it never forces an unexpected width.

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
