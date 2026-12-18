# Market heatmap

AlpaCanvas opens the market heatmap as a workspace tab beside the chart. The
tab is non-modal and stays open while you use other tabs. The heatmap is
read-only: it never places or changes an order.

![The S&P 500 heatmap coloured by daily move](heatmap.png)

## Sources

The sidebar lists three kinds of maps:

- **Portfolio** sizes every open position by absolute market value and follows
  the live quotes already streaming into AlpaCanvas.
- **Curated indices** cover 61 TradingView symbol sets in the United States,
  the Americas, Europe, Asia-Pacific, and the Middle East and Africa. Names and
  live member counts come from each request.
- **Custom heatmaps** are named symbol lists you type, paste, load from a
  watchlist, or snapshot from an index or the portfolio.

Pick a map in the sidebar or filter the list above it. **Refresh** reloads the
current map; index and custom maps also refresh once a minute while the tab
is active.

## Reading the map

Tiles are laid out as a squarified treemap. Area follows market capitalisation
for index and custom maps, or position market value for the portfolio. **Size →
Equal** gives every tile the same area.

**Colour** picks the metric. Index and custom maps read the full TradingView
set, in this order: **Change 1h, %**, **Change 4h, %**, **Change 1D, %**,
**Performance 1W, %**, **Performance 1M, %**, **Performance 3M, %**,
**Performance 6M, %**, **Performance YTD, %**, **Performance 1Y, %**,
**Pre-market Change, %**, **Post-market Change, %**, **Relative Volume**,
**Volatility 1D, %**, and **Gap, %**. Relative volume is a plain ratio and
reads as `1.62x`; every other metric is a signed percentage. The portfolio
map offers **Change 1D, %** and **Open P&L**; a scan metric picked there falls
back to the daily change.

**Scale** controls the colour buckets. **Auto** derives seven buckets from the
map's own moves, the way TradingView's stock heatmap does: the 95th percentile
is snapped to a round step, giving a neutral band for flat tiles and three
ranges per side. Picking ±1% to ±10% fixes the outer legend label instead.
Tiles use TradingView's seven palette colours — one flat colour per bucket,
never a gradient — and the legend under the map labels every bucket. A tile
with no value stays neutral.

**Sectors** groups tiles by sector and draws a header over each group when the
group is large enough. Turn it off for one continuous layout.

Large tiles show the company logo above a centered ticker and percentage, the
way TradingView's heatmap does. Smaller tiles keep the ticker and percentage
centered and drop the logo; labels shrink to fit before they are ellipsized.
Tile colours follow TradingView's seven-bucket green/red palette in both
themes, so a move lands on the same colour as it would on the stock heatmap.

Index maps list one row per company. When TradingView returns several share
classes, the listing it flags as primary survives: GOOGL replaces GOOG, FOX
replaces FOXA, and NWS replaces NWSA. A non-primary row with no sibling, such
as BRK.B, stays. Custom maps keep every ticker you type, so you can still chart
both classes deliberately.

## Sector focus and zoom

Click a sector header to focus that sector: the map redraws with only its
companies and the header switches to an **← Sector** button that returns to the
whole map. **Esc** does the same. A focused map keeps the same area weighting,
so the largest companies stay the largest tiles.

Scroll over the map to zoom between 1× and 256×; **Ctrl+scroll** remains an
alias. The point under the pointer stays fixed. As tiles grow, the ticker,
percentage, and logo appear and scale up to a readable ceiling instead of
turning into oversized text; even a tile that is too small at 1× eventually
shows its identity. The tile gap stays one screen pixel at every zoom level.
Drag to pan while zoomed; **Ctrl+drag** remains an alias. A drag beyond the
click threshold does not activate a tile. **Esc** or the **All sectors** button
resets both zoom and focus.

Hover a tile to see its ticker, name, price, the selected metric, market cap or
position value, and open P&L. Click a tile to load that symbol on the main
chart; the heatmap stays open.

## Custom heatmaps

Choose **New custom heatmap**, then type or paste symbols one per line or
separated by commas. You can also **Append** the contents of a watchlist.
Names must be unique and up to 40 characters; a map can hold up to 600 symbols
and AlpaCanvas stores up to 24 maps.

**Save as custom…** snapshots the map on screen — an index, a custom list, or
the portfolio — into a new list. Saving the same source twice picks a free
name, such as "S&P 500 copy 2", instead of overwriting the first one.
**Edit…** renames, adds, removes, and deletes a custom map.

Plain tickers resolve to their primary US listing. Prefix any other exchange
with its TradingView code:

```text
AAPL
MSFT
XETR:SAP
TSE:7203
HKEX:700
LSE:HSBA
```

Symbols the scanner cannot resolve are listed under the header and left off the
map.

## Non-US listings

American major listings (NASDAQ, NYSE, AMEX, ARCA, BATS, CBOE) drop the
exchange prefix and load as plain tickers. Every other listing stays
exchange-qualified, so a click charts the intended venue rather than a
same-ticker company elsewhere.

Exchange-qualified symbols need **Settings → Market data → Source →
TradingView**. In Alpaca mode, clicking a foreign tile leaves the chart alone
and shows a short hint instead.

## Data and limits

Index and custom maps come from TradingView's unofficial public scanner. It
needs no account, may be delayed, and its symbol sets can change without
notice; the curated index table is a snapshot of what worked when it was
reviewed. Market caps are converted to US dollars. The largest curated index
asks for up to 4,000 rows.

The portfolio map uses Alpaca positions and the same quotes as the watchlist.
Short positions keep their absolute market value and the instrument's own price
move, and open P&L comes from the position.

The heatmap saves its last source, metric, size, scale, and sector setting, plus
every custom list, in `heatmaps.toml` next to `alerts.toml` in the
configuration directory. Its tab is restored with the rest of the
[workspace](tabs.md).
