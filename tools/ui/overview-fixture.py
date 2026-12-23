#!/usr/bin/env python3
"""Loopback-only Finnhub fixtures for the overview UI smoke test."""

import json
import sys
import time
from datetime import date, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

NAMES = {
    "AAPL": "Apple Inc.",
    "MSFT": "Microsoft Corporation",
    "NVDA": "NVIDIA Corporation",
    "AMD": "Advanced Micro Devices, Inc.",
    "SPY": "SPDR S&P 500 ETF Trust",
}


def future_entry(days, eps, revenue):
    day = date.today() + timedelta(days=days)
    return {
        "symbol": "AAPL",
        "date": day.isoformat(),
        "hour": "pm",
        "quarter": (day.month - 1) // 3 + 1,
        "year": day.year,
        "epsEstimate": eps,
        "epsActual": None,
        "revenueEstimate": revenue,
        "revenueActual": None,
    }


def reported_entries():
    today = date.today()
    year = today.year
    quarter = (today.month - 1) // 3 + 1
    rows = []
    for index in range(4):
        current = quarter - index
        current_year = year
        while current <= 0:
            current += 4
            current_year -= 1
        estimate = 1.42 + index * 0.17
        actual = estimate + (0.08 if index % 2 == 0 else -0.03)
        rows.append(
            {
                "symbol": "AAPL",
                "period": f"{current_year}-{((current - 1) * 3 + 1):02d}-01",
                "year": current_year,
                "quarter": current,
                "estimate": estimate,
                "actual": actual,
                "surprise": actual - estimate,
                "surprisePercent": (actual - estimate) / estimate * 100,
            }
        )
    return rows


def payload(route, symbol):
    if route == "stock/profile2":
        return {
            "name": NAMES.get(symbol, f"{symbol} Fixture Industries"),
            "ticker": symbol,
            "exchange": "NASDAQ",
            "finnhubIndustry": "Technology",
            "country": "US",
            "currency": "USD",
            "ipo": "1980-12-12",
            "phone": "+1 555 0100",
            "weburl": "https://example.com/company",
            "logo": "",
            "marketCapitalization": 4834420.76,
            "shareOutstanding": 14594.18,
            "floatingShare": 14352.36,
        }
    if route == "stock/metric":
        return {
            "metric": {
                "marketCapitalization": 4834420.76,
                "peTTM": 36.65,
                "pb": 54.2,
                "psTTM": 8.9,
                "pcfShareTTM": 30.1,
                "enterpriseValue": 4810000.0,
                "grossMarginTTM": 48.79,
                "operatingMarginTTM": 31.2,
                "netProfitMarginTTM": 25.4,
                "roeTTM": 148.2,
                "roaTTM": 28.1,
                "revenueGrowthTTMYoy": 8.4,
                "epsGrowthTTMYoy": 12.1,
                "revenueGrowth3Y": 7.2,
                "epsGrowth3Y": 10.4,
                "totalDebt/totalEquityQuarterly": 1.82,
                "currentRatioQuarterly": 0.94,
                "quickRatioQuarterly": 0.88,
                "netInterestCoverageTTM": 28.4,
                "dividendYieldIndicatedAnnual": 0.52,
                "dividendPerShareTTM": 1.04,
                "payoutRatioTTM": 15.2,
                "epsTTM": 6.08,
                "bookValuePerShareQuarterly": 4.12,
                "revenuePerShareTTM": 13.2,
                "freeCashFlowPerShareTTM": 6.1,
                "beta": 1.24,
                "52WeekHigh": 260.1,
                "52WeekLow": 169.2,
                "10DayAverageTradingVolume": 45.91,
                "3MonthAverageTradingVolume": 50.2,
                "52WeekPriceReturnDaily": 30.21,
                "ytdPriceReturnDaily": 18.4,
                "13WeekPriceReturnDaily": 6.2,
                "26WeekPriceReturnDaily": 12.8,
                "5DayPriceReturnDaily": -1.1,
            }
        }
    if route == "stock/recommendation":
        return [
            {
                "symbol": symbol,
                "period": date.today().replace(day=1).isoformat(),
                "strongBuy": 12,
                "buy": 21,
                "hold": 13,
                "sell": 3,
                "strongSell": 2,
            }
        ]
    if route == "stock/earnings":
        return reported_entries()
    if route == "calendar/earnings":
        return {
            "earningsCalendar": [
                future_entry(30, 2.96, 121000000000),
                future_entry(95, 3.12, 124000000000),
            ]
        }
    if route == "company-news":
        headlines = [
            ("Fixture product launch draws analyst attention", "Fixture Wire"),
            ("Fixture services growth offsets hardware seasonality", "Market Journal"),
            ("Fixture supply-chain update lifts outlook", "Tech Daily"),
            ("Fixture board announces capital-return update", "Investor Ledger"),
        ]
        return [
            {
                "category": "technology",
                "datetime": int(time.time()) - index * 7200,
                "headline": headline,
                "id": index + 1,
                "image": "",
                "related": symbol,
                "source": source,
                "summary": (
                    "Synthetic overview fixture summary with enough detail to verify "
                    "wrapping, spacing, and headline cards in the desktop layout."
                ),
                "url": f"https://example.com/alpa-fixture/{index + 1}",
            }
            for index, (headline, source) in enumerate(headlines)
        ]
    if route == "stock/insider-transactions":
        return {
            "data": [
                {
                    "name": "A. Fixture Investor",
                    "share": 12000,
                    "change": -2500,
                    "filingDate": "2026-12-18",
                    "transactionDate": "2026-12-16",
                    "transactionCode": "S",
                    "transactionPrice": 218.73,
                    "symbol": symbol,
                    "source": "Fixture filing",
                    "isDerivative": False,
                },
                {
                    "name": "B. Example Officer",
                    "share": 8000,
                    "change": 1200,
                    "filingDate": "2026-12-12",
                    "transactionDate": "2026-12-10",
                    "transactionCode": "A",
                    "transactionPrice": 209.25,
                    "symbol": symbol,
                    "source": "Fixture filing",
                    "isDerivative": False,
                },
            ]
        }
    if route == "stock/peers":
        return list(dict.fromkeys([symbol, "MSFT", "NVDA", "AMD", "GOOGL", "META", "AVGO"]))
    return None


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        parsed = urlsplit(self.path)
        if parsed.path == "/health":
            self.respond(200, {"ok": True})
            return
        if self.headers.get("X-Finnhub-Token") != "fixture-key":
            self.respond(401, {"error": "fixture token required"})
            return
        query = parse_qs(parsed.query)
        symbol = query.get("symbol", ["AAPL"])[0].upper()
        route = parsed.path.removeprefix("/api/v1/")
        body = payload(route, symbol)
        if body is None:
            self.respond(404, {"error": "unknown fixture route", "route": route})
            return
        self.respond(200, body)

    def respond(self, status, body):
        encoded = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(encoded)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(encoded)

    def log_message(self, message, *args):
        sys.stderr.write("%s - %s" % (self.address_string(), message % args) + chr(10))


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8770
    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    server.daemon_threads = True
    print(f"overview fixture ready on 127.0.0.1:{port}", flush=True)
    server.serve_forever()
