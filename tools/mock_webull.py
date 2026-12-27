#!/usr/bin/env python3
"""A local stand-in for Webull's guest screener routes.

Used by the offline screener smoke through `ALPA_WEBULL_BASE`. The mode is
changed with `GET /__mode/<name>` so one process can answer a whole sequence:
empty results, a provider error, a histogram error, and a slow answer. Nothing
here is used outside tests, and no response carries credentials.
"""

import argparse
import datetime
import json
import threading
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

MODE = {"name": "ok"}

# One stable listing per symbol, so a search, an earnings row, and a corporate
# action for the same ticker all name the same id.
TICKERS = {}


def ticker_id(symbol):
    return TICKERS.setdefault(symbol, 913_300_000 + len(TICKERS))


def day(date_text, offset):
    base = datetime.date.fromisoformat(date_text or "2026-12-27")
    return (base + datetime.timedelta(days=offset)).isoformat()


def ticker_block(ticker, symbol, name=None, exchange="NASDAQ"):
    return {
        "tickerId": ticker,
        "symbol": symbol,
        "name": name or f"Fixture {symbol}",
        "disExchangeCode": exchange,
        "regionCode": "US",
        "currencyCode": "USD",
        "template": "stock",
    }


def earnings_row(ticker, symbol, date_text, year, quarter, end_date=None):
    return {
        "earningsReleaseId": ticker + quarter,
        "quoteId": ticker,
        "startDate": date_text,
        "endDate": end_date or date_text,
        "year": year,
        "quarter": quarter,
        "isUpcoming": 1,
        "epsEstimate": "1.25",
        "ticker": ticker_block(ticker, symbol),
    }

# Two U.S. listings that share one ticker. Their ids, exchanges, and series
# differ, so every step that names a listing can be told apart.
DUAL_FIRST = 913_500_001
DUAL_SECOND = 913_500_002
DUAL_SYMBOL = "DUAL"

DUAL_ROWS = [
    {
        "newly": False,
        "ticker": {
            "tickerId": DUAL_FIRST,
            "symbol": DUAL_SYMBOL,
            "name": "Dual Venue Fixture (ARCA)",
            "disExchangeCode": "NYSEARCA",
            "close": "101.00",
            "changeRatio": "0.0100",
            "marketValue": "900000000000",
            "volume": "1200000",
        },
        "values": {"wlas.screener.rule.price": "101.00"},
    },
    {
        "newly": False,
        "ticker": {
            "tickerId": DUAL_SECOND,
            "symbol": DUAL_SYMBOL,
            "name": "Dual Venue Fixture (NYSE)",
            "disExchangeCode": "NYSE",
            "close": "401.00",
            "changeRatio": "-0.0200",
            "marketValue": "800000000000",
            "volume": "900000",
        },
        "values": {"wlas.screener.rule.price": "401.00"},
    },
]

# Quote batches as the server saw them, oldest first, for a check that the
# app asks for 25 listings at a time and never more.
QUOTE_BATCHES = []
# History requests as the server answered them, so a check can prove the
# slow venue's series really was fetched before it was dropped.
HISTORY_REQUESTS = []
# Separate gates so one stale request can stay on the wire while a new
# request for the same listing is answered normally.
STALE_REPLIES = {
    kind: (threading.Event(), {"armed": False, "started": False, "finished": False})
    for kind in ("history", "markers")
}
# Ticker ids whose history requests wait until they are released. Holding a
# named listing makes a check deterministic instead of timing-dependent.
HELD = {}
# The same for quote batches: cleared means the next answer waits.
QUOTE_GATE = threading.Event()
QUOTE_GATE.set()

