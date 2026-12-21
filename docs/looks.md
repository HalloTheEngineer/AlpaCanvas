# Looks

AlpaCanvas has two selectable shells. A **look** decides where the widgets
live and how the window chrome is styled. Themes and fonts stay independent:
any look can use any palette, interface font preset, and numeric font.

![The TradingView-style look](tradingview-look.png)

## Choosing a look

Open **Settings → Appearance → Layout** and pick one:

| Look | Shell |
|---|---|
| `classic` | Side rails, Account-left positions/orders pane, right watchlist pane (default) |
| `tradingview` | Compact top bar, left drawing rail, right watchlist, Account bottom positions/orders panel |

The selection is written to `ui.toml` as `look = "classic"` or
`look = "tradingview"`. Missing or unknown values fall back to `classic`.

Theme colors, spacing, and the compact CSS apply immediately. Widget placement
uses the look that was active at startup, so **restart AlpaCanvas** to move
panes into their new positions. Settings shows a note after a switch.

Selecting **TradingView-style** also switches the theme to the built-in
`tradingview` dark preset. The theme dropdown refreshes on the spot, and you can
pick any other theme afterwards without leaving the look.

## Classic

The classic shell keeps the full-height side rails:

- **Account left rail:** positions and orders selectors. A pane opens next to
  the equity chart; clicking the active icon collapses it again. Both selectors
  and the pane are hidden on every other tab.
- **Right rail:** color-coded watchlists plus **+**. The same rail switches
  lists and renames or deletes them from the context menu.
- The watchlist pane uses the same compact four-column rows, round logos, and
  draggable `Symbol / Last / Chg% / Ext` header as the TradingView-style look.
- Equity, day P&L, buying power, positions, and the market clock keep their
  existing top statistics strip, independent of the Account table pane.
- Both content panes start collapsed on a first launch; later launches
  restore whether each pane was open and its saved width (see
  [`layout.md`](layout.md#persistence)).
- Keyboard: `Ctrl+Shift+P` toggles positions/orders only on Account and does
  nothing elsewhere; `Ctrl+Shift+W` toggles the watchlist independently.

See [`layout.md`](layout.md) for the pane and resizing details.

## TradingView-style

This look follows the familiar TradingView layout without using any
TradingView logos or assets. It is an unofficial, read-only interpretation.

- **Compact top bar:** symbol search, timeframe, chart style, indicators, and
  chart controls, with compact horizontal spacing, 4 logical pixels of top and
  bottom padding, and flat icon buttons.
- **Account popover:** the equity, day P&L, buying power, and market-clock
  figures move from the strip into the grid icon next to the window controls.
  Click it to see the same live values.
- **Left drawing rail:** cursor, trend line, horizontal line, rectangle, and
  Fibonacci tools. The rail stays visible and mirrors the drawing menu and
  keyboard selection.
- **Right watchlist:** the header shows a `● <name> ▾` picker; its menu lists
  every list with its color dot and marks the active one with a neutral
  selection band and a check. The selected list scrolls to its symbol. The pane
  opens on a first launch and restores its saved state and width afterwards;
  drag the divider to resize it. Rows are compact and single-line with a round
  logo, last price, daily change, and extended-hours change under a
  `Symbol / Last / Chg% / Ext` header. Drag the **Symbol** header to move the
  numeric block, or the numeric column edges to resize them; see
  [`watchlists.md`](watchlists.md#rows-and-columns).
- **Account bottom positions/orders panel:** one pane below the equity chart
  with **Positions** and **Orders** tabs, an **Active** label, and a **Full**
  button that opens the detached table window. Other tabs hide the whole panel
  and reclaim its space.

![Settings in the TradingView-style look](tradingview-settings.png)

Settings keeps the same sidebar categories and grouped controls, with compact
rows: labels, descriptions, and controls use the TradingView-style spacing.

On Account, the bottom panel starts open at a comfortable height on a first
launch and restores its saved height, tab, and open state afterwards. Click the
active tab to collapse it; the header stays visible and clicking a tab or
`Ctrl+Shift+P` brings the table back. On every other tab the panel is hidden and
the shortcut does nothing. Returning to Account restores the saved state.
`Ctrl+Shift+W` focuses and toggles the watchlist pane independently.

There are no **Buy** or **Sell** buttons. AlpaCanvas is a read-only dashboard,
and the look only changes presentation, not capabilities.

## Storage and compatibility

`look` lives in the same non-secret `ui.toml` as the theme:

```toml
theme = "tradingview"
look = "tradingview"
```

Classic remains the default, so existing configurations keep their layout after
upgrading. Switching back to classic restores the side rails and strip without
discarding watchlists, drawings, indicators, or keybinds.
