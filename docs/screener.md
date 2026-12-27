# Stock screener

AlpaCanvas has a read-only stock screener with three providers.
**TradingView** (default) scans the whole US market through TradingView's public
scanner. **Local (Alpaca)** scans symbols AlpaCanvas already tracks and computes
technical indicators from daily bars. **Webull (guest)** filters US listings
through Webull's anonymous screener and is opt-in. All are read-only;
AlpaCanvas only renders the result and can load any row on its own chart.

![Aligned Local Screener results in a narrow window](screener-narrow.png)

## Providers

Choose a provider in the **Provider** row. TradingView is the default and needs
no sign-in. Local uses Alpaca market data and native indicators, with no
TradingView account and no Python sidecar. Each saved screen stores its
provider, and loading one restores it.

Switching to Local disables market cap, P/E, dividend yield, and sector when no
fundamentals source is enabled, clears those filters, and moves an unsupported
sort to volume. Switching to TradingView disables and clears the local-only
**Trend** filter and moves a local-only sort, such as 1M return, to volume.
The guest route behind the Webull provider is undocumented; see [the Webull
guide](webull.md) for its verified scope and the attribution its permission rests on.

The **Movers** tab is not a screener provider: it shows Alpaca's documented
top market movers, and switches to the anonymous Webull ranking only when
`ALPA_WEBULL=movers` or `on` is set.

Webull only appears when it is enabled: set `ALPA_WEBULL` to `on` or a
capability list that includes `screener`. It accepts **price**, **market cap**,
and **volume** ranges — the only rule ids verified against a live guest
response — and sorts by market cap, highest first. Picking P/E, yield, sector,
a technical filter, or another sort reports which field is unsupported instead
of running a narrower scan. A **Filter symbols** box above the results narrows the loaded rows by ticker
or company name without another request; it reports `showing N of M loaded`
and shares its matching rules with the Calendar. Clearing it brings the
loaded rows back.

The guest route answers from the top of the sorted
result, so there is no page cursor: **Rows** selects how many of the matches to
load (1–500, and a value outside that range is rejected with a message). A
larger limit is the only way to see more. Other providers keep their fixed page
size, and a saved Webull screen restores its limit. The status line reads
`N matches` from the provider, so loaded rows are never presented as the whole
result.

