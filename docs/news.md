# News

AlpaCanvas has a read-only news view that merges headlines from Alpaca,
public TradingView, and your own RSS/Atom feeds. Stories open in an embedded
WebKit reader beside the list. The list and reader sit in a centered column,
with roomier rows, larger headlines, and a reader pane wide enough to wrap a
headline instead of clipping it. Nothing here submits orders or changes account
data.

![News tab with the headline list and embedded reader](news.png)

## Open the news view

Open it from the new-tab launcher (`Ctrl+T` → **News**). The tab fetches
headlines when it opens and whenever you press **Refresh**. The gear button
opens feed and notification settings. See [Tab workspace](tabs.md).

Controls:

- **Scope**: `Selected symbol` or `Watchlist symbols`. The selected symbol is
  always first; TradingView news covers at most the first three symbols because
  its public endpoint is per symbol. Alpaca news accepts the whole set in one
  request, up to 50 symbols. RSS feeds are feed-wide.
- **Sources**: `All sources`, `Alpaca`, `TradingView`, or `RSS feeds`.
- **Filter**: case-insensitive keyword over headlines, summaries, and symbols.
- **Refresh** and **Mark all read**.

Click a story to mark it read and load it in the embedded reader on the
right. Read ids are stored in `news-read.json` under the config directory and
capped at 1,000 entries. Provider filters are local to the open tab and are
not persisted. Refreshing keeps stories from providers that returned no new
items.

## Embedded reader

The news tab is split into a headline list and a WebKitGTK article reader.
Selecting a story loads the publisher page inside AlpaCanvas, so headlines
from TradingView, Dow Jones, GuruFocus, and other providers can be read
without leaving the app. The reader keeps its own toolbar with back, forward,
reload, stop, **Open in browser**, and **Copy link**; the selected story's
headline, provider, time, symbols, and summary stay pinned above the page.

The reader is deliberately limited:

- A fresh ephemeral network session is used for each tab, and cookies and
  site data are not persisted between runs.
- Only `http` and `https` navigation is allowed. Downloads, popups, file
  access, media capture, and permission prompts are blocked.
- JavaScript is enabled for publisher compatibility; some sites still refuse
  to render in an embedded view. If a page fails, use **Open in browser**.
- Alpaca and TradingView supply headlines and summaries, not the full article
  body. A provider that has no article URL shows its summary only. Stories
  marked `PRO` or `permission: headline` can still be paywalled or truncated
  by the publisher.

WebKitGTK is a system dependency of the GUI build. Install
`libwebkitgtk-6.0-dev` on Debian/Ubuntu or `webkitgtk-6.0` on Arch/Fedora.
The headless `--no-default-features` build does not need it.

## Providers

- **Alpaca**: `GET /v1beta1/news` through the configured data URL. It needs
  working Alpaca credentials and may be unavailable on plans without news
  entitlements. If it fails, the other providers still load.
- **TradingView**: the public
  `news-headlines.tradingview.com/v2/headlines` endpoint. A plain symbol is
  resolved through TradingView's public symbol search first, because the news
  endpoint needs an exchange-qualified symbol such as `NASDAQ:AAPL` or
  `CRYPTO:BTCUSD`. No sign-in is required. This is an unofficial source and
  may be delayed; `permission: pro` stories are marked with `PRO`.
- **RSS/Atom**: add http or https feed URLs in Settings → News → Feeds and
  notifications. Feed titles, links, summaries, categories, and publication
  dates are normalized into the same story model. The parser also accepts JSON
  Feed. Markup is stripped and summaries are truncated. Up to 50 feeds and 50
  stories per feed are kept. Embedded credentials and non-http schemes are
  rejected. Responses are capped at 2 MiB and 15 seconds.

Stories are deduplicated by provider id or canonical URL, with related symbols
merged onto the surviving story. Provider failures are reported in the tab
status line and never discard results from another provider. TradingView and
feed traffic appear in the developer network panel as **TradingView HTTP** and
**Feed HTTP**.

## Background refresh and notifications

When desktop notifications are enabled, AlpaCanvas polls news in the background
every 2–30 minutes (5 minutes by default) while the app is running. Feeds that
send an `ETag` are revalidated with `If-None-Match`; a `304` returns no stories.
Only stories not seen on a previous refresh can trigger a notification.
On first launch, existing stories are marked seen silently, so there is no
backlog burst.

Notifications are **off by default**. Settings → News → Feeds and notifications
offers:

- Desktop notifications on/off.
- Refresh interval, minimum gap between notifications (15–900 seconds), and a rolling hourly cap (1–30).
- Quiet hours in local system time. Multiple new stories are combined into a single notification.
- Scope (selected symbol or watchlist), keyword, and provider switches.
- **Send test notification**.

Notifications are delivered only while AlpaCanvas is running. There is no
background daemon.

## CLI

```bash
alpa news AAPL --source alpaca --limit 10 --json
alpa news AAPL --source tradingview --limit 10
alpa news --source all
alpa news --source rss --feed https://example.com/feed.xml --limit 10
alpa news --source rss                      # configured feeds
alpa news --source rss --limit 5            # global feed headlines
```

ga`--source` accepts `all`, `alpaca`, `tradingview` (also `tv`), and
`rss`. Repeatable `--feed URL` overrides configured feeds for one probe.
JSON output is an array of normalized story objects, so it composes with the
other `alpa` probes. Without a symbol, Alpaca returns market-wide news and
TradingView returns global headlines.

## Limitations

- TradingView's endpoint has no pagination and returns at most 200 recent
  headlines per request.
- Story bodies are not exposed as JSON. The view links out to the publisher or
  the TradingView story page.
- Private TradingView account news is not included; it depends on entitlements.
