# Historical bar cache

AlpaCanvas caches historical bars on disk so the chart can render instantly at
startup and after switching symbols. The cache holds market data only; account
data, tokens, and API keys are never written there.

## Location

```text
$XDG_CACHE_HOME/alpacanvas/bars/
# usually ~/.cache/alpacanvas/bars/
```

Files are versioned JSON, keyed by symbol, timeframe, feed, and adjustment.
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
request while its series is fresh.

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

The GUI settings dialog (`Ctrl+,`) shows the cache path and size, and can clear
the cache without leaving the app.

Add `--json` for machine-readable output.

## What is not cached

- Account, positions, orders, or clock
- Watchlist quotes
- Credentials or profile data

Those remain live REST requests, with market-aware cadence and an inactive-window
pause.
