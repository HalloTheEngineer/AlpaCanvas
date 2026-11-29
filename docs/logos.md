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
logos are shown. AlpaCanvas places a **Logos by Elbstream** link at the bottom
of the watchlist sidebar. If you distribute AlpaCanvas as a commercial product,
review Elbstream's terms or obtain a license that matches your distribution.

## Privacy

Logo requests contain only the ticker symbol. No account data, credentials,
positions, or orders are sent to Elbstream.
