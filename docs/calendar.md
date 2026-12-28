# Calendar

The **Calendar** tab has four views. **Watchlist** puts every dated event the
watchlist already knows about in one order: scheduled earnings releases,
ex-dividend dates, and split effective dates. **U.S. earnings**, **U.S. splits**,
and **U.S. dividends** are U.S.-wide views. The pressed button always names the
view on screen.

Every view works with the Webull capability off. Earnings dates come from
[Finnhub's earnings calendar](../crates/finnhub) using the key configured for
Screener fundamentals; dividends and splits come from
[Alpaca's corporate actions](../crates/alpaca). With
`ALPA_WEBULL=earnings` or `on`, the anonymous Webull calendar answers instead.
Each row names the provider that supplied it, and the panel note says which
providers are in play. See [the Webull guide](webull.md) for what was verified
and the attribution its permission rests on.

![Watchlist events in the Calendar tab](calendar.png)

## Watchlist view

- **Earnings** — the next scheduled report per watchlist symbol, with its fiscal
  quarter label.
- **Ex-dividend** — the next ex-date per watchlist symbol, with the cash amount.
- **Split** — the next split's effective date and its ratio (`10:1`), or
  `ratio n/a` when the provider did not supply one. Splits are display only: no
  reminder reads them, because a revised date or ratio cannot yet be linked back
  to the same event.

Rows are sorted by date, then symbol, and only dates that are still ahead are
listed. The date is what decides: a past date never appears, a future date is
upcoming even when the provider also attached figures to it, and today appears
until its stated release time has passed (or, with no time, until the provider
marks the quarter reported). Each row names its source and the time of its observation. The status
line counts the events and reports a feed error instead of hiding it. A failed
split pass costs splits only: dividends and their reminders keep working, and
the status names the failed pass.

## U.S. earnings view

![U.S. earnings in the Calendar tab](calendar-us.png)

Pick a window — **Next 7 days**, **Next 14 days**, or **Next 30 days** — and the
tab lists the listings reporting in it, one row per listing. A report that
already happened, or whose slot today has passed, is not in the list. With Webull on, each
row carries the exact Webull ticker id and exchange, so activating one opens that
listing rather than re-resolving a symbol. The documented providers answer by
symbol, so their rows carry no listing id and activating one opens the symbol.
The window is read on first use and cached for six hours; it is never read while
the watchlist view is showing.

How far the read got is stated, not implied:

- Pages of about 100 rows are requested in order, newest date first, until a
  page comes back **empty**. The route has no `hasMore` flag and echoes more
  rows than it was asked for, so a short page proves nothing and is not treated
  as an end.
- Rows are deduplicated by listing and fiscal quarter, so an overlapping page
  cannot double-list a company.
- Any other end is named in the status line: **the provider repeated a page**
  (a clamped offset), **stopped at the 60-page cap**, **a later page failed**, or
  **a page held rows that could not be read**. Only an empty page leaves the
  window unlabelled, and a page whose rows all lack a listing is never mistaken
  for the end of the feed.
- Rows the provider sends that cannot be attributed to a listing are counted
  (`3 rows unreadable`) instead of being dropped silently.
- A failure after the first page keeps what was already read and names the
  failed page; a failure on the first page is a whole-window error and the
  previous window stays visible.
- The status line names the window, the page count (requests made, including the
  empty one that ended the read), and when the data was read.
- A row the provider gave as a window rather than one day is shown as a range
  with a leading `~` — `~28 Dec – 01 Jan` — because that date is an estimate,
  not a confirmed report date.

## U.S. splits view

![U.S. splits in the Calendar tab](calendar-splits.png)

Splits are sparse — one week is eleven events across two pages — so this view
uses the same windows, paging rules, and coverage labels as U.S. earnings. Each
row names the exact listing and shows the ratio in the provider's own words:
`1 for 100`, not `1:100`, because the wording carries the direction of a reverse
split. When the provider gives no ratio, the row says `ratio n/a`.

Effective dates and ratios were checked against an issuer before the view was
added: ADBT's 1-for-100 reverse split effective 2026-12-28 in the guest data
matches the issuer's 8-K filed 2026-12-23 on both the date and the ratio.

Splits stay display-only. No reminder reads them: a revised effective date or
ratio cannot yet be linked to the announcement it replaces.

## U.S. dividends view

![U.S. dividends in the Calendar tab](calendar-dividends.png)

Dividends are read **one exchange-local ex-date at a time**, because one day is a
large stream: 304 distributions across five requests on 2026-12-28. The day
picker offers today and the next six dates. Each row shows the exact listing, the
cash amount with the currency the provider states, and the pay date when it gives
one.

- The view has its own page budget of **12 pages**, separate from the earnings
  and split windows, and a read that reaches it says so instead of passing as
  complete.
- Deduplication is by the provider's `dividendId`, so two distributions for the
  same listing on the same day stay two rows.
- A row with no listing, ex-date, or distribution id is counted as unreadable
  rather than guessed at, and a page whose rows all name no listing is counted
  the same way: the rows already read stay, and the read says it stopped there
  instead of calling it the end of the feed.
- Amounts are shown exactly as declared. Nothing is rounded to a fixed number
  of places, so `0.15` stays `0.15` and the seven-place `0.1332237` a fund
  really declares keeps all seven places; the JSON and the table agree.

**Filter symbols** narrows the rows on screen by ticker or company name. It
is the same filter the Screener uses, so `BRK.B`, `BRK B`, and `BRK-B` all
match the same listing; the status says how many of the window's rows are
shown. It never changes what was read from the provider.

The first rows were checked against the issuers: MU's $0.15 ex 2026-12-28 payable
2027-01-13 and GE's $0.47 ex 2026-12-28 payable 2027-01-25 both match the
companies' own declarations. Boundaries behave like the exchange calendar: a
weekend returns no rows, and the next trading day returns its own 304.

The U.S. feed never reaches a reminder. Watchlist reminders still read only the
watchlist dividend dates.

## Command line

The same window is readable headlessly, with the coverage the tab shows:

```bash
alpa webull calendar --days 14
alpa webull calendar --days 30 --json
alpa webull splits --days 7
alpa webull splits --days 30 --json
alpa webull dividends --day 0
alpa webull dividends --day 2 --json
```

`--day` counts days after today on the exchange's calendar, so `0` is today's
ex-dates and returns no rows on a weekend.

The text form prints the window, the page count, and the fetch time, and names
the reason when the window is short. `--json` carries every event with its
listing id, exchange, quarter, estimate, and the `stopped` reason (only
`EmptyPage` means the provider's answer was read to its end).

## Dates and freshness

Dates are the exchange's own: the earnings feed supplies the release date, the
dividend feed the ex-date, and neither is shifted into the viewer's timezone. A
watchlist row whose observation is older than 48 hours is marked **stale** rather
than dropped, so an old date is visible but never presented as current. The same
48-hour window governs the reminder path, so a date too old to act on is also a
date the calendar will not treat as fresh. The U.S. view carries the oldest
observation behind its window instead of a per-row age, because every page is a
read of the same calendar.

## Verified provider limits

Probed on 2026-12-26:

- A U.S. earnings page is about 100 rows and each request echoes one more than
  the page size; `pageSize` above 100 is not respected (500 returned 4 rows).
- Paging is `pageIndex` only. Page 1 and page 2 of the same window returned no
  overlapping rows, which is why the "shorter page ends it" rule is safe to
  apply and why the cap is still reported.
- Measured volume on 2026-12-26: the next 7 days is 104 events over 2 pages,
  14 days 219 over 3, and 30 days 1,032 over 11 — about one to three seconds
  each. A full quarter is roughly 10,000 events and a hundred pages, which is why
  the widest window offered is a month rather than a quarter.
- The corporate-action route also answers without ticker ids and honours the
  date window there, but the volumes rule it out for this view as it stands:
  one week of U.S. dividends (2026-12-27 to 2027-01-03) was **1,123 rows over 12
  pages**, against 11 splits and 104 earnings for the same week. A U.S.
  dividends view needs its own paging budget and its own dedupe key
  (`dividendId`), so the U.S. view stays earnings-only.

## Limits

- The U.S. views read one date range for earnings and splits and one ex-date
  for dividends; they are not a market-wide feed and never feed a score.
- It never changes quotes, alerts, scores, or valuation, and no score reads it.
- Split *reminders* stay deferred (the dates and ratios are listed), until a
  revised event can be matched to the announcement it replaces.
- **Refresh** re-asks the current view. The tab repaints when a request starts
  and when it lands, so a slow answer still reaches an open view and nothing
  polls. `tools/ui/screener-webull-smoke.sh` covers both views against fixture
  HTTP: two slow watchlist answers filling an empty tab, a split failure that
  keeps dividends, and a U.S. window read across short, full, repeated, capped,
  and failed pages, plus a slow answer for an old window that must not replace
  the window chosen after it.
