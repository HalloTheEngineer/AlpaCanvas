# Watchlist summary

The **Copy summary** button in the watchlist header builds one text block for the
list on screen, opens a preview, and copies it. The same block is available on
the command line:

```bash
alpa summary                     # the list the app last had open
alpa summary --watchlist Tech    # a saved list by name
alpa summary --no-llm            # provider headlines instead of compressed bullets
alpa summary --json              # the same text plus the symbol list, N/A count and bars source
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
| price, `ext` | the quote the watchlist is showing: the regular-session price and change, with the pre- or after-hours change beside it (`N/A` inside the regular session). The command line has no watchlist, so it rebuilds the same figures from the Alpaca snapshot and the daily bars: the headline price is the session's regular price, and the latest trade only feeds `ext` |
| 1D, 1W, 1M, YTD | 1D is the regular-session change the watchlist shows (bars when the app has no quote); 1W and YTD come from daily bars, and YTD measures from the last close of the previous year |
| `range_52w`, RSI14, `vs_SMA50/200`, `rel_vol` | the screener's bar pass over up to 260 sessions; `tech` ends with the session those bars cover. The bars come from the chart's provider — TradingView when the chart is drawn from it, Alpaca otherwise — so the line describes the candles on screen rather than a second feed's version of them |
| `levels` | classic floor-trader pivots from the last completed session: `P=(H+L+C)/3`, `R1=2P−L`, `S1=2P−H`, `R2=P+(H−L)`, `S2=P−(H−L)` |
| mcap | Finnhub profile |
| ev | market cap plus total debt minus cash, both from the dated balance sheet, so the figure belongs to the same period as the cash and debt beside it; it excludes minority interest and leases, which provider figures may include. When either part is missing, or the arithmetic lands at or below zero, Finnhub's own EV is shown |
| cash, debt | the newest SEC balance sheet, 10-Q included, dated with its period; a provider metric is the fallback. A debt figure more than four months older than the cash beside it is left `N/A` rather than shown as current. When the machine-readable balance is more than six months old — a foreign issuer files its quarters as 6-K exhibits, which EDGAR does not publish as company facts — the newest 6-K financial statements are read instead, and only when their date is newer. A filing that splits its statements across exhibits is read as one document, so a balance sheet in one exhibit and an income statement in the next still produce dated cash, debt and a trailing total |
| `pe_ttm` | price over trailing EPS from the filings, dated with the quarter it covers; when a filer's quarters arrive as a 6-K without quarterly EPS, market cap over trailing net income, dated the same way. Finnhub `peTTM` is the fallback and is labelled `provider` because it carries no date |
| `ev_sales_ttm` | enterprise value over four reported quarters of revenue, the fourth taken as the annual total minus the three reported quarters. A foreign filer's trailing total is the last fiscal year plus the change over the same nine months of the two years, from its 6-K. With fewer than four quarters it is the fiscal year, labelled `FY` with its period; a fiscal year more than nine months old is `N/A` rather than a stale base |
| `prof_status` | the sign of trailing operating income, which a business is run on; trailing net income when operating income is not stated, and the provider's net margin only when neither is available |
| B/H/S | Finnhub recommendation trends, B = strong buy + buy, S = sell + strong sell; the month the counts describe follows in brackets. When that call is unavailable, TradingView's buy/hold/sell counts fill it, without a month |
| `median_pt`, `avg_pt` | Finnhub price-target consensus; when the plan gates that endpoint, TradingView's scanner consensus, which is unofficial guest data |
| `recent` | Finnhub analyst actions: date, firm, action, old→new grade. When the plan gates that endpoint, actions stated verbatim in the symbol's own news: an upgrade or downgrade with both grades, or a price-target move with the new target and the old one when the sentence gives it. A firm named after the action ("downgraded to Neutral at Cantor Fitzgerald") is the firm; the company before a passive verb ("Nebius was downgraded") never is. A sentence with no named firm is skipped, and each row is dated with its article |
| `next_earnings` | Finnhub calendar for the estimates and the `bmo`/`amc` slot. The date is TradingView's calendar when it lies within one week of Finnhub's — it usually follows the company's own announcement — and Finnhub's otherwise. A date far from the calendar's is treated as a different event, not a correction |
| `news_14d` | Alpaca company news, which is symbol-tagged; when that feed has nothing for a symbol, TradingView headlines that name the ticker or the company, still dated. Bullets are compressed by the configured model |

`guide` and both forward multiples are always `N/A`: no source we read
publishes company guidance or forward EV/Sales and P/E, and deriving them from
estimates would be the invention the block itself forbids. TradingView's
`revenue_forecast_next_fy` and `earnings_per_share_forecast_next_fy` are
analyst consensus, not guidance, and are deliberately unused. The trailing
multiples next to them are read values.

## Crypto pairs

A pair such as `BTC/USD` has no balance sheet, analyst coverage or earnings
calendar, so its section is price, performance, range, levels, technicals and
news only. The equity lines are left out rather than filled with `N/A`s; the
`fund`, `guide`, `analysts` and `next_earnings` lines belong to companies.

## Freshness

Bar-derived fields use the screener's ten-minute cache rule and are refetched
when it is older, so a figure is never yesterday's close under today's date.
`tech` names the session the bars cover. The bars follow the chart's provider:
the desktop app passes the source it is drawing (`market_data` in `ui.toml`),
and the command line reads the same setting, so both describe the same candles.
When the TradingView fetch fails, the Alpaca series is used for the symbols it
could not answer. A cached series that is outside the
window is fetched again rather than reused, and a cache holding the chart's
longer history is cut to the window the build asked for: the 52-week range is
always the trailing 260 sessions, never the oldest bar the chart happens to
carry.

The preview's status line says what the block could not read: how many news
items arrived, whether the news feed itself failed, whether price targets are
unavailable on the plan or came from TradingView instead, whether an SEC read
failed, and whether any bars are older than the last session.

## News bullets

Each symbol carries up to eight items, chosen by substance first and then by
date, so an older story that states a fact outranks a newer "stock fell" item.
A template headline that says nothing ("was the subject of a report") is
dropped unless its summary explains the move.

The model is given the dated headlines and summaries and nothing else, one item
per line, and its answer is mapped back item by item: the number and date must
match the item it claims, and the line must stay one line under 220 characters.
A line is also rejected when it says nothing specific — a bare share move, no
number, no named actor and no event. A rejected or missing line is replaced by
that item's own headline when the headline is specific, so several stories on
one day keep their own bullets instead of collapsing into one. A ticker with
fewer than five items is asked about on its own, so one busy name cannot crowd
it out of the shared request. Without a model the same items appear as the
provider headlines. A compression failure never
empties the section and never invents a date.

## Coverage

- One symbol failing leaves its own `N/A` fields; the block still builds.
- Finnhub calls are rate limited on a free key. A long list takes a minute or
  two; the preview opens immediately and fills when the block is ready.
- The block is text: nothing in it changes quotes, alerts, scores, or valuation.
