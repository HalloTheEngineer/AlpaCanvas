# Ticker logos

Ticker logos in the watchlist, positions, and orders are
provided by the [Elbstream Logo API](https://elbstream.com/logos).

## Source

- Endpoint: `https://api.elbstream.com/logos/symbol/{symbol}?format=png&size=64`
- No API key
- Returns PNG data or 404 when no logo exists
- Logos are fetched in a background worker so the UI stays responsive

## Local cache

- Location: `$XDG_CACHE_HOME/alpacanvas/logos/`
- File: `{symbol}.png`
- TTL: 30 days
- Missing logos are remembered with a `{symbol}.missing` marker for 24 hours
- Cached logos are loaded immediately on startup
- A colored monogram is shown when a logo is unavailable

## Attribution

The free Elbstream tier requires a visible link back to Elbstream wherever
logos are shown. AlpaCanvas places a **Logos by Elbstream** credit in the
**About** panel, opened from the info button next to Settings. If you
distribute AlpaCanvas, review Elbstream's terms: the free tier may require the
link to remain visible on every page where logos appear, or a license that
matches your distribution.

## Privacy

Logo requests contain only the ticker symbol. No account data, credentials,
positions, or orders are sent to Elbstream.