Below the rows, a **Distribution** picker chooses which filter the histogram
describes: **price**, **market cap**, or **volume**. The histogram is a second
request, sent once the rows are on screen, so a slow or failed histogram never
delays or removes them. Its header states the coverage: the buckets are the
listings that pass the other filters, with the chosen filter excluded, and the
count is the bucket sum rather than the match total. Changing the picker
refetches only the histogram: the rows, their notice, and the scan stay as they
are. Only the low bands are listed, with the hidden-bucket count; if the
histogram request fails the rows stay and the failure is named in its place,
and buckets from an earlier query are dropped rather than shown beside newer
rows. An activated row carries the
listing's own id and exchange, so the chart opens that exact listing however
many scans have run since. The price column is the same value the price rule
filters on (`wlas.screener.rule.price` when the response repeats it, otherwise
the ticker's `close`), so a row never shows a price outside the range that
selected it. Share classes are shown dotted (`BRK B` as `BRK.B`), because a
spaced symbol is not a chartable instrument. Switching to Webull clears the
local-only trend filter and
resets an unsupported sort to market cap.
Scrolling the provider updates its visible label immediately but commits only
the final accumulated choice after a 150 ms pause, so a fast gesture runs one
scan rather than a scan for every intermediate provider. Mouse or keyboard
input cancels the pending preview. A late scan cannot replace a newer query or
a reopened tab's state.

## Local fundamentals (opt-in)

Local scans derive price, volume, and every indicator from Alpaca daily bars.
Those bars carry no market cap, P/E, dividend yield, or sector, so those fields
are blank unless you opt in to a fundamentals source. The setting lives in
**Settings → Market data → Fundamentals → Screener fundamentals** and is off by
default. Off is the 0.41.0 behaviour: identical rows, identical columns, and fundamentals filters stay
disabled.

![Settings with Finnhub selected and its API key row](screener-fundamentals.png)

Two sources fill the row:

- **TradingView (unofficial)** queries TradingView's public scanner. It needs
  no key, is unofficial, and may be delayed.
- **Finnhub (free API key)** queries Finnhub's official API with a key you
  create at [finnhub.io](https://finnhub.io). Save it in
  **Settings → Market data → Fundamentals → Finnhub API key**, or set
  `FINNHUB_API_KEY`; the environment wins. The key is stored in the configured
  secret backend, arrives only in a request header, and never appears in a URL,
  log line, or error message.

Both sources fill:

- name, when Alpaca's asset list has none,
- market cap,
- P/E (trailing twelve months),
- dividend yield, and
- sector.

Bar-derived values stay authoritative. The merge never overwrites a price,
volume, change, RSI, SMA, MACD, 52-week level, or trailing return with a
provider value.

### Page-first fetch

A scan with no fundamental filter or sort runs the Alpaca bar scan first and
then fetches fundamentals only for the rows it will display. A fundamental
filter or sort has to decide which rows survive, so that path fetches the whole
universe before scanning. Either way at most 150 symbols are looked up.

Finnhub allows 60 calls a minute and has no batch endpoint, so a symbol costs
two calls (profile and metrics) on a cold cache. Page-first keeps a 100-row
page to about 200 calls, roughly three to four minutes; the TradingView join is
one or two requests. Finnhub results are cached on disk: profiles for 30 days
and metrics for 24 hours, shared with the stock overview. Repeat scans and
filter tweaks reuse the cache and cost no calls. A keyed source is never
bundled: users bring their own key.

With the source on, Local enables the market cap, P/E, dividend yield, and
sector filters and sorts. If the fundamentals request fails, the scan still
returns every bar-derived row with blank fundamentals and reports
`fundamentals unavailable` in the status line. It never fails the scan. An
invalid or rejected Finnhub key fails the batch immediately with a clear
message instead of retrying 150 symbols.

The CLI flag is `--fundamentals none|tradingview|finnhub` (default `none`) and
only affects local scans. `alpa screen` reads `FINNHUB_API_KEY` first, then the
key saved from Settings.

## Open the screener

Open it from the new-tab launcher (`Ctrl+T` → **Screener**). The tab scans
immediately. TradingView sorts by market cap; Local sorts by volume and reports
the universe size in the status line. See [Tab workspace](tabs.md).

## Filters

All filters are optional:

- **Market cap min / max** — TradingView, or Local with fundamentals enabled
- **Price min / max**
- **Volume min**
- **Change % min / max**
- **P/E max** — TradingView, or Local with fundamentals enabled
- **Dividend yield min** — TradingView, or Local with fundamentals enabled
- **RSI min / max**
- **Sector** — TradingView, or Local with fundamentals enabled
- **Trend** — Local only: above SMA50, above SMA200, above both, MACD
  histogram positive, SMA50 above SMA200, or MACD crossed up on the latest bar

Amount fields accept compact input: `10B`, `500M`, `1.5e9`, or
`1,000,000`. A min and max on the same field become a range. If the min is above
the max, they are swapped. **Reset** clears every filter and runs the default
screen for the active provider.

The CLI accepts every raw field for both providers and these derived fields for
Local:

- `price_vs_sma50`, `price_vs_sma200`, `macd_histogram`
- `off_high`, `off_low`, `sma50_vs_sma200`, `macd_cross_up`
- `return_1m`, `return_3m`, `return_6m`, `return_1y`
- `excess_1m`, `excess_3m`, `excess_6m`, `excess_1y` (versus SPY)

TradingView rejects derived fields with
`Price vs SMA 50 is only available in the local screener`. Local rejects
fundamentals and sector filters when no fundamentals source is enabled instead
of silently ignoring them. Recommendation stays TradingView-only in every case.

## Results

The table shows symbol, name, price, change percent, volume, and relative
volume for both providers. TradingView adds market cap, P/E, RSI, percent off
the 52-week high, and sector. Local adds RSI, SMA50, SMA200, MACD, percent off
the 52-week high and low, and 1M, 3M, 6M, and 1Y returns. It leaves
fundamentals blank unless the opt-in fundamentals source is enabled. With it
enabled, Local also adds **MKT CAP**, **P/E**, and **SECTOR** columns so the
values it filters and sorts by are visible.

The header stays visible while you scroll the results. On a narrow window,
scroll sideways to see the remaining columns; symbol, name, price, change,
and volume come first. Numbers are right-aligned, and a dimmed dash (`—`)
marks a missing value. Hover over truncated text to read it in full.

Sort by market cap, price, change, volume, RSI, SMA50, SMA200, MACD, relative
volume, P/E, dividend yield, or symbol. Local adds 1M, 3M, 6M, and 1Y returns,
the four benchmark-relative windows, and the derived trend and 52-week fields.
Click the compact **DESC**/**ASC** toggle beside the sort field to change
direction. Paging is 100 rows at a time; the total match count is shown next to
the page controls.

Technical values:

- **RVOL** is today's volume divided by the 10-day average daily volume.
  `1.50x` means 50% above normal.
- **OFF HI** is the percentage below the 52-week high. `-3.0%` is near the
  high; a blank value means the provider has no 52-week range.
- **OFF LO** is the percentage above the 52-week low. `12.0%` means the price
  is 12% above the low.
- **1M% / 3M% / 6M% / 1Y%** are trailing price returns over 21, 63, 126, and
  252 trading sessions. They need one extra bar beyond the window, so a short
  history shows a blank; 1Y% needs a full year of daily bars.
- **1Y/SPY** is the 1-year return minus **SPY**'s return over the same window,
  in percentage points. NaN
- **MACD** is the MACD(12,26,9) line. The **Trend** filter uses the histogram
  (MACD minus signal); **MACD crossed up** needs a positive histogram after a
  non-positive one.

Click a row to load its symbol in the chart tab, or middle-click to open
a separate chart tab. The Screener stays open. Depositary shares, preferreds, and non-chartable symbols stay visible
but are not activatable.

## Offline checks

The guest routes are undocumented, so the panel is verified without them. Set
`ALPA_WEBULL_BASE` to a local server and the client sends every guest request
there instead of the public host; `tools/mock_webull.py` answers the screener
query, count, and distribution routes and can switch between populated, empty,
failing, and histogram-failing responses. `tools/ui/screener-webull-smoke.sh`
drives that server through the real dialog: rows, match count, exact listing
identity, result activation, an empty answer, a provider error, and a histogram
error that leaves the rows usable. The override carries no credentials, because
these routes take none.

## Saved screens

Type a name and press **Save** to keep the current provider, filters, and sort.
Names are case-insensitive and saving the same name replaces it. Up to 20
screens are kept in `ui.toml`. Select one from the dropdown to load its
provider, filters, and sort, then run it. **Delete** removes the selected
screen.

A screen whose provider is switched off stays saved and still restores its
filters, but selecting it does not change the active provider. The status line
names the provider and why it cannot run, for example `Saved screen uses
Webull · Webull is off; set ALPA_WEBULL to include screener`. Turning the
capability back on makes the screen runnable again without re-entering it.

## Local coverage and limits

The local universe combines:

- the selected symbol,
- every symbol in every watchlist,
- every open position,
- Alpaca's daily gainers and losers, and
- Alpaca's top 100 most-active stocks.

It is capped at 150 symbols. The scan fetches daily bars per symbol once, so it
is a bounded request, not a market-wide sweep. Alpaca answers a multi-symbol
bars request one symbol at a time with a `next_page_token`, so the client
follows every page; skipping it used to drop all but the first symbol in each
batch. Price and change come from
Alpaca snapshots; volume comes from the most-actives list with the latest daily
bar as a fallback.

Indicators warm up from the daily history: RSI(14), SMA50, SMA200,
MACD(12,26,9), 10-day average volume, the 52-week high and low, and 1M/3M/6M/1Y
trailing returns. A symbol with no usable daily bars is skipped; a short
history keeps the row with the indicator fields blank.

Excess returns compare each window against **SPY**. SPY is fetched alongside
the universe even when it is not one of the tracked symbols, so a scan makes
one extra bars request. If SPY's bars are missing or too short, the excess
columns stay blank instead of showing a misleading number.

If the most-actives or movers request fails, the scan continues with the
tracked symbols and reports the failure as a warning.

### Bars cache

Daily bars are cached on disk for **10 minutes**, shared by the app and the CLI.
A scan reuses a cached series when it is still fresh and holds at least as many
bars as the scan needs; anything else is fetched. Fetched series are written
back, so a second scan within the window skips the bars requests entirely and
only refreshes snapshots and the most-actives list. That keeps filter tweaks
cheap and avoids pressing on Alpaca's rate limit, which used to make a scan
measurably slower. The bar-count check matters because the chart may have
cached a shorter request: reusing it would silently blank the longer windows
such as **1Y%**.

If a cached file cannot be read, the scan falls back to the network. Clearing
the cache (**Settings → System → Cache**, or `alpa cache clear`) is always safe.

## Webull coverage and limits

![Webull (guest) provider with the top market caps](screener-webull.png)

The guest screener covers US listings and returns price, the day's change,
session volume, and market capitalization for each row, plus the provider's
match count. It has no P/E, dividend yield, sector, indicator, or return
fields. Each row carries the provider's listing ID and exchange, so opening
the chart preserves the exact venue even if another row has the same ticker.
Results are cached for a minute
and the page keeps its fetch time; an expired cached page is not presented as
fresh. The route is undocumented and opt-in, so a release needs confirmation
that automated retrieval, caching, and display are permitted.

## TradingView coverage and limits

- Universe: NASDAQ, NYSE, and AMEX. Ordinary stocks and ADRs are included;
  preferred shares and depositary shares are excluded, and funds are omitted.
- The scanner returns price, change, volume, market cap, P/E, dividend yield,
  sector, RSI, SMA50, SMA200, MACD, average volume, relative volume, and the
  52-week high and low.
- Local-only fields (price vs SMA, MACD histogram, percent off high and low,
  SMA50 vs SMA200, MACD cross, and trailing returns) cannot be used as
  TradingView filters or sorts.
- Each request returns at most 500 rows; AlpaCanvas pages 100 at a time.
- Columns and filter support are TradingView's. They can change without notice,
  and quotes may be delayed.
- Scans appear as **TradingView HTTP** in the developer network panel.
  Finnhub fundamentals appear as **Finnhub HTTP**, with the key kept out of
  the URL.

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
alpa screen --filter relative_volume:gt:1.5 --sort week52_high
```

TradingView is the default provider. Scan locally with Alpaca data:

```bash
alpa screen --provider local --min-price 10 --sort volume
alpa screen --provider local --symbols AAPL,MSFT --filter rsi:lt:40
alpa screen --provider local --filter price_vs_sma50:gt:0 --sort relative_volume
alpa screen --provider local --filter price_vs_sma200:gt:0 --filter macd_histogram:gt:0
alpa screen --provider local --sort return_1y --order desc
alpa screen --provider local --filter excess_1y:gt:0 --sort excess_6m
alpa screen --provider local --feed sip --limit 20 --json

# Opt in to fundamentals for a local scan
alpa screen --provider local --fundamentals tradingview --max-pe 25
alpa screen --provider local --fundamentals tradingview --sector Finance --sort market_cap
FINNHUB_API_KEY=... alpa screen --provider local --fundamentals finnhub --sort market_cap
```

Flags: `--provider tradingview|local`, `--symbols` (comma-separated extras),
`--feed` (local market-data feed, default `iex`),
`--fundamentals none|tradingview|finnhub` (local only, default `none`),
`--min-cap`, `--max-cap`,
`--min-price`, `--max-price`, `--min-volume`, `--min-change`, `--max-change`,
`--max-pe`, `--min-yield`, `--min-rsi`, `--max-rsi`, `--sector`, `--sort`,
`--order`, `--limit`, `--offset`, and repeatable `--filter field:op:value`.
Operations are `gt`, `lt`, `between`, and `eq`. `--sort` defaults to
`market_cap` for TradingView and `volume` for Local.

## Follow-ups

- Expand the keyed fundamentals source if Finnhub's paid plans add batch or
  ETF coverage that fits the read-only design.
- Consider longer trailing windows, such as 6M and 1Y, and benchmark-relative
  returns.
