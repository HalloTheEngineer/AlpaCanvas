# Stock screener

AlpaCanvas has a read-only stock screener with two providers. **TradingView**
(default) scans the whole US market through TradingView's public scanner.
**Local (Alpaca)** scans symbols AlpaCanvas already tracks and computes
technical indicators from daily bars. Both are read-only; AlpaCanvas only
renders the result and can load any row on its own chart.

## Providers

Choose a provider in the **Provider** row. TradingView is the default and needs
no sign-in. Local uses Alpaca market data and native indicators, with no
TradingView account and no Python sidecar. Each saved screen stores its
provider, and loading one restores it. Switching to Local disables market cap,
P/E, dividend yield, and sector, clears those filters, and moves an unsupported
sort to volume.

## Open the screener

Click the list icon in the top bar, between News and About. The dialog scans
immediately. TradingView sorts by market cap; Local sorts by volume and reports
the universe size in the status line.

## Filters

All filters are optional:

- **Market cap min / max** — TradingView only
- **Price min / max**
- **Volume min**
- **Change % min / max**
- **P/E max** — TradingView only
- **Dividend yield min** — TradingView only
- **RSI min / max**
- **Sector** — TradingView only

Amount fields accept compact input: `10B`, `500M`, `1.5e9`, or
`1,000,000`. A min and max on the same field become a range. If the min is above
the max, they are swapped. **Reset** clears every filter and runs the default
screen for the active provider.

The local provider also accepts generic CLI filters and sorts on `sma50`,
`sma200`, and `macd`. It rejects fundamentals and sector filters with a clear
message instead of silently ignoring them.

## Results

The table shows symbol, name, price, change percent, volume, market cap, P/E,
RSI, and sector. Sort by market cap, price, change, volume, P/E, RSI, dividend
yield, or symbol, ascending or descending. Paging is 100 rows at a time; the
total match count is shown next to the page controls.

Local rows carry price, change, volume, RSI(14), SMA50, SMA200, and
MACD(12,26,9). Market cap, P/E, dividend yield, and sector are blank because
AlpaCanvas does not store fundamentals. Sorting in the dialog is limited to
price, change, volume, RSI, and symbol.

Click a row to load that symbol on the chart. The dialog closes. Depositary
shares, preferreds, and non-chartable symbols stay visible but are not
activatable.

## Saved screens

Type a name and press **Save** to keep the current provider, filters, and sort.
Names are case-insensitive and saving the same name replaces it. Up to 20
screens are kept in `ui.toml`. Select one from the dropdown to load its
provider, filters, and sort, then run it. **Delete** removes the selected
screen.

## Local coverage and limits

The local universe combines:

- the selected symbol,
- every symbol in every watchlist,
- every open position, and
- Alpaca's top 100 most-active stocks.

It is capped at 150 symbols. The scan fetches daily bars per symbol once, so it
is a bounded request, not a market-wide sweep. Price and change come from
Alpaca snapshots; volume comes from the most-actives list with the latest daily
bar as a fallback.

Indicators warm up from the daily history: RSI(14), SMA50, SMA200, and
MACD(12,26,9). A symbol with no usable daily bars is skipped; a short history
keeps the row with the indicator fields blank.

If the most-actives request fails, the scan continues with the tracked symbols
and reports the failure as a warning.

## TradingView coverage and limits

- Universe: NASDAQ, NYSE, and AMEX. Ordinary stocks and ADRs are included;
  preferred shares and depositary shares are excluded, and funds are omitted.
- Each request returns at most 500 rows; AlpaCanvas pages 100 at a time.
- Columns and filter support are TradingView's. They can change without notice,
  and quotes may be delayed.
- Scans appear as **TradingView HTTP** in the developer network panel.

## Limits shared by both providers

- There is no background polling. Each scan is one explicit user action.
- Alpaca snapshots and bars for local scans appear in the developer network
  panel as **Alpaca REST**.
- No order entry.

## CLI

```bash
alpa screen --min-cap 10B --max-pe 30 --sort market_cap --limit 20
alpa screen --sector "Technology Services" --min-volume 1M --json
alpa screen --filter market_cap:gt:50000000000 --filter pe:lt:25
alpa screen --filter rsi:between:20..35 --order asc --limit 50
```

TradingView is the default provider. Scan locally with Alpaca data:

```bash
alpa screen --provider local --min-price 10 --sort volume
alpa screen --provider local --symbols AAPL,MSFT --filter rsi:lt:40
alpa screen --provider local --feed sip --limit 20 --json
```

Flags: `--provider tradingview|local`, `--symbols` (comma-separated extras),
`--feed` (local market-data feed, default `iex`), `--min-cap`, `--max-cap`,
`--min-price`, `--max-price`, `--min-volume`, `--min-change`, `--max-change`,
`--max-pe`, `--min-yield`, `--min-rsi`, `--max-rsi`, `--sector`, `--sort`,
`--order`, `--limit`, `--offset`, and repeatable `--filter field:op:value`.
Operations are `gt`, `lt`, `between`, and `eq`. `--sort` defaults to
`market_cap` for TradingView and `volume` for Local.

## Follow-ups

- Optionally add Alpaca movers to the local universe.
- Add an official fundamentals source if local screening needs market cap,
  P/E, dividend yield, or sector.
