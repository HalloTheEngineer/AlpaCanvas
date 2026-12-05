# Stock screener

AlpaCanvas has a read-only stock screener backed by TradingView's public
scanner endpoint. It is unofficial, always available, and labelled as such in
the dialog. Filtering and sorting happen on TradingView's side; AlpaCanvas
only renders the result and can load any row on its own chart.

## Open the screener

Click the list icon in the top bar, between News and About. The dialog scans
immediately with the default filters: US stocks sorted by market cap, 100 rows
per page.

## Filters

All filters are optional:

- **Market cap min / max**
- **Price min / max**
- **Volume min**
- **Change % min / max**
- **P/E max**
- **Dividend yield min**
- **RSI min / max**
- **Sector**

Amount fields accept compact input: `10B`, `500M`, `1.5e9`, or
`1,000,000`. A min and max on the same field become a range. If the min is above
the max, they are swapped. **Reset** clears every filter and runs the default
screen.

## Results

The table shows symbol, name, price, change percent, volume, market cap, P/E,
RSI, and sector. Sort by market cap, price, change, volume, P/E, RSI, dividend
yield, or symbol, ascending or descending. Paging is 100 rows at a time; the
total match count is shown next to the page controls.

Click a row to load that symbol on the chart. The dialog closes. Depositary
shares, preferreds, and non-chartable symbols stay visible but are not
activatable.

## Saved screens

Type a name and press **Save** to keep the current filters and sort. Names are
case-insensitive and saving the same name replaces it. Up to 20 screens are
kept in `ui.toml`. Select one from the dropdown to load its filters and
run it. **Delete** removes the selected screen.

## Coverage and limits

- Universe: NASDAQ, NYSE, and AMEX. Ordinary stocks and ADRs are included;
  preferred shares and depositary shares are excluded, and funds are omitted.
- Each request returns at most 500 rows; AlpaCanvas pages 100 at a time.
- Columns and filter support are TradingView's. They can change without notice,
  and quotes may be delayed.
- There is no background polling. Each scan is one request from an explicit
  user action.
- Scans appear as **TradingView HTTP** in the developer network panel.
- No order entry.

## CLI

```bash
alpa screen --min-cap 10B --max-pe 30 --sort market_cap --limit 20
alpa screen --sector "Technology Services" --min-volume 1M --json
alpa screen --filter market_cap:gt:50000000000 --filter pe:lt:25
alpa screen --filter rsi:between:20..35 --order asc --limit 50
```

Flags: `--min-cap`, `--max-cap`, `--min-price`, `--max-price`,
`--min-volume`, `--min-change`, `--max-change`, `--max-pe`,
`--min-yield`, `--min-rsi`, `--max-rsi`, `--sector`,
`--sort`, `--order`, `--limit`, `--offset`, and repeatable
`--filter field:op:value`. Operations are `gt`, `lt`, `between`, and `eq`.

## Follow-ups

The screener provider is behind a provider-neutral query model. A later
release can add a local engine using Alpaca assets and the native indicators,
so TradingView stops being the only data source.
