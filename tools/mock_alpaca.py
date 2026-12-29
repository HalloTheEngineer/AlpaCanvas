import asyncio
import datetime
import json
import math
import os
import random
import threading

import websockets
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import urlparse, parse_qs
from zoneinfo import ZoneInfo

EXPECTED_KEY = os.environ.get("MOCK_KEY", "PKMOCK")
EXPECTED_SECRET = os.environ.get("MOCK_SECRET", "SKMOCK")
MOCK_OAUTH_TOKEN = os.environ.get("MOCK_OAUTH_TOKEN", "MOCKOAUTH")

random.seed(7)
NY = ZoneInfo("America/New_York")
BASE_PRICES = {
    "SPY": 420.0,
    "QQQ": 355.0,
    "AAPL": 180.0,
    "MSFT": 410.0,
    "NVDA": 130.0,
    "TSLA": 250.0,
    "AMD": 110.0,
    "META": 500.0,
    "AMZN": 190.0,
    "GOOGL": 175.0,
    "NFLX": 620.0,
    "JPM": 210.0,
    "BTC/USD": 64000.0,
    "ETH/USD": 3100.0,
    "ANT": 220.0,
}


# US market holidays the app's calendar also knows, so a fixture never puts a
# bar on a day the session logic skips.
HOLIDAYS = {
    datetime.date(2025, 11, 27),
    datetime.date(2025, 12, 25),
    datetime.date(2026, 1, 1),
    datetime.date(2026, 1, 19),
    datetime.date(2026, 2, 16),
    datetime.date(2026, 4, 3),
    datetime.date(2026, 5, 25),
    datetime.date(2026, 6, 19),
    datetime.date(2026, 7, 3),
    datetime.date(2026, 9, 7),
    datetime.date(2026, 11, 26),
    datetime.date(2026, 12, 25),
    datetime.date(2027, 1, 1),
}


# Half sessions the app's calendar also knows; the closing print is 13:00 ET.
EARLY_CLOSES = {
    datetime.date(2025, 11, 28),
    datetime.date(2025, 12, 24),
    datetime.date(2026, 11, 27),
    datetime.date(2026, 12, 24),
}


def trading_day(day):
    date = day.date() if isinstance(day, datetime.datetime) else day
    return date.weekday() < 5 and date not in HOLIDAYS


def bar_end():
    """The last session the fixture carries bars for, in Eastern dates.

    Before the open the newest completed session is the previous trading day;
    during and after it, today's bar is the one on screen. Using the UTC date
    here would add a bar dated a day early once the Eastern evening starts.
    """
    now = datetime.datetime.now(NY)
    day = now.date()
    if now.hour * 60 + now.minute < 9 * 60 + 30:
        day -= datetime.timedelta(days=1)
    while not trading_day(day):
        day -= datetime.timedelta(days=1)
    return day


BAR_END = bar_end()


