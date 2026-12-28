#!/usr/bin/env python3
"""OpenAI-compatible language-model stub for the offline UI research smoke.

Returns one deterministic thesis that cites the evidence IDs produced by the
mock Finnhub server, so the real cloud research path (HTTP client, tool loop,
thesis parsing, citation checks, scoring) runs end to end without a network.
"""

import argparse
import json
import re
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse

THESIS = {
    "summary": (
        "Mock public data shows a balanced setup [finnhub:profile] with analyst "
        "support [finnhub:recommendation:2026-12-01] and steady earnings beats "
        "[finnhub:earnings:2026-09-30:0]."
    ),
    "bull_case": (
        "Analyst coverage stays constructive [finnhub:recommendation:2026-12-01] "
        "and recent prints cleared estimates [finnhub:earnings:2026-09-30:0]."
    ),
    "bear_case": (
        "A 25x trailing multiple leaves little room for error "
        "[finnhub:profile] if growth slows."
    ),
    "catalysts": ["Next earnings report [finnhub:earnings:2026-09-30:0]"],
    "risks": ["Execution risk on the next print [finnhub:profile]"],
    "evidence_ids": [
        "finnhub:profile",
        "finnhub:recommendation:2026-12-01",
        "finnhub:earnings:2026-09-30:0",
    ],
    "signals": [
        {
            "pillar": "llm_event",
            "score_raw": 0.8,
            "confidence": 0.7,
            "horizon_trading_days": 63,
            "event_flags": ["earnings_beat"],
            "evidence": ["finnhub:earnings:2026-09-30:0"],
        },
        {
            "pillar": "llm_moat",
            "score_raw": 0.4,
            "confidence": 0.6,
            "evidence": ["finnhub:profile"],
        },
    ],
}


DEBATE = {
    "verdict": "mixed",
    "bull_points": ["Analyst coverage is constructive and earnings have beaten estimates."],
    "bear_points": ["The valuation multiple leaves limited room if growth slows."],
    "unsupported_claims": [],
    "missing_evidence": ["Segment-level demand and forward guidance"],
    "weakest_assumption": "The valuation multiple is sustained by growth.",
    "invalidation": "The next print shows weakening earnings despite the elevated multiple.",
    "confidence": 0.72,
}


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
        path = urlparse(self.path).path.rstrip("/")
        if path.endswith("/models"):
            self.send_json(
                {
                    "object": "list",
                    "data": [
                        {
                            "id": "mock-research",
                            "object": "model",
                            "owned_by": "offline-smoke",
                        }
                    ],
                }
            )
        elif path.endswith("/health"):
            self.send_json({"ok": True})
        else:
            self.send_json({"error": "not found"}, status=404)

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length)
        path = urlparse(self.path).path.rstrip("/")
        try:
            prompt = body.decode("utf-8", "replace").lower()
        except Exception:
            prompt = ""
        if not path.endswith("/chat/completions"):
            self.send_json({"error": "not found"}, status=404)
            return
        # The watchlist summary asks for one dated sentence per news item.
        if "items:" in prompt:
            dates = sorted(set(re.findall(r"\d{4}-\d{2}-\d{2}", prompt)), reverse=True)
            content = "\n".join(
                f"{date}: Compressed item {index + 1}." for index, date in enumerate(dates)
            )
            self.send_json(
                {
                    "id": "mock-completion",
                    "object": "chat.completion",
                    "created": 0,
                    "model": "mock-research",
                    "choices": [
                        {
                            "index": 0,
                            "message": {"role": "assistant", "content": content},
                            "finish_reason": "stop",
                        }
                    ],
                    "usage": {"prompt_tokens": 100, "completion_tokens": 40, "total_tokens": 140},
                }
            )
            return
        self.send_json(
            {
                "id": "mock-completion",
                "object": "chat.completion",
                "created": 0,
                "model": "mock-research",
                "choices": [
                    {
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": json.dumps(
                                DEBATE if "red-team reviewer" in prompt else THESIS
                            ),
                        },
                        "finish_reason": "stop",
                    }
                ],
                "usage": {
                    "prompt_tokens": 1200,
                    "completion_tokens": 260,
                    "total_tokens": 1460,
                },
            }
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, default=8772)
    args = parser.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    server.serve_forever()


if __name__ == "__main__":
    main()
