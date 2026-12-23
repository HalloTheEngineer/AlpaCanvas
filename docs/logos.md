# Ticker logos

Ticker logos appear beside symbols in asset search, the watchlist, positions,
orders, and their tables. Two providers are available:

| Provider | Default | Format | Attribution |
|---|---|---|---|
| **Elbstream** | yes | PNG | Required for the free tier |
| **TradingView** | no | SVG | Optional alternative |

Pick one under **Settings → Appearance → Ticker logos**. The change applies to
rows already on screen; each provider keeps its own local cache, so switching
back and forth does not re-download anything.

Logos are drawn in a circular clip, 16 px in the watchlist, 18 px in the
positions/orders tables, and 36 px in asset search. The same widget and
silhouette are used for both providers. A colored monogram with the ticker's first letters stands in when a
logo is missing, still loading, or cannot be decoded.

## Elbstream

- Endpoint: `https://api.elbstream.com/logos/symbol/{symbol}?format=png&size=64`
- No API key
- Returns PNG data or 404 when no logo exists
- Cache: `$XDG_CACHE_HOME/alpacanvas/logos/elbstream/{symbol}.png`
- Upgrades still read the legacy flat path
  `$XDG_CACHE_HOME/alpacanvas/logos/{symbol}.png`

## TradingView

TradingView does not serve one URL per ticker, so AlpaCanvas resolves the
ticker to a logo id first:

1. Query the public symbol search at
   `https://symbol-search.tradingview.com/symbol_search/v3/?text={symbol}`.
2. Prefer an exact ticker match, and among those a primary listing. The
   returned `logoid` is cached next to the logo.
3. Fetch `https://s3-symbol-logo.tradingview.com/{logoid}.svg`.

- Cache: `$XDG_CACHE_HOME/alpacanvas/logos/tradingview/{symbol}.svg`
- Logo id cache: `$XDG_CACHE_HOME/alpacanvas/logos/tradingview/{symbol}.logoid`
- SVG logos need a librsvg gdk-pixbuf loader; without one the monogram is
  shown instead. Elbstream's PNGs have no such dependency.

Indices and crypto pairs usually have a logo id too, for example `GER40`
resolves to the DAX index and `SPY` to its ETF listing.

## Caching and freshness

Both providers use the same rules:

- TTL: 30 days for logos and cached logo ids
- Missing logos are remembered with a `{symbol}.missing` marker for 24 hours,
  so repeated failures do not hammer the provider
- Cached logos load immediately on startup; downloads happen on a background
  worker so the UI stays responsive
- A newly downloaded logo replaces the monogram without a restart
- Asset-search rows use loaded textures and the disk cache only; uncached
  symbols keep their monogram instead of launching a fetch for every result

Clearing `$XDG_CACHE_HOME/alpacanvas/logos/` forces a fresh fetch on the next
watchlist, positions, or orders row build.

## Attribution

Elbstream's free tier requires a visible link back to Elbstream wherever logos
are shown. AlpaCanvas credits **Ticker logos — Elbstream** in the **About**
panel, opened from the info button next to Settings, next to an optional
**Ticker logos (optional) — TradingView** credit. If you distribute AlpaCanvas, review Elbstream's
terms: the free tier may require the link to remain visible on every page where
logos appear, or a license that matches your distribution.

The application ships no TradingView brand assets: ticker logos are fetched at
runtime from TradingView's own CDN. The TradingView-style look is an
unofficial interpretation of the layout.

## Privacy

With Elbstream, logo requests contain only the ticker symbol. With TradingView,
the symbol is sent to its public symbol search and the resolved logo id to its
logo CDN; symbols written as pairs are compacted first (`BTC/USD` becomes
`BTCUSD`). No account data, credentials, positions, or orders are sent to
either provider.