def make_bars(seed, start_price):
    rng = random.Random(seed)
    series = []
    price = start_price
    day = BAR_END - datetime.timedelta(days=420)
    while day <= BAR_END:
        if trading_day(day):
            o = price
            c = max(1.0, o * (1 + rng.gauss(0.0007, 0.011)))
            h = max(o, c) * (1 + abs(rng.gauss(0, 0.004)))
            l = min(o, c) * (1 - abs(rng.gauss(0, 0.004)))
            v = int(abs(rng.gauss(48_000_000, 14_000_000)))
            # A session opens at 09:30 ET, so the timestamp stays on its own
            # Eastern date instead of falling back to the previous one.
            series.append({"t": f"{day.isoformat()}T14:30:00Z", "o": round(o, 2),
                           "h": round(h, 2), "l": round(l, 2), "c": round(c, 2),
                           "v": v, "n": v // 500, "vw": round((o + c) / 2, 2)})
            price = c
        day += datetime.timedelta(days=1)
    return series


BARS_BY_SYMBOL = {
    symbol: make_bars(7 + index * 31, price)
    for index, (symbol, price) in enumerate(BASE_PRICES.items())
}
# One asset has no Alpaca series at all, so a check can exercise the chart's
# Webull fallback through the provider path instead of an injected series.
BARS_BY_SYMBOL["DUAL"] = []
DEFAULT_BARS = BARS_BY_SYMBOL["SPY"]

INTRADAY_STEPS = {"1Min": 1, "5Min": 5, "15Min": 15, "30Min": 30, "1Hour": 60, "4Hour": 240}


def make_intraday(seed, start_price, step_minutes, targets=()):
    """Generate weekday bars from 04:00 to 20:00 ET, including extended hours.

    Each session is rescaled so its 15:59 close equals the daily close for that
    day, because the app reads regular-session closes from the last minute bars.
    Without the anchor the walk drifts away from the daily series and the
    watchlist percentages disagree with the chart.
    """
    rng = random.Random(seed)
    series = []
    price = start_price
    end_day = BAR_END
    days = []
    day = end_day
    while len(days) < 8:
        if trading_day(day):
            days.append(day)
        day -= datetime.timedelta(days=1)
    closes = list(targets)[-8:]
    for index, date in enumerate(reversed(days)):
        session = []
        minute = 4 * 60
        while minute < 20 * 60:
            local = datetime.datetime.combine(
                date,
                datetime.time(minute // 60, minute % 60),
                tzinfo=NY,
            )
            moment = local.astimezone(datetime.timezone.utc)
            o = price
            c = max(1.0, o * (1 + rng.gauss(0.0002, 0.0018)))
            h = max(o, c) * (1 + abs(rng.gauss(0, 0.0008)))
            l = min(o, c) * (1 - abs(rng.gauss(0, 0.0008)))
            v = int(abs(rng.gauss(120_000, 40_000)))
            session.append({
                "t": moment.strftime("%Y-%m-%dT%H:%M:%SZ"),
                "o": round(o, 2),
                "h": round(h, 2),
                "l": round(l, 2),
                "c": round(c, 2),
                "v": v,
            })
            price = c
            minute += step_minutes
        if index < len(closes) and session:
            close_hour = 13 if date in EARLY_CLOSES else 16
            regular = [
                bar for bar in session
                if datetime.datetime.fromisoformat(
                    bar["t"].replace("Z", "+00:00")
                ).astimezone(NY).hour < close_hour
            ]
            base = regular[-1]["c"] if regular else None
            target = closes[index]
            if base:
                factor = target / base
                for bar in session:
                    for key in ("o", "h", "l", "c"):
                        bar[key] = round(bar[key] * factor, 2)
                price = session[-1]["c"]
        series.extend(session)
    return series


INTRADAY_BY_SYMBOL = {
    symbol: {
        timeframe: make_intraday(
            11 + index * 17,
            price,
            step,
            [row["c"] for row in BARS_BY_SYMBOL[symbol][-8:]],
        )
        for timeframe, step in INTRADAY_STEPS.items()
    }
    for index, (symbol, price) in enumerate(BASE_PRICES.items())
}

# A deterministic short, exhausted series for wheel-zoom regression tests.
BARS_BY_SYMBOL["ANT"] = BARS_BY_SYMBOL["ANT"][-5:]
for bars in INTRADAY_BY_SYMBOL["ANT"].values():
    del bars[:-5]

ASSET_NAMES = {
    "SPY": "SPDR S&P 500 ETF Trust",
    "QQQ": "Invesco QQQ Trust",
    "AAPL": "Apple Inc.",
    "MSFT": "Microsoft Corporation",
    "NVDA": "NVIDIA Corporation",
    "TSLA": "Tesla, Inc.",
    "AMD": "Advanced Micro Devices, Inc.",
    "META": "Meta Platforms, Inc.",
    "AMZN": "Amazon.com, Inc.",
    "GOOGL": "Alphabet Inc.",
    "NFLX": "Netflix, Inc.",
    "JPM": "JPMorgan Chase & Co.",
    "ANT": "Anthropic Inc.",
    # A known asset with no Alpaca series: the chart has to fall back for it.
    "DUAL": "Dual Venue Fixture",
}

CRYPTO_NAMES = {
    "BTC/USD": "Bitcoin / US Dollar",
    "ETH/USD": "Ethereum / US Dollar",
}

ACCOUNT = {
    "id": "mock-account", "account_number": "PA3MOCK1234", "status": "ACTIVE", "currency": "USD",
    "cash": "25000.50", "buying_power": "50001.00", "equity": "102345.67", "last_equity": "101900.00",
    "long_market_value": "77345.17", "short_market_value": "0", "daytrade_count": 1,
    "pattern_day_trader": False, "trading_blocked": False, "account_blocked": False,
}
ORDERS = [
    {"id": "mock-order-1", "client_order_id": "alpa-1", "symbol": "AAPL", "side": "sell",
     "type": "limit", "qty": "10", "filled_qty": "0", "limit_price": "195.00",
     "status": "new", "time_in_force": "day",
     "submitted_at": "2026-11-27T14:02:11Z"},
    {"id": "mock-order-2", "client_order_id": "alpa-2", "symbol": "MSFT", "side": "buy",
     "type": "limit", "qty": "5", "filled_qty": "2", "limit_price": "410.50",
     "status": "partially_filled", "time_in_force": "day",
     "submitted_at": "2026-11-27T13:31:02Z"},
]

def news_items():
    """Dated relative to today, so the summary's 14-day window has items."""
    def stamp(days_ago, hour):
        day = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=days_ago)
        return day.replace(hour=hour, minute=0, second=0, microsecond=0).isoformat().replace("+00:00", "Z")
    return [
    {"id": "mock-news-1", "headline": "Apple expands its services business",
     "summary": "Apple reported growth in services and wearables.",
     "author": "Mock Wire", "source": "benzinga",
     "created_at": stamp(1, 14), "updated_at": stamp(1, 14),
     "url": "https://example.com/news/aapl-services", "symbols": ["AAPL"],
     "images": [{"size": "large", "url": "https://example.com/images/aapl.png"}]},
    {"id": "mock-news-2", "headline": "Chip demand lifts semiconductor shares",
     "summary": "Semiconductor stocks moved higher in morning trading.",
     "author": "Mock Wire", "source": "benzinga",
     "created_at": stamp(2, 13), "updated_at": stamp(2, 13),
     "url": "https://example.com/news/chips", "symbols": ["NVDA", "AMD"],
     "images": []},
    {"id": "mock-news-3", "headline": "Bitcoin holds above a key level",
     "summary": "Crypto traders watched the latest range.",
     "author": "Mock Wire", "source": "benzinga",
     "created_at": stamp(3, 12), "updated_at": stamp(3, 12),
     "url": "https://example.com/news/bitcoin", "symbols": ["BTCUSD"],
     "images": []},
    {"id": "mock-news-4", "headline": "S&P 500 ETFs see steady flows",
     "summary": "Index funds attracted inflows.",
     "author": "Mock Wire", "source": "benzinga",
     "created_at": stamp(4, 11), "updated_at": stamp(4, 11),
     "url": "https://example.com/news/spy-flows", "symbols": ["SPY"],
     "images": []},
    ]

POSITIONS = [{
    "asset_id": "mock", "symbol": "AAPL", "exchange": "NASDAQ", "asset_class": "us_equity",
    "qty": "10", "qty_available": "10", "avg_entry_price": "180.25", "side": "long",
    "market_value": "1912.50", "cost_basis": "1802.50", "unrealized_pl": "110.00",
    "unrealized_plpc": "0.0610", "current_price": "191.25", "lastday_price": "189.00",
    "change_today": "0.0119",
}, {
    "asset_id": "mock2", "symbol": "MSFT", "exchange": "NASDAQ", "asset_class": "us_equity",
    "qty": "5", "qty_available": "5", "avg_entry_price": "400.00", "side": "long",
    "market_value": "2050.00", "cost_basis": "2000.00", "unrealized_pl": "50.00",
    "unrealized_plpc": "0.0250", "current_price": "410.00", "lastday_price": "405.00",
    "change_today": "0.0123",
}]

def _parse_time(value):
    try:
        return datetime.datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None


PORTFOLIO_STEPS = {"1Min": 60, "5Min": 300, "15Min": 900, "1H": 3600, "1D": 86400}
PORTFOLIO_COUNTS = {"1D": 390, "1W": 390, "1M": 147, "3M": 65, "1A": 252, "all": 756}


def select_portfolio_history(qs):
    period = qs.get("period", ["1M"])[0]
    timeframe = qs.get("timeframe", ["1D"])[0]
    step = PORTFOLIO_STEPS.get(timeframe, 86400)
    start_raw = qs.get("start", [None])[0]
    end_raw = qs.get("end", [None])[0]
    start_dt = _parse_time(start_raw) if start_raw else None
    end_dt = _parse_time(end_raw) if end_raw else None
    if start_dt is not None and end_dt is not None and end_dt > start_dt:
        count = int((end_dt - start_dt).total_seconds() // step) + 1
        count = max(2, min(count, 2000))
        timestamps = [int((start_dt + datetime.timedelta(seconds=step * i)).timestamp())
                      for i in range(count)]
    else:
        count = PORTFOLIO_COUNTS.get(period, 120)
        end_dt = datetime.datetime.now(datetime.timezone.utc).replace(second=0, microsecond=0)
        timestamps = [int((end_dt - datetime.timedelta(seconds=step * (count - 1 - i))).timestamp())
                      for i in range(count)]

    deposits = [0.0] * count
    withdrawals = [0.0] * count
    dividends = [0.0] * count
    if count > 6:
        deposits[count // 3] = 5000.0
        withdrawals[count // 2] = -1000.0
        dividends[count // 4] = 25.0
    flows = [deposit + withdrawal for deposit, withdrawal in zip(deposits, withdrawals)]
    cumulative = []
    running = 0.0
    for flow in flows:
        running += flow
        cumulative.append(running)

    start_value = 98000.0
    target = float(ACCOUNT["equity"]) - cumulative[-1]
    performance = []
    for i in range(count):
        progress = i / max(count - 1, 1)
        value = start_value + (target - start_value) * progress + 700 * math.sin(i / 9)
        performance.append(value)
    equity = [round(value + flow, 2) for value, flow in zip(performance, cumulative)]
    equity[-1] = float(ACCOUNT["equity"])
    base_value = round(performance[0], 2)
    profit_loss = [round(value - base_value, 2) for value in equity]
    profit_loss_pct = [round((value - base_value) / base_value, 6) for value in equity]
    base_asof = datetime.datetime.fromtimestamp(timestamps[0], datetime.timezone.utc).date()
    return {
        "base_value": base_value,
        "base_value_asof": base_asof.isoformat(),
        "cashflow": {
            "CSD": deposits,
            "CSW": withdrawals,
            "DIV": dividends,
        },
        "equity": equity,
        "profit_loss": profit_loss,
        "profit_loss_pct": profit_loss_pct,
        "timeframe": timeframe,
        "timestamp": timestamps,
    }


def is_known(symbol):
    return symbol in BARS_BY_SYMBOL or symbol in ASSET_NAMES or symbol in CRYPTO_NAMES


def snapshot_for(symbol):
    # An asset with no series still needs a snapshot shape, so fall back to
    # the shared series rather than failing on an empty list.
    bars = BARS_BY_SYMBOL.get(symbol) or DEFAULT_BARS
    last = bars[-1]
    previous = bars[-2] if len(bars) > 1 else last
    return {
        "latestTrade": {"p": last["c"], "t": last["t"]},
        "dailyBar": last,
        "prevDailyBar": previous,
    }


def crypto_bars(symbol, qs):
    # Alpaca reports crypto volume as a fractional number.
    return [{**bar, "v": round(bar["v"] / 1_000_000, 3)} for bar in select_bars(symbol, qs)]


def select_bars(symbol, qs):
    limit = int(qs.get("limit", ["100"])[0])
    start_raw = qs.get("start", [None])[0]
    end_raw = qs.get("end", [None])[0]
    timeframe = qs.get("timeframe", ["1Day"])[0]
    symbol_bars = INTRADAY_BY_SYMBOL.get(symbol, {}).get(
        timeframe, BARS_BY_SYMBOL.get(symbol, DEFAULT_BARS)
    )
    if timeframe in INTRADAY_STEPS and symbol not in INTRADAY_BY_SYMBOL:
        symbol_bars = INTRADAY_BY_SYMBOL["SPY"][timeframe]
    if start_raw is None and end_raw is None:
        # Alpaca defaults start to the beginning of the current day, so a
        # range-less request returns only the latest bar.
        return symbol_bars[-1:]
    start_dt = _parse_time(start_raw) if start_raw else None
    end_dt = _parse_time(end_raw) if end_raw else None
    filtered = [
        bar for bar in symbol_bars
        if (start_dt is None or _parse_time(bar["t"]) >= start_dt)
        and (end_dt is None or _parse_time(bar["t"]) <= end_dt)
    ]
    if qs.get("sort", ["asc"])[0] == "desc":
        # Newest first, matching Alpaca's descending order.
        return list(reversed(filtered[-limit:]))
    # Earliest first, matching Alpaca's ascending order.
    return filtered[:limit]


# A mode a check changes at runtime; "ok" answers as the app expects.
MODE = {"name": "ok"}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        print("REQ", self.path, flush=True)

    def send_json(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def send_html(self, status, body):
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def send_feed(self, body):
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/rss+xml; charset=utf-8")
        self.send_header("ETag", '"mock-v1"')
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def authorized(self):
        key_ok = (self.headers.get("APCA-API-KEY-ID") == EXPECTED_KEY
                  and self.headers.get("APCA-API-SECRET-KEY") == EXPECTED_SECRET)
        bearer_ok = self.headers.get("Authorization") == f"Bearer {MOCK_OAUTH_TOKEN}"
        return key_ok or bearer_ok

    def do_POST(self):
        parsed = urlparse(self.path)
        if parsed.path != "/oauth/token":
            self.send_json(404, {"message": "not found"})
            return
        length = int(self.headers.get("Content-Length", "0"))
        params = parse_qs(self.rfile.read(length).decode())
        if params.get("grant_type", [""])[0] != "authorization_code" or not params.get("code"):
            self.send_json(400, {"error": "invalid_request"})
            return
        self.send_json(200, {
            "access_token": MOCK_OAUTH_TOKEN,
            "token_type": "bearer",
            "scope": "data",
        })

    def do_GET(self):
        parsed = urlparse(self.path)

        if parsed.path.startswith("/__mode/"):
            MODE["name"] = parsed.path.rsplit("/", 1)[-1] or "ok"
            self.send_json(200, {"mode": MODE["name"]})
            return

        if parsed.path == "/feed.xml":
            if self.headers.get("If-None-Match") == '"mock-v1"':
                self.send_response(304)
                self.send_header("ETag", '"mock-v1"')
                self.end_headers()
                return
            self.send_feed(
                '<?xml version="1.0" encoding="UTF-8"?>'
                '<rss version="2.0"><channel><title>Mock Wire</title>'
                '<link>http://127.0.0.1:8765</link>'
                '<item><title>Mock feed: Apple raises guidance</title>'
                '<description>AAPL guidance rose on strong services demand.</description>'
                '<link>https://example.com/mock-feed/aapl</link>'
                '<guid>mock-feed-aapl</guid><category>AAPL</category>'
                '<pubDate>Fri, 05 Dec 2025 14:30:00 +0000</pubDate></item>'
                '<item><title>Mock feed: index flows steady</title>'
                '<description>SPY saw steady inflows.</description>'
                '<link>https://example.com/mock-feed/spy</link>'
                '<guid>mock-feed-spy</guid><category>SPY</category>'
                '<pubDate>Fri, 05 Dec 2025 13:05:00 +0000</pubDate></item>'
                '</channel></rss>'
            )
            return
        if parsed.path == "/oauth/authorize":
            qs = parse_qs(parsed.query)
            redirect = qs.get("redirect_uri", [""])[0]
            state = qs.get("state", [""])[0]
            link = f"{redirect}?code=mock-code&state={state}"
            self.send_html(200, f'<p><a href="{link}">Authorize AlpaCanvas</a></p>')
            return
        if not self.authorized():
            self.send_json(401, {"message": "unauthorized"})
            return
        if parsed.path == "/v2/account":
            body = ACCOUNT
        elif parsed.path == "/v2/positions":
            body = POSITIONS
        elif parsed.path == "/v2/orders":
            body = ORDERS
        elif parsed.path == "/v2/clock":
            now = datetime.datetime.now(datetime.timezone.utc)
            et = now.astimezone(NY)
            minutes = et.hour * 60 + et.minute
            weekday = et.weekday() < 5
            open_now = weekday and 9 * 60 + 30 <= minutes < 16 * 60

            def at(day, hour, minute=0):
                return datetime.datetime.combine(
                    day, datetime.time(hour, minute), tzinfo=NY
                ).astimezone(datetime.timezone.utc)

            if open_now:
                next_close = at(et.date(), 16)
                next_open = at(et.date() + datetime.timedelta(days=1), 9, 30)
            else:
                day = et.date()
                if minutes >= 9 * 60 + 30 and weekday:
                    next_open = at(day + datetime.timedelta(days=1), 9, 30)
                else:
                    next_open = at(day, 9, 30)
                while next_open < now or next_open.astimezone(NY).weekday() >= 5:
                    stepped = next_open.astimezone(NY).date() + datetime.timedelta(days=1)
                    next_open = at(stepped, 9, 30)
                next_close = next_open + datetime.timedelta(hours=6, minutes=30)
            body = {
                "timestamp": now.isoformat().replace("+00:00", "Z"),
                "is_open": open_now,
                "next_open": next_open.isoformat().replace("+00:00", "Z"),
                "next_close": next_close.isoformat().replace("+00:00", "Z"),
            }
        elif parsed.path == "/v2/assets":
            qs = parse_qs(parsed.query)
            asset_class = qs.get("asset_class", ["us_equity"])[0]
            if asset_class == "crypto":
                body = [
                    {
                        "symbol": symbol,
                        "name": name,
                        "class": "crypto",
                        "exchange": "CRYPTO",
                        "status": "active",
                        "tradable": True,
                        "fractionable": True,
                    }
                    for symbol, name in CRYPTO_NAMES.items()
                ]
            else:
                body = [
                    {
                        "symbol": symbol,
                        "name": name,
                        "class": "us_equity",
                        "exchange": "NASDAQ",
                        "status": "active",
                        "tradable": True,
                        "fractionable": True,
                    }
                    for symbol, name in ASSET_NAMES.items()
                ]
        elif parsed.path == "/v2/account/portfolio/history":
            qs = parse_qs(parsed.query)
            body = select_portfolio_history(qs)
        elif parsed.path == "/v2/stocks/bars":
            qs = parse_qs(parsed.query)
            symbols = [s for s in qs.get("symbols", [""])[0].split(",") if s]
            body = {
                "bars": {symbol: select_bars(symbol, qs) for symbol in symbols if is_known(symbol)},
                "next_page_token": None,
            }

        elif parsed.path == "/v1beta3/crypto/us/bars":
            qs = parse_qs(parsed.query)
            symbols = [s for s in qs.get("symbols", [""])[0].split(",") if s]
            body = {
                "bars": {symbol: crypto_bars(symbol, qs) for symbol in symbols if is_known(symbol)},
                "next_page_token": None,
            }
        elif parsed.path == "/v1beta1/screener/stocks/most-actives":
            qs = parse_qs(parsed.query)
            top = min(int(qs.get("top", ["10"])[0]), 100)
            items = [
                {
                    "symbol": symbol,
                    "volume": 200_000_000 - index * 7_500_000,
                    "trade_count": 900_000 - index * 30_000,
                }
                for index, symbol in enumerate(ASSET_NAMES)
                if symbol in BARS_BY_SYMBOL
            ]
            now = datetime.datetime.now(datetime.timezone.utc)
            body = {
                "most_actives": items[:top],
                "last_updated": now.isoformat().replace("+00:00", "Z"),
            }
        elif parsed.path == "/v1beta1/screener/stocks/movers":
            qs = parse_qs(parsed.query)
            top = min(int(qs.get("top", ["10"])[0]), 50)
            gainers = [
                {"symbol": symbol, "percent_change": 9.4 - index * 1.7,
                 "change": 6.1 - index, "price": BARS_BY_SYMBOL[symbol][-1]["c"]}
                for index, symbol in enumerate(["AMZN", "NFLX", "GOOGL"])
            ]
            losers = [
                {"symbol": symbol, "percent_change": -7.2 - index * 1.3,
                 "change": -5.3 - index, "price": BARS_BY_SYMBOL[symbol][-1]["c"]}
                for index, symbol in enumerate(["JPM", "TSLA"])
            ]
            now = datetime.datetime.now(datetime.timezone.utc)
            body = {
                "gainers": gainers[:top],
                "losers": losers[:top],
                "last_updated": now.isoformat().replace("+00:00", "Z"),
            }
        elif parsed.path == "/v1/corporate-actions":
            qs = parse_qs(parsed.query)
            wanted = [s.upper() for s in qs.get("symbols", [""])[0].split(",") if s]
            types = set(t for t in qs.get("types", [""])[0].split(",") if t)
            # The app's calendar runs on Eastern dates, so the fixtures do too.
            today = datetime.datetime.now(datetime.timezone.utc).astimezone(NY).date()
            known = [symbol for symbol in ("AAPL", "MSFT", "NVDA", "AMZN") if symbol in BARS_BY_SYMBOL]
            action_symbols = [s for s in known if not wanted or s in wanted]
            dividends = [
                {
                    "id": f"div-{symbol}-{index}",
                    "symbol": symbol,
                    "cusip": "",
                    "rate": round(0.25 + index / 100, 2),
                    "special": False,
                    "foreign": False,
                    "process_date": (today + datetime.timedelta(days=2)).isoformat(),
                    "ex_date": (today + datetime.timedelta(days=2)).isoformat(),
                    "payable_date": (today + datetime.timedelta(days=18)).isoformat()
                    if index == 0
                    else None,
                    "record_date": (today + datetime.timedelta(days=3)).isoformat(),
                }
                for index, symbol in enumerate(action_symbols[:2])
                if not types or "cash_dividend" in types
            ]
            splits = [
                {
                    "id": f"split-{symbol}",
                    "symbol": symbol,
                    "cusip": "",
                    "new_rate": 4,
                    "old_rate": 1,
                    "process_date": (today + datetime.timedelta(days=5)).isoformat(),
                    "ex_date": (today + datetime.timedelta(days=5)).isoformat(),
                }
                for symbol in action_symbols[2:3]
                if not types or "forward_split" in types
            ]
            body = {
                "corporate_actions": {
                    "cash_dividends": dividends,
                    "forward_splits": splits,
                },
                # The documented last page sends null, not an empty string.
                "next_page_token": None,
            }
        elif parsed.path == "/v1beta1/news":
            qs = parse_qs(parsed.query)
            wanted = [s for s in qs.get("symbols", [""])[0].split(",") if s]
            limit = int(qs.get("limit", ["50"])[0])
            body = {"news": [
                item for item in news_items()
                if not wanted or any(s in wanted for s in item["symbols"])
            ][:limit]}
        elif parsed.path in ("/v2/stocks/snapshots", "/v1beta3/crypto/us/snapshots"):
            qs = parse_qs(parsed.query)
            symbols = [s for s in qs.get("symbols", [""])[0].split(",") if s]
            body = {symbol: snapshot_for(symbol) for symbol in symbols if is_known(symbol)}
        elif "/bars" in parsed.path:
            symbol = parsed.path.split("/")[3]
            qs = parse_qs(parsed.query)
            if not is_known(symbol):
                self.send_json(404, {"message": f"symbol not found: {symbol}"})
                return
            if MODE["name"] == "dualerror" and symbol == "DUAL":
                # Unlike an empty snapshot, a provider error cannot clear the
                # old chart on its own while Webull's new answer is held.
                self.send_json(503, {"message": "DUAL history unavailable"})
                return
            # One asset starts with no series and gains one on demand, so a
            # check can watch the primary provider replace a fallback series.
            series_source = symbol
            if MODE["name"] == "dualbars" and symbol == "DUAL":
                series_source = "SPY"
            body = {
                "bars": select_bars(series_source, qs),
                "symbol": symbol,
                "next_page_token": None,
            }
        else:
            body = {}
        self.send_json(200, body)

def last_close(symbol):
    bars = BARS_BY_SYMBOL.get(symbol, DEFAULT_BARS)
    return float(bars[-1]["c"])


async def stream_trades(ws, symbol):
    price = last_close(symbol)
    while True:
        price = max(1.0, price + random.uniform(-0.35, 0.35))
        now = datetime.datetime.now(datetime.timezone.utc)
        await ws.send(json.dumps([{
            "T": "t", "S": symbol, "p": round(price, 2), "s": 10,
            "t": now.isoformat().replace("+00:00", "Z"),
        }]))
        await asyncio.sleep(0.12)


async def stream_bars(ws, symbol):
    while True:
        await asyncio.sleep(2.0)
        now = datetime.datetime.now(datetime.timezone.utc).replace(second=0, microsecond=0)
        base = last_close(symbol)
        volume = 0.015 if symbol in CRYPTO_NAMES else 1500
        await ws.send(json.dumps([{
            "T": "b", "S": symbol, "o": base, "h": base + 2.0,
            "l": base - 2.0, "c": base + 1.0, "v": volume,
            "t": now.isoformat().replace("+00:00", "Z"),
        }]))


async def ws_handler(ws):
    await ws.send(json.dumps([{"T": "success", "msg": "connected"}]))
    tasks = []
    try:
        async for raw in ws:
            message = json.loads(raw)
            action = message.get("action")
            if action == "auth":
                if (message.get("key") != EXPECTED_KEY
                        or message.get("secret") != EXPECTED_SECRET):
                    await ws.send(json.dumps([{"T": "error", "msg": "auth failed"}]))
                    await ws.close()
                    return
                await ws.send(json.dumps([{"T": "success", "msg": "authenticated"}]))
            elif action == "subscribe":
                trades = message.get("trades", [])
                bars = message.get("bars", [])
                await ws.send(json.dumps([{
                    "T": "subscription",
                    "trades": trades,
                    "quotes": message.get("quotes", []),
                    "bars": bars,
                }]))
                for symbol in dict.fromkeys(trades):
                    tasks.append(asyncio.create_task(stream_trades(ws, symbol)))
                for symbol in dict.fromkeys(bars):
                    tasks.append(asyncio.create_task(stream_bars(ws, symbol)))
    except websockets.ConnectionClosed:
        pass
    finally:
        for task in tasks:
            task.cancel()


async def ws_main():
    async with websockets.serve(ws_handler, "127.0.0.1", 8766):
        await asyncio.Future()


def http_main():
    HTTPServer(("127.0.0.1", 8765), Handler).serve_forever()


if __name__ == "__main__":
    thread = threading.Thread(target=http_main, daemon=True)
    thread.start()
    asyncio.run(ws_main())
