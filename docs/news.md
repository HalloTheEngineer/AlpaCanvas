# News

AlpaCanvas has a read-only news view that merges headlines from two providers.
Nothing here submits orders or changes account data.

## Open the news view

Click the document icon in the top bar, or run `alpa gui` and open **News**.
The dialog fetches headlines when it opens and whenever you press **Refresh**.

Controls:

- **Scope**: `Selected symbol` or `Watchlist symbols`. The selected symbol is
  always first; TradingView news covers at most the first three symbols because
  its public endpoint is per symbol. Alpaca news accepts the whole set in one
  request, up to 50 symbols.
- **Sources**: `All sources`, `Alpaca`, or `TradingView`.
- **Filter**: case-insensitive keyword over headlines, summaries, and symbols.
- **Refresh** and **Mark all read**.

Click a story to mark it read and open its link in the default browser. Read
ids are stored in `news-read.json` under the config directory and capped at
1,000 entries. Provider filters are local to the open dialog and are not
persisted.

## Providers

- **Alpaca**: `GET /v1beta1/news` through the configured data URL. It needs
  working Alpaca credentials and may be unavailable on plans without news
  entitlements. If it fails, TradingView stories still load.
- **TradingView**: the public
  `news-headlines.tradingview.com/v2/headlines` endpoint. A plain symbol is
  resolved through TradingView's public symbol search first, because the news
  endpoint needs an exchange-qualified symbol such as `NASDAQ:AAPL` or
  `CRYPTO:BTCUSD`. No sign-in is required. This is an unofficial source and
  may be delayed; `permission: pro` stories are marked with `PRO`.

Stories are deduplicated by provider id or canonical URL, with related symbols
merged onto the surviving story. Provider failures are reported in the dialog
status line and never discard results from the other provider. TradingView news
requests appear in the developer network panel as **TradingView HTTP** traffic.

## CLI

```bash
alpa news AAPL --source alpaca --limit 10 --json
alpa news AAPL --source tradingview --limit 10
alpa news AAPL --source all
alpa news --source tradingview --limit 5   # global headlines
```

`--source` accepts `all`, `alpaca`, `tradingview` (also `tv`). JSON output
is an array of normalized story objects, so it composes with the other `alpa`
probes. Without a symbol, Alpaca returns market-wide news and TradingView
returns global headlines.

## Limitations

- TradingView's endpoint has no pagination and returns at most 200 recent
  headlines per request.
- Story bodies are not exposed as JSON. The view links out to the publisher or
  the TradingView story page.
- RSS/Atom feeds and native notifications are not included yet.
