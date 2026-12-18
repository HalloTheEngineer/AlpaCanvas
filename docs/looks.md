# Looks

AlpaCanvas has two selectable shells. A **look** decides where the widgets
live and how the window chrome is styled. Themes and fonts stay independent:
any look can use any palette, interface font preset, and numeric font.

![The TradingView-style look](tradingview-look.png)

## Choosing a look

Open **Settings → Appearance → Layout** and pick one:

| Look | Shell |
|---|---|
| `classic` | Side rails, left positions/orders pane, right watchlist pane (default) |
| `tradingview` | Compact top bar, left drawing rail, right watchlist, bottom positions/orders panel |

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

- **Left rail:** positions and orders selectors. A pane opens next to the rail;
  clicking the active icon collapses it again.
- **Right rail:** color-coded watchlists plus **+**. The same rail switches
  lists and renames or deletes them from the context menu.
- The watchlist pane uses the same compact four-column rows, round logos, and
  draggable `Symbol / Last / Chg% / Ext` header as the TradingView-style look.
- Equity, day P&L, buying power, and the market clock sit in a strip below the
  chart.
- Both content panes start collapsed on a first launch; later launches
  restore whether each pane was open and its saved width (see
  [`layout.md`](layout.md#persistence)).
- Keyboard: `Ctrl+Shift+P` toggles positions/orders, `Ctrl+Shift+W` toggles the
  watchlist.

See [`layout.md`](layout.md) for the pane and resizing details.

## TradingView-style

This look follows the familiar TradingView layout without using any
TradingView logos or assets. It is an unofficial, read-only interpretation.

- **Compact top bar:** symbol search, timeframe, chart style, indicators, and
  chart controls, with slimmer padding and flat icon buttons.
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
- **Bottom positions/orders panel:** one pane below the chart with
  **Positions** and **Orders** tabs, an **Active** label, and a **Full** button
  that opens the detached table window.

![Settings in the TradingView-style look](tradingview-settings.png)

Settings keeps the same sidebar categories and grouped controls, with compact
rows: labels, descriptions, and controls use the TradingView-style spacing.

The bottom panel starts open at a comfortable height on a first launch and
restores its saved height, tab, and open state afterwards. Click the active tab
or its rail icon to collapse it; the header stays visible and clicking a tab or
`Ctrl+Shift+P` brings the table back. `Ctrl+Shift+W` focuses and toggles the
watchlist pane.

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