ROWS = [
    {
        "newly": False,
        "ticker": {
            "tickerId": 913256135,
            "symbol": "AAPL",
            "name": "Apple Inc",
            "disExchangeCode": "NASDAQ",
            "close": "273.10",
            "changeRatio": "0.0082",
            "marketValue": "5023339351940",
            "volume": "52710000",
        },
        "values": {"wlas.screener.rule.price": "273.10"},
    },
    {
        "newly": False,
        "ticker": {
            "tickerId": 916040668,
            "symbol": "BRK B",
            "name": "Berkshire Hathaway Inc",
            "disExchangeCode": "NYSE",
            "close": "500.00",
            "changeRatio": "-0.0040",
            "marketValue": "1080000000000",
            "volume": "4100000",
        },
        "values": {"wlas.screener.rule.price": "500.00"},
    },
]

BUCKETS = [
    {"value": 0, "count": 6},
    {"value": 1000000000, "count": 4},
    {"value": 10000000000, "count": 2},
]

def _series(points, close, day_step=1, first_day=0):
    """Daily rows ending today, as guest history packs them."""
    now = datetime.datetime.now(datetime.timezone.utc).replace(
        hour=20, minute=0, second=0, microsecond=0
    )
    rows = []
    for index in range(points):
        stamp = now - datetime.timedelta(days=first_day + (points - 1 - index) * day_step)
        price = close + (index % 5) - 2
        rows.append(
            ",".join(
                [
                    str(int(stamp.timestamp())),
                    f"{price:.2f}",
                    f"{price + 0.5:.2f}",
                    f"{price + 1.0:.2f}",
                    f"{price - 1.0:.2f}",
                    f"{price - 0.25:.2f}",
                    "1000000",
                    f"{price:.4f}",
                ]
            )
        )
    return rows


def history_data(ticker, interval):
    """A different series per listing and interval, so a switch is visible."""
    if ticker == DUAL_FIRST and interval == "d1":
        return _series(40, 100.0)
    if ticker == DUAL_FIRST and interval == "w1":
        return _series(20, 100.0, day_step=7)
    if ticker == DUAL_SECOND and interval == "d1":
        return _series(26, 400.0)
    if ticker == DUAL_SECOND and interval == "w1":
        return _series(13, 400.0, day_step=7)
    return None


def dividend_row(ticker, symbol, name, ex_date, amount, pay_date, exchange="NASDAQ"):
    block = ticker_block(ticker, symbol, name, exchange)
    return {
        "quoteId": ticker,
        "dividendId": f"d{ticker}-{ex_date}",
        "exDate": ex_date,
        "payDate": pay_date,
        "dividendAmount": amount,
        "planDesc": f"Dividend USD {amount}",
        "status": 1,
        "eventActionType": 1,
        "ticker": block,
    }


DIVIDEND_ROWS = [
    dividend_row(913_256_015, "GE", "GE Aerospace", "2026-12-28", "0.47", "2027-01-25", "NYSE"),
    dividend_row(913_256_135, "MU", "Micron Technology", "2026-12-28", "0.15", "2027-01-13"),
    dividend_row(913_253_418, "SATA", "SATA Holdings", "2026-12-28", "0.0502", "2026-12-29"),
]
DIVIDEND_EXTRA = dividend_row(
    913_256_137, "XEL", "Xcel Energy", "2026-12-28", "0.5925", "2027-01-20"
)


def split_row(ticker, symbol, ex_date, new, old, plan):
    return {
        "quoteId": ticker,
        "exDate": ex_date,
        "ratioNew": new,
        "ratioOld": old,
        "planDesc": plan,
        "status": 1,
        "eventActionType": 2,
        "ticker": ticker_block(ticker, symbol),
    }


def build_split_rows():
    base = datetime.date(2026, 12, 27)
    return [
        split_row(
            951017880,
            "ADBT",
            base.isoformat(),
            "1",
            "100",
            "1 for 100",
        ),
        split_row(
            913253440,
            "TRAW",
            (base + datetime.timedelta(days=1)).isoformat(),
            "1",
            "15",
            "1 for 15",
        ),
    ]


