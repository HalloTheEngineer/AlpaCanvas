#!/usr/bin/env python3
"""Deterministic Finnhub stub for the offline UI research smoke.

Serves the endpoints the research market provider calls, with values chosen so
the deterministic scorer produces the same rating and target as the former
offline fixture (price 100, Buy +40, 365-day target 112.00).
"""

import argparse
import json
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

EARNINGS = [
    {"period": "2025-12-31", "surprisePercent": 3.0},
    {"period": "2026-03-31", "surprisePercent": -1.0},
    {"period": "2026-06-30", "surprisePercent": 2.0},
    {"period": "2026-09-30", "surprisePercent": 4.0},
]


def payload(route, symbol):
    if route == "stock/profile2":
        return {
            "name": f"{symbol} Research Corp",
            "ticker": symbol,
            "exchange": "NASDAQ NMS - GLOBAL MARKET",
            "finnhubIndustry": "Technology",
            "country": "US",
            "currency": "USD",
            "weburl": "https://example.test/research",
        }
    if route == "stock/metric":
        return {
            "metric": {
                "peTTM": 25.0,
                "netProfitMarginTTM": 18.0,
                "marketCapitalization": 100000.0,
            }
        }
    if route == "quote":
        return {"c": 100.0, "h": 101.0, "l": 99.0, "o": 100.0, "pc": 99.0, "t": 1798146000}
    if route == "stock/recommendation":
        return [
            {
                "symbol": symbol,
                "period": "2026-12-01",
                "strongBuy": 8,
                "buy": 2,
                "hold": 1,
                "sell": 1,
                "strongSell": 0,
            }
        ]
    if route == "stock/earnings":
        return [dict(row, symbol=symbol) for row in EARNINGS]
    if route == "company-news":
        return [
            {
                "category": "company",
                "datetime": int(time.time()) - 3600,
                "headline": f"{symbol} announces a mock product update",
                "id": 1,
                "image": "",
                "related": symbol,
                "source": "Mock Wire",
                "summary": "Deterministic mock headline used by the offline UI test.",
                "url": "https://example.test/news/1",
            }
        ]
    if route == "stock/insider-transactions":
        return {
            "data": [
                {
                    "name": "Test Insider",
                    "share": 1000,
                    "change": -100,
                    "filingDate": "2026-12-01",
                    "transactionDate": "2026-11-28",
                    "transactionCode": "S",
                    "transactionPrice": 100.0,
                    "symbol": symbol,
                    "source": "Mock",
                    "isDerivative": False,
                }
            ]
        }
    return None


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send_json(self, body, status=200):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urlparse(self.path)
        if url.path.rstrip("/") == "/health":
            self.send_json({"ok": True})
            return
        symbol = (parse_qs(url.query).get("symbol") or ["AAPL"])[0].upper()
        route = url.path.removeprefix("/api/v1/").strip("/")
        body = payload(route, symbol)
        if body is None:
            self.send_json({"error": "not found"}, status=404)
        else:
            self.send_json(body)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, default=8771)
    args = parser.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    server.serve_forever()


if __name__ == "__main__":
    main()
