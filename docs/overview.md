# Stock overview

Right-click a symbol in any watchlist and choose **Overview**. The overview
opens as a workspace tab, so it can stay open next to the chart while you work
through the list. Each symbol normally gets its own tab; opening the same symbol
again focuses the existing one. Close it with the tab's × or `Ctrl+W`, or
middle-click the tab. See [Tab workspace](tabs.md).

The ticker in the header is a **watchlist picker**. Choosing another symbol
rebinds this tab to that stock, updates the tab title and saved workspace entry,
and starts the new load from scratch; it does not open a second tab. The picker
lists every watchlist symbol, grouped by watchlist, and filters as you type.
Middle-click a picker row to open or focus that symbol's own Overview tab
without rebinding the current tab. Hover the closed ticker and scroll down/up to
rebind it to the next/previous unique watchlist symbol, wrapping at either end,
without opening the picker.
The ticker label previews the final accumulated symbol immediately, while the
tab rebind and load wait for a 150 ms pause; intermediate symbols do not trigger
requests. Mouse or keyboard input cancels the pending preview. Late workers
from rebound or closed tabs are ignored.

![The redesigned overview tab for AAPL using synthetic Alpaca and Finnhub fixtures](overview.png)

The tab has six sections. **Overview**, **Fundamentals**, and **Technicals** load
as soon as the tab opens. **Company**, **News**, and **Earnings** fetch their
data the first time you select them, so a quick glance does not spend API calls
on tabs you never open.

## Responsive layout

The full-width header combines the company logo, symbol picker, company name,
exchange/industry/country metadata, latest price, and daily change. Below it,
the six sections use themed cards rather than one narrow label/value column.

Wide windows place the chart and analyst cards beside the snapshot and earnings
rail. Narrow windows stack the dashboard, earnings, and news cards into one
column without horizontal scrolling. Metric tiles and fundamental groups also
wrap to the available width. Cards use the active theme, interface and numeric
fonts, text scale, and UI scale. Provider setup messages and **Data notes**
stay separate from the market-data cards.

Scroll down/up over the six-section bar to cycle through sections with wrapping.
A burst commits once after a 150 ms pause, and only the final section triggers
its lazy load. Clicking or pressing a key cancels a pending wheel commit.

## Overview

- **60-session sparkline** with a latest-price marker and the low and high of
  those closes.
- **Snapshot tiles**: market cap, P/E (TTM), dividend yield, volume, average
  volume, relative volume, RSI(14), 1-month and 1-year returns, and sector.
  Price and daily change remain in the header.
- **Analysts**: the latest Finnhub recommendation period with a weighted
  consensus label, a stacked ratings bar, and the exact strong buy / buy / hold
  / sell / strong sell counts. Strong buy and Buy use distinct green/teal
  shades, Hold is neutral gray, Sell is amber, and Strong sell is red. The
  colors follow the active theme and are shared by the bar and legend.
- **Next earnings**: the next Finnhub calendar date with EPS and revenue
  estimates.

## Fundamentals

A wrapping company-profile tile row and grouped Finnhub metric cards cover
valuation, profitability, growth, financial health, dividends, per-share values,
market data, and returns. Wide windows show up to three groups per row. Only
rows Finnhub returned are shown; funds and some symbols have partial coverage
and simply show less. Price, volume, and indicator fields stay derived from
Alpaca bars.

## Technicals

Computed from 260 daily Alpaca bars, using the same code as the local screener:

- **Trend** and **Momentum** cards: RSI(14), SMA 50, SMA 200, and price versus
  each average, SMA 50 above SMA 200, MACD, histogram, and a fresh cross-up flag.
- **52-week range**: a current-price marker between the high and low, plus the
  exact high, low, percent off the high, and percent above the low.
- **Volume**: average and relative volume.
- **Trailing returns**: 1M, 3M, 6M, and 1Y tiles with positive/negative colors.

## Company

Full-width profile tiles contain the Finnhub exchange, industry, country,
currency, IPO date, phone, and other returned profile fields, followed by the
company website. **Peers** are compact logo-and-ticker chips; clicking one
switches this overview to that company, the same as the header picker.
Middle-click a chip to open or focus its own Overview tab instead. Insider
filings use a full-width table with the transaction date, insider, sale or
transaction code, share change, and price.

## News

The last two weeks of company headlines from Finnhub appear as wrapping cards,
Newest first, with the source, publication time, and a short summary. Wide
windows show two columns. Click a headline to open it in the browser.

## Earnings

Upcoming scheduled earnings dates for the next 180 days appear beside the last
reported quarters on wide windows and stack on narrow windows. Upcoming entries
include EPS and revenue estimates; reported rows include the estimate, actual,
and surprise percentage.

## Data sources and limits

- **Alpaca** supplies the quote and daily bars. The overview uses the same feed
  and cache as the rest of the app, and the account must be signed in.
- **Finnhub** supplies profiles, metrics, analyst consensus, the earnings
  calendar, news, insider, and peer calls. Save a free key in
  **Settings → Market data → Fundamentals → Finnhub API key**, or set
  `FINNHUB_API_KEY`; the environment wins. No shared key is bundled.
- Profiles and metrics reuse the screener's on-disk cache: profiles for 30 days,
  metrics for 24 hours. Analyst, calendar, news, insider, and peer calls are not
  cached, so each new overview spends a handful of the free plan's 60 calls per
  minute.
- A missing key or a rejected one only affects the Finnhub sections. Alpaca
  bars, the sparkline, snapshot quote fields, and technicals still load. A setup
  notice, empty Finnhub cards, and **Data notes** explain the missing data.
- Finnhub's free plan returns partial or empty data for some funds and unknown
  symbols. Blank values are shown as em dashes instead of failing the tab.
- Analyst counts, calendar dates, and metrics come from Finnhub and may be
  delayed. There is no order entry anywhere in the overview.
- The documentation screenshot uses local synthetic Alpaca and Finnhub fixtures,
  not live market data.

## Scripted checks

With `ALPA_DEV_ACTIONS=1`, the developer actions can open and drive the overview tab:

```bash
call dev-open-overview "[<'AAPL'>]"
call dev-overview-tab "[<'fundamentals'>]"
call dev-close-overview "[]"
```

The tab names are `overview`, `fundamentals`, `technicals`, `company`,
`news`, and `earnings`. The `dev-status` JSON includes the overview symbol,
active tab, core loaded flag, and render revision under `overview`. See
[Developer actions](dev-actions.md) for the shared D-Bus helper.

`tools/ui/overview-smoke.sh` runs the real GTK pages against loopback-only
Alpaca and Finnhub fixtures. It verifies every fixture route, all six tabs,
lazy-render revisions, full-data screenshots at 1200×900, and a real 900×600
restart. The dummy Finnhub endpoint is accepted only when developer actions are
enabled; normal application use continues to use the standard Finnhub service.
`tools/ui/tab-scroll-smoke.sh` separately verifies wheel cycling, wrapping,
burst coalescing, lazy-page isolation, and click cancellation for both tab bars.
`tools/ui/overview-middle-click-smoke.sh` also verifies real picker and peer-chip
middle-clicks, existing-Overview focus without duplication, and unchanged
primary-click rebinding.
