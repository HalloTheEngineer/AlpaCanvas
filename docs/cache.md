# Historical bar cache

AlpaCanvas caches historical bars on disk so the chart can render instantly at
startup and after switching symbols. The cache holds market data only; account
data, tokens, and API keys are never written there.

## Location

```text
$XDG_CACHE_HOME/alpacanvas/bars/
# usually ~/.cache/alpacanvas/bars/
```

Files are versioned JSON, keyed by market, symbol, timeframe, feed, and
adjustment. Equity and crypto series can never collide.
Writes are atomic: a temporary file is written and renamed into place. Directories
are owner-only and files are created with `0600`.

## Freshness

The engine uses the cached series immediately when it is fresh, then reconciles
with the latest two bars. Full history is refreshed every five minutes while the
market is open and every fifteen minutes while it is closed.

| Timeframe | Fresh while open | Fresh while closed |
|---|---|---|
| 1Min | 30s | 5min |
| 5Min | 1min | 10min |
| 15Min | 2min | 15min |
| 1Hour | 5min | 30min |
| 1Day | 5min | 1hour |
| 1Week / 1Month | 30min | 1hour |

If the network fails, the cached chart remains visible and the status bar reports
the error. Switching back to a recently viewed symbol/timeframe does not issue a
request while its series is fresh. Crypto pairs use their own endpoint and are
treated as always open for freshness and refresh scheduling.

## Limits

- Maximum 256 files
- Maximum 50 MB total
- Oldest files are pruned first

## Commands

```bash
alpa cache path     # print the cache directory
alpa cache stats    # file count and size
alpa cache prune    # enforce the size/file limits
alpa cache clear    # remove all cached bars
```

**Settings → System → Cache** (`Ctrl+,`) shows the cache path and size, and can
clear the cache without leaving the app.

Add `--json` for machine-readable output.

## Account equity history

The equity graph uses a separate cache:

```text
$XDG_CACHE_HOME/alpacanvas/equity/
# usually ~/.cache/alpacanvas/equity/
```

Equity history is account data, so this cache is scoped by a hash of the
paper/live environment and account id. The account id is not stored in
plaintext, and one account can never read another account's file. Files are
versioned JSON, written atomically with `0600` permissions. Keys include the
range (or custom start/end dates) and the intraday reporting mode. Only
timestamps, equity values, cashflows, the base value, and fetch time are
stored; tokens, credentials, positions, and orders are never written.

Cached history renders immediately and is revalidated in the background.
Freshness is 60 seconds while the market is open and 300 seconds while closed,
adjusted by the refresh cadence. The cache is pruned to 64 files / 20 MB.

```bash
alpa cache equity path    # print the equity cache directory
alpa cache equity stats   # file count and size
alpa cache equity clear   # remove cached equity history
```

**Settings → System → Cache** shows both caches and can clear either one.

## Other caches

- The active equity and crypto asset list is cached at
  `$XDG_CACHE_HOME/alpacanvas/assets.json` for 24 hours and feeds search and
  ticker validation.
- Watchlist snapshot quotes are kept in memory for 5 seconds while their market
  is open and 30 seconds while it is closed. The batch is reused when switching
  lists or reopening the pane; it is not written to disk.
- Webull guest responses, when those optional capabilities are enabled, are
  cached at `$XDG_CACHE_HOME/alpacanvas/webull/`: one small JSON body per
  request, namespaced by origin so a fixture server can never answer a real
  lookup with its own entries. Cached responses older than 14 days are not
  served, even during a provider outage. Periodic pruning removes files past
  that age and keeps the newest 512 completed entries.
- FRED, SEC, and Finnhub responses live beside them in their own directories.
  Cached FRED series are not served once they are a week old: a valuation built
  on a month-old macro series is worse than none.
- Every provider cache writes through one shared atomic writer. Each write uses
  its own temporary file and replaces the entry only when the body is complete,
  so overlapping reads from the app and the CLI cannot truncate or swap an entry
  mid-write. Webull and FRED also parse a body before storing it, so a malformed
  answer cannot replace a good entry, and Finnhub merges its whole-file cache
  field by field on write so two overlapping scans keep each other's symbols.

## Polling cadence

Settings exposes three independent delays:

- **Chart refresh** — REST reconciliation for bars, used when WebSocket data
  is unavailable or while catching up. Live WebSocket trades still update the
  chart continuously.
- **Account refresh** — account, positions, orders, and clock. Default 10
  seconds while the market is open.
- **Quote fallback** — batched watchlist snapshots when WebSocket trades are
  unavailable. Default 60 seconds while the market is open.

Closed-market intervals back off automatically. Every cadence is clamped to a
sane minimum so a setting cannot cause a request storm.

## What is not cached

- Account, positions, orders, or clock (live REST)
- Credentials or profile data

Equity history is the one account-data cache, and it is stored separately as
described above. Everything else remains live REST with market-aware cadence
and an inactive-window pause.
