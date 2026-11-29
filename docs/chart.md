# Chart navigation and measuring

The price chart and the equity chart share the same measure tool. The price
chart also supports zooming and panning.

## Zoom and pan

- Scroll to zoom the price chart in or out.
- Drag to pan through the loaded bars.
- Press `F` to fit the whole loaded series. This also returns the view to the
  latest bars.
- The zoom window is clamped to the data that is actually loaded. Zooming out
  never stores a window larger than the series, so zooming back in responds
  immediately.
- Zoom and pan are session-only; they are not written to `ui.toml`.

## Measure

- **Shift-click** on the price or equity chart to set the start point.
- Move the pointer to preview the measurement.
- **Click** again to lock the end point.
- **Esc** clears the measurement. A plain click after a locked measurement
  also clears it. Shift-click starts a new measurement.
- Switching symbol, timeframe, range, or view clears the measurement.

The overlay shows:

- price change in dollars
- percentage change from the start point
- start and end values
- number of bars in the selected range
- elapsed wall-clock time

The x position snaps to the nearest candle or equity point. The y position uses
the pointer price, so the measurement can start and end between bar closes.

Measurements are ephemeral. They are not persisted and are not written to the
equity cache. If one endpoint scrolls out of view, the overlay is hidden until
both endpoints are visible again.

The price chart hint shows the current shortcuts. The same shortcuts apply
while the Search field is not focused.
