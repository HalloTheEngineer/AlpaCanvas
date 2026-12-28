# Watchlist summary

The **Copy summary** button in the watchlist header builds one text block for the
list on screen, opens a preview, and copies it. The same block is available on
the command line:

```bash
alpa summary                     # the list the app last had open
alpa summary --watchlist Tech    # a saved list by name
alpa summary --no-llm            # provider headlines instead of compressed bullets
alpa summary --json              # the same text plus the symbol list and N/A count
```

![The summary preview](summary.png)

## What the fields mean

Every number was read from a source; a field the sources do not supply is the
literal `N/A`. The block never fills a gap with an estimate.

| Field | Source |
|---|---|
| `as_of`, `session` | the moment of the build; PRE 04:00–09:30 ET, REG 09:30–16:00, AH 16:00–20:00, CLOSED outside a trading day |
| SPY / QQQ / SOXX | daily bars; one-day and five-session change |
| VIX, US10Y, WTI, EUR/USD | FRED, each with the day of its newest observation — FRED lags, so the date is part of the value |
| `events_14d` | the same Alpaca and Finnhub calendars the Calendar tab reads: earnings with their `bmo`/`amc` slot, ex-dividends, and splits |
| price, `ext` | the quote the watchlist shows; `ext` is the pre- or after-hours change and stays `N/A` inside the regular session |
| 1D, 1W, 1M, YTD | daily bars (YTD from the first session of the year) |
| `range_52w`, RSI14, `vs_SMA50/200`, `rel_vol` | the screener's bar pass over up to 260 sessions; `tech` ends with the session those bars cover |
| `levels` | classic floor-trader pivots from the last completed session: `P=(H+L+C)/3`, `R1=2P−L`, `S1=2P−H`, `R2=P+(H−L)`, `S2=P−(H−L)` |
| mcap | Finnhub profile |
| ev | Finnhub metrics, scaled from the endpoint's millions — the same convention as its market cap |
| cash, debt | Finnhub metrics when the plan returns them; otherwise the newest annual SEC filing, dated with its period |
| `pe_ttm` | Finnhub `peTTM` |
| `ev_sales_ttm` | enterprise value over the revenue of the same SEC period the cash figure came from |
| `prof_status` | the sign of trailing net margin |
| B/H/S | Finnhub recommendation trends, B = strong buy + buy, S = sell + strong sell; the month the counts describe follows in brackets |
| `median_pt`, `avg_pt` | Finnhub price-target consensus, both labelled as given |
| `recent` | Finnhub analyst actions: date, firm, action, old→new grade |
| `next_earnings` | Finnhub calendar, with the published estimates |
| `news_14d` | Alpaca company news, compressed by the configured model |

`guide` and both forward multiples are always `N/A`: no source we read
publishes company guidance or forward EV/Sales and P/E, and deriving them from
estimates would be the invention the block itself forbids. The trailing
multiples next to them are read values.

## Freshness

Bar-derived fields use the screener's ten-minute cache rule and are refetched
when it is older, so a figure is never yesterday's close under today's date.
`tech` names the session the bars cover. A cached series that is outside the
window is fetched again rather than reused.

The preview's status line says what the block could not read: how many news
items arrived, whether price targets are unavailable on the plan, whether an SEC
read failed, and whether any bars are older than the last session.

## News bullets

The model is given the dated headlines and summaries and nothing else. Its
answer is checked line by line: the date must be one of the dates supplied, the
line must be one line under 220 characters, and duplicates are dropped. Lines
that fail are discarded; if none survive, or no model is configured, the bullets
are the provider headlines verbatim. A compression failure never empties the
section and never invents a date.

## Coverage

- One symbol failing leaves its own `N/A` fields; the block still builds.
- Finnhub calls are rate limited on a free key. A long list takes a minute or
  two; the preview opens immediately and fills when the block is ready.
- The block is text: nothing in it changes quotes, alerts, scores, or valuation.
