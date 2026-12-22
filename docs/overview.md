# Stock overview

Right-click a symbol in any watchlist and choose **Overview**. The overview
opens as a workspace tab, so it can stay open next to the chart while you work
through the list. Each symbol normally gets its own tab; opening the same symbol
again focuses the existing one. Close it with the tab's × or `Ctrl+W`. See
[Tab workspace](tabs.md).

The ticker in the header is a **watchlist picker**. Choosing another symbol
rebinds this tab to that stock, updates the tab title and saved workspace entry,
and starts the new load from scratch; it does not open a second tab. The picker
lists every watchlist symbol, grouped by watchlist, and filters as you type.
Hover the closed ticker and scroll down/up to rebind it to the next/previous
unique watchlist symbol, wrapping at either end, without opening the picker.
The ticker label previews the final accumulated symbol immediately, while the
tab rebind and load wait for a 150 ms pause; intermediate symbols do not trigger
requests. Mouse or keyboard input cancels the pending preview. Late workers
from rebound or closed tabs are ignored.

![The overview tab for AAPL](overview.png)

The tab has six sections. **Overview**, **Fundamentals**, and **Technicals** load
as soon as the tab opens. **Company**, **News**, and **Earnings** fetch their
data the first time you select them, so a quick glance does not spend API calls
on tabs you never open.

## Overview

- **60-session sparkline** with the low and high of those closes.
- **Snapshot**: market cap, P/E (TTM), dividend yield, price, change, volume,
  average volume, relative volume, RSI(14), 1-month and 1-year returns, and
  sector.
- **Analysts**: the latest Finnhub recommendation period with a weighted
  consensus label and the strong buy / buy / hold / sell / strong sell counts.
- **Next earnings**: the next Finnhub calendar date with EPS and revenue
  estimates.

## Fundamentals

A profile header and grouped Finnhub metrics: valuation, profitability, growth,
financial health, dividends, per-share values, market data, and returns. Only
rows Finnhub returned are shown; funds and some symbols have partial coverage
and simply show less. Price, volume, and indicator fields stay derived from
Alpaca bars.

## Technicals

Computed from 260 daily Alpaca bars, using the same code as the local screener:

- RSI(14), SMA 50, SMA 200, and price versus each average,
- SMA 50 above SMA 200,
- MACD, histogram, and a fresh cross-up flag,
- 52-week high and low, percent off the high, and percent above the low,
- average and relative volume, and
- 1M, 3M, 6M, and 1Y trailing returns.

## Company

Profile fields from Finnhub (exchange, industry, country, currency, IPO date,
phone), the company website, peers, and the latest insider filings. Peers are
compact logo-and-ticker chips; clicking one switches this overview to that
company, the same as the header picker. Insider rows show the transaction date,
insider, sale or other code, share change, and price.

## News

The last two weeks of company headlines from Finnhub, newest first, with the
source, publication time, and a short summary. Click a headline to open it in
the browser.

## Earnings

Upcoming scheduled earnings dates for the next 180 days with EPS and revenue
estimates, followed by the last reported quarters with the estimate, actual,
and surprise percentage.

## Data sources and limits

- **Alpaca** supplies the quote and daily bars. The overview uses the same feed
  and cache as the rest of the app, and the account must be signed in.
- **Finnhub** supplies profiles, metrics, analyst consensus, the earnings
  calendar, news, insiders, and peers. Save a free key in
  **Settings → Market data → Fundamentals → Finnhub API key**, or set
  `FINNHUB_API_KEY`; the environment
  wins. No shared key is bundled.
- Profiles and metrics reuse the screener's on-disk cache: profiles for 30
  days, metrics for 24 hours. Analyst, calendar, news, insider, and peer calls
  are not cached, so each new overview spends a handful of the free plan's 60
  calls per minute.
- A missing key or a rejected one only affects the Finnhub sections. Alpaca
  bars, the sparkline, and technicals still load, and the Finnhub tabs show a
  message pointing at Settings.
- Finnhub's free plan returns partial or empty data for some funds and unknown
  symbols. Blank values are shown as em dashes instead of failing the tab.
- Analyst counts, calendar dates, and metrics come from Finnhub and may be
  delayed. There is no order entry anywhere in the overview.

## Scripted checks

With `ALPA_DEV_ACTIONS=1`, the developer actions can open and drive the overview tab:

```bash
call dev-open-overview "[<'AAPL'>]"
call dev-overview-tab "[<'fundamentals'>]"
call dev-close-overview "[]"
```

The tab names are `overview`, `fundamentals`, `technicals`, `company`,
`news`, and `earnings`. See [Developer actions](dev-actions.md) for the shared
D-Bus helper.