SPLIT_ROWS = build_split_rows()
SPLIT_EXTRA = split_row(
    950984836,
    "SRTM",
    (datetime.date(2026, 12, 27) + datetime.timedelta(days=3)).isoformat(),
    "1",
    "20",
    "1 for 20",
)
SPLIT_ROWS_NO_RATIO = [split_row(950978746, "NIVF", "2026-12-27", "", "", "")]

RANKING = {
    "rise": [
        {
            "ticker": {
                "tickerId": 913254241,
                "symbol": "SGLY",
                "name": "Compower Ltd",
                "disExchangeCode": "NASDAQ",
            },
            "values": {
                "tradeTime": "2026-12-24T21:59:57.233+0000",
                "preClose": "1.870",
                "close": "4.240",
                "changeRatio": "1.2674",
                "volume": "33393468",
            },
        }
    ],
    "fall": [
        {
            "ticker": {
                "tickerId": 925402203,
                "symbol": "RETO",
                "name": "Reto Eco Solutions Inc",
                "disExchangeCode": "NASDAQ",
            },
            "values": {
                "tradeTime": "2026-12-24T21:59:59.130+0000",
                "preClose": "5.000",
                "close": "0.3098",
                "changeRatio": "-0.9380",
                "volume": "85740319",
            },
        }
    ],
}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def _send(self, status, body):
        payload = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def _ranking(self, path):
        side = path.rsplit("/", 1)[-1]
        mode = MODE["name"]
        # One slow side, so a check can switch away while it is in flight.
        if mode == "slow_rise" and side == "rise":
            time.sleep(1.5)
            mode = "ok"
        if mode == "error":
            self._send(500, {"message": "ranking unavailable"})
        elif mode == "empty":
            self._send(200, {"latestUpdateTime": 1798164600471, "data": []})
        else:
            self._send(
                200,
                {
                    "rankType": "1d",
                    "direction": -1 if side == "rise" else 1,
                    "latestUpdateTime": 1798164600471,
                    "data": RANKING.get(side, []),
                },
            )

    def _history(self, query):
        ticker = int((query.get("tickerIds") or ["0"])[0])
        interval = (query.get("type") or ["d1"])[0]
        # A held listing keeps its answer in flight until the check releases
        # it, so the app really is asked to handle a late response.
        stale = ticker == DUAL_FIRST and interval == "d1" and self._hold_stale("history")
        gate = HELD.get(ticker)
        if gate is not None:
            gate.wait(timeout=30)
        HISTORY_REQUESTS.append([ticker, interval])
        # Same candle timestamps as the new answer, with a different price.
        data = _series(40, 900.0) if stale else history_data(ticker, interval)
        if data is None:
            self._send(200, [])
            return
        self._reply(
            "history", stale,
            [{"tickerId": ticker, "timeZone": "America/New_York", "hasMore": 0, "data": data}],
        )

    def _hold_stale(self, kind):
        gate, state = STALE_REPLIES[kind]
        if not state["armed"]:
            return False
        state.update(armed=False, started=True)
        gate.wait(timeout=30)
        return True

    def _reply(self, kind, stale, body):
        try:
            self._send(200, body)
        except (BrokenPipeError, ConnectionResetError):
            if not stale:
                raise
        finally:
            if stale:
                STALE_REPLIES[kind][1]["finished"] = True

    def _quotes(self, query):
        QUOTE_GATE.wait(timeout=30)
        joined = (query.get("ids") or [""])[0]
        ids = [value for value in joined.split(",") if value]
        QUOTE_BATCHES.append(ids)
        rows = []
        for index, value in enumerate(ids):
            ticker = int(value)
            rows.append(
                {
                    "tickerId": ticker,
                    "disExchangeCode": "NYSE" if ticker == DUAL_SECOND else "NASDAQ",
                    "currencyCode": "USD",
                    "close": f"{10 + (ticker % 90)}.50",
                    "preClose": f"{10 + (ticker % 90)}.00",
                    "change": "0.50",
                    "changeRatio": "0.0050",
                    "volume": "1000000",
                    "tradeTime": 1798164600000 + index,
                }
            )
        self._send(200, rows)

    def _search(self, query):
        keyword = (query.get("keyword") or [""])[0].strip().upper()
        if not keyword:
            self._send(200, {"hasMore": False})
            return
        symbol = keyword.replace(".", " ").replace("-", " ")
        self._send(
            200,
            {"data": [ticker_block(ticker_id(symbol), symbol)], "hasMore": False},
        )

    def do_GET(self):
        url = urlparse(self.path)
        path = url.path
        if path.startswith("/__mode/"):
            MODE["name"] = path.rsplit("/", 1)[-1] or "ok"
            self._send(200, {"mode": MODE["name"]})
            return
        if path == "/__hold" or path.startswith("/__hold/"):
            # /__hold/<ticker> holds that listing's history; /__hold holds
            # every listing. Nothing is answered until /__release.
            parts = [part for part in path.split("/") if part]
            gate = threading.Event()
            gates = [int(parts[1])] if len(parts) > 1 else None
            if gates is None:
                for ticker in (DUAL_FIRST, DUAL_SECOND):
                    HELD[ticker] = gate
            else:
                for ticker in gates:
                    HELD[ticker] = gate
            self._send(200, {"held": list(HELD)})
            return
        if path.startswith("/__stale-"):
            kind, action = path.removeprefix("/__stale-").split("/", 1)
            gate, state = STALE_REPLIES[kind]
            if action == "arm":
                gate.clear()
                state.update(armed=True, started=False, finished=False)
            elif action == "release":
                gate.set()
            self._send(200, state)
            return
        if path == "/__holdquotes":
            QUOTE_GATE.clear()
            self._send(200, {"quotes": "held"})
            return
        if path == "/__release":
            for gate in set(HELD.values()):
                gate.set()
            QUOTE_GATE.set()
            released = list(HELD)
            HELD.clear()
            self._send(200, {"released": released})
            return
        if path == "/__history/":
            self._send(200, HISTORY_REQUESTS)
            HISTORY_REQUESTS.clear()
            return
        if path == "/__quotes/":
            # Batches the quote route saw, and the check that reads them
            # owns the reset so one run cannot inherit another's.
            self._send(200, QUOTE_BATCHES)
            QUOTE_BATCHES.clear()
            return
        # The ranking, search, quotes, and history are GETs; the screener
        # routes are POSTs.
        if "/ranking/v9/" in path:
            self._ranking(path)
            return
        if path.endswith("/pc/tickers"):
            self._search(parse_qs(url.query))
            return
        if path.endswith("/quote/realtime"):
            self._quotes(parse_qs(url.query))
            return
        if path.endswith("/charts/query"):
            self._history(parse_qs(url.query))
            return
        self._send(404, {"message": "not found"})

    def _earnings(self, payload):
        mode = MODE["name"]
        start = payload.get("startDate") or "2026-12-27"
        ticker_ids = payload.get("tickerIds")
        page = int(payload.get("pageIndex") or 1)
        if ticker_ids:
            # The watchlist route, filtered by ticker id.
            if mode == "slow_watch":
                time.sleep(1.5)
            # The date follows the ticker, so two venues of one symbol can be
            # told apart by the marker they produce.
            rows = [
                earnings_row(tid, f"FIX{tid % 1000}", day(start, 12 + tid % 7), 2027, 1)
                for tid in ticker_ids
            ]
            self._send(200, rows)
            return
        # The U.S.-wide route: no ticker ids, newest date first, paged.
        wide = {
            "ok": [
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, 1),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, 2),
                ],
                [earnings_row(ticker_id("BRK B"), "BRK B", day(start, 3), 2026, 4)],
            ],
            "us_full": [
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, 1),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, 2),
                ],
                [
                    earnings_row(ticker_id("NVDA"), "NVDA", day(start, 3), 2027, 4),
                    earnings_row(ticker_id("AMD"), "AMD", day(start, 4), 2026, 4),
                ],
            ],
            # A page the provider fills with rows that carry no listing.
            "us_unreadable": [
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, 1),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, 2),
                ],
                [
                    {"startDate": day(start, 3), "year": 2027, "quarter": 3},
                    {"startDate": day(start, 4), "year": 2027, "quarter": 4},
                ],
            ],
            # One row cannot be attributed while the rest can.
            "us_skipped": [
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, 1),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, 2),
                    {"startDate": day(start, 3), "year": 2027, "quarter": 3},
                ]
            ],
            # A provider window: the date is an estimate, not one confirmed day.
            "us_range": [
                [
                    earnings_row(
                        ticker_id("AAPL"),
                        "AAPL",
                        day(start, 1),
                        2027,
                        1,
                        end_date=day(start, 3),
                    )
                ]
            ],
            # Every page repeats the first one, as a clamped offset would.
            "us_dup": [
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, 1),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, 2),
                ],
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, 1),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, 2),
                ],
            ],
        }
        # A wider window carries one extra listing, so a check can tell which
        # window an answer belongs to.
        span = (
            datetime.date.fromisoformat(payload.get("endDate") or start)
            - datetime.date.fromisoformat(start)
        ).days
        if mode in ("ok", "slow_wide") and span >= 14:
            wide["ok"][0].append(
                earnings_row(ticker_id("AMD"), "AMD", day(start, 4), 2026, 4)
            )
        if mode == "slow_wide" and page == 1:
            time.sleep(2.5)
        if mode == "us_error":
            self._send(500, {"message": "earnings calendar unavailable"})
            return
        # Page one is served, later pages fail: a partial read.
        if mode == "us_partial" and page > 1:
            self._send(500, {"message": "page 2 unavailable"})
            return
        pages = wide.get(mode, wide["ok"])
        if mode == "us_capped":
            # A full page on every request, so the client's page cap decides.
            self._send(
                200,
                [
                    earnings_row(ticker_id("AAPL"), "AAPL", day(start, 1), 2027, page),
                    earnings_row(ticker_id("MSFT"), "MSFT", day(start, 2), 2027, page),
                ],
            )
            return
        rows = pages[page - 1] if page <= len(pages) else []
        self._send(200, rows)

    def _dividend_page(self, mode, start, page):
        # A single day is a large stream: the page after the listed ones is
        # empty, so the read ends there. Parity gives a different count for
        # consecutive days, which a check can use to tell windows apart.
        rows = list(DIVIDEND_ROWS)
        day_number = datetime.date.fromisoformat(start).day
        if day_number % 2 == 0:
            rows = rows + [DIVIDEND_EXTRA]
        if mode == "div_dup":
            pages = [rows, rows]
        elif mode == "div_skipped":
            pages = [rows + [{"quoteId": 913_256_135, "exDate": start, "dividendAmount": "0.5"}]]
        elif mode == "div_unreadable":
            # A whole page of rows that name no listing. The read must keep
            # page one, count these rows, and not call that the feed's end.
            pages = [
                rows,
                [{"quoteId": 913_256_135, "exDate": start, "dividendAmount": "0.5"}] * 2,
            ]
        else:
            pages = [rows]
        if mode == "div_empty":
            return []
        return pages[page - 1] if page <= len(pages) else []

    def _actions(self, payload):
        mode = MODE["name"]
        if mode == "slow_watch":
            time.sleep(1.5)
        start = payload.get("startDate") or "2027-01-04"
        action_type = int(payload.get("eventActionType") or 1)
        if action_type == 2 and mode == "split_error":
            self._send(500, {"message": "split calendar unavailable"})
            return
        if not payload.get("tickerIds") and action_type == 1:
            page = int(payload.get("pageIndex") or 1)
            if mode == "div_slow" and page == 1:
                time.sleep(2.0)
            if mode == "div_error":
                self._send(500, {"message": "dividend calendar unavailable"})
                return
            if mode == "div_partial" and page > 1:
                self._send(500, {"message": "dividend page 2 unavailable"})
                return
            self._send(200, self._dividend_page(mode, start, page))
            return
        if not payload.get("tickerIds") and action_type == 2:
            # The U.S.-wide split route, paged like the earnings calendar.
            span = (
                datetime.date.fromisoformat(payload.get("endDate") or start)
                - datetime.date.fromisoformat(start)
            ).days
            page = int(payload.get("pageIndex") or 1)
            if mode == "split_slow" and page == 1:
                time.sleep(2.0)
            if mode == "split_us_error":
                self._send(500, {"message": "split calendar unavailable"})
                return
            if mode == "split_partial" and page > 1:
                self._send(500, {"message": "split page 2 unavailable"})
                return
            if mode == "split_dup":
                pages = [SPLIT_ROWS, SPLIT_ROWS]
            elif mode == "split_no_ratio":
                pages = [SPLIT_ROWS_NO_RATIO]
            else:
                pages = [SPLIT_ROWS]
                if span >= 14:
                    pages[0] = SPLIT_ROWS + [SPLIT_EXTRA]
            rows = pages[page - 1] if page <= len(pages) else []
            self._send(200, rows)
            return
        tickers = payload.get("tickerIds") or []
        stale = action_type == 1 and tickers == [DUAL_FIRST] and self._hold_stale("markers")
        rows = []
        for tid in tickers:
            if action_type == 1:
                rows.append(
                    {
                        "quoteId": tid,
                        "dividendId": f"d{tid}",
                        "publishDate": day(start, 1),
                        "exDate": day(start, 20),
                        "payDate": day(start, 34),
                        "dividendAmount": "99.25" if stale else "0.25",
                        "planDesc": "Dividend USD 0.25",
                        "status": 1,
                        "eventActionType": 1,
                        "ticker": ticker_block(tid, f"FIX{tid % 1000}"),
                    }
                )
            else:
                rows.append(
                    {
                        "quoteId": tid,
                        "exDate": day(start, 25),
                        "ratioNew": "2",
                        "ratioOld": "1",
                        "planDesc": "2 for 1",
                        "status": 1,
                        "eventActionType": 2,
                        "ticker": ticker_block(tid, f"FIX{tid % 1000}"),
                    }
                )
        self._reply("markers", stale, rows)

    def do_POST(self):
        path = urlparse(self.path).path
        length = int(self.headers.get("content-length") or 0)
        body = self.rfile.read(length) if length else b""
        payload = json.loads(body or b"{}")
        mode = MODE["name"]

        if path.endswith("/market/financial/earnings"):
            self._earnings(payload)
            return

        if path.endswith("/market/financial/dividend-split"):
            self._actions(payload)
            return

        if path.endswith("/ng/query"):
            if mode in ("dual", "dual_slow"):
                # Only the two listings of the one ticker, so a row index
                # names a venue no matter how the app orders the table.
                self._send(200, {"total": len(DUAL_ROWS), "items": DUAL_ROWS})
                return
            if mode == "slow":
                time.sleep(1.5)
                self._send(200, {"total": len(ROWS), "items": ROWS})
            elif mode == "error":
                self._send(500, {"message": "screener unavailable"})
            elif mode == "empty":
                self._send(200, {"total": 0, "items": []})
            else:
                self._send(200, {"total": len(ROWS), "items": ROWS})
            return

        if path.endswith("/ng/count"):
            total = 0 if mode == "empty" else len(ROWS)
            self._send(200, {"total": total})
            return

        if path.endswith("/ng/intervalDistrQuery"):
            if mode == "distr_error":
                self._send(500, {"message": "histogram unavailable"})
            else:
                self._send(200, BUCKETS)
            return

        self._send(404, {"message": "not found"})


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, default=8773)
    args = parser.parse_args()
    ThreadingHTTPServer(("127.0.0.1", args.port), Handler).serve_forever()


if __name__ == "__main__":
    main()
