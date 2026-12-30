#!/usr/bin/env bash
# Offline checks for the watchlist summary button and its text block.
#
# Alpaca, Finnhub, and the model are the checked-in stubs, so the whole path —
# bars, quotes, fundamentals, analyst counts, calendar, news compression, and
# the formatter — runs with no network.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

ALPACA_PORT="${ALPACA_MOCK_PORT:-8765}"
FINNHUB_PORT="${FINNHUB_MOCK_PORT:-8771}"
LLM_PORT="${LLM_MOCK_PORT:-8772}"

pids=()
cleanup() {
  code=$?
  "$here/stop.sh" >/dev/null 2>&1 || true
  for pid in "${pids[@]:-}"; do
    [ -n "$pid" ] && kill "$pid" >/dev/null 2>&1 || true
  done
  if [ "$code" -ne 0 ]; then
    echo "--- status ---" >&2
    "$here/status.sh" >&2 || true
  fi
  exit "$code"
}
trap cleanup EXIT

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"

# Seed the FRED cache so the summary's macro snapshot runs offline and
# deterministically like the Alpaca, Finnhub, and model stubs.
mkdir -p "$UI_CACHE/alpacanvas/fred"
python3 - "$UI_CACHE/alpacanvas/fred" <<'PY'
import datetime
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
today = datetime.date.today()
latest = (today - datetime.timedelta(days=1)).isoformat()
prior = (today - datetime.timedelta(days=400)).isoformat()
series = {
    "DGS10": 4.25,
    "T10YIE": 2.30,
    "BAA10Y": 1.55,
    "CPIAUCSL": 320.0,
    "A191RL1Q225SBEA": 2.4,
    "UNRATE": 4.2,
    "VIXCLS": 15.43,
    "DCOILWTICO": 68.50,
    "DEXUSEU": 1.17,
}
for series_id, value in series.items():
    (root / f"{series_id}.csv").write_text(
        f"observation_date,{series_id}\n{prior},{value * 0.98:.4f}\n{latest},{value}\n"
    )
PY

# Seed the SEC cache with minimal balance sheets so the filings read is offline
# too, and ETFs and equities both resolve without a network call.
mkdir -p "$UI_CACHE/alpacanvas/sec"
python3 - "$UI_CACHE/alpacanvas/sec" <<'PY'
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
symbols = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"]
tickers = {}
for cik, symbol in enumerate(symbols, start=1):
    tickers[str(cik - 1)] = {"cik_str": cik, "ticker": symbol, "title": symbol}
    facts = {
        "cik": cik,
        "entityName": symbol,
        "facts": {
            "us-gaap": {
                "CashAndCashEquivalentsAtCarryingValue": {
                    "units": {
                        "USD": [
                            {
                                "end": "2025-09-27",
                                "val": 65_200_000_000,
                                "form": "10-Q",
                                "filed": "2025-10-31",
                            }
                        ]
                    }
                },
                "LongTermDebtNoncurrent": {
                    "units": {
                        "USD": [
                            {
                                "end": "2025-09-27",
                                "val": 111_100_000_000,
                                "form": "10-Q",
                                "filed": "2025-10-31",
                            }
                        ]
                    }
                },
            }
        },
    }
    (root / f"companyfacts-{cik:010d}.json").write_text(json.dumps(facts))
(root / "company_tickers.json").write_text(json.dumps(tickers))
PY

python3 "$here/../../tools/mock_finnhub.py" --port "$FINNHUB_PORT" \
  >"$UI_RUN_DIR/mock-finnhub.log" 2>&1 &
pids+=($!)
python3 "$here/../../tools/mock_llm.py" --port "$LLM_PORT" \
  >"$UI_RUN_DIR/mock-llm.log" 2>&1 &
pids+=($!)

export FINNHUB_API_KEY="mockfinnhubkey"
export FINNHUB_BASE_URL="http://127.0.0.1:${FINNHUB_PORT}/api/v1"
export ALPA_LLM_BASE_URL="http://127.0.0.1:${LLM_PORT}/v1"
export ALPA_LLM_MODEL="mock-research"
export ALPA_LLM_API_KEY="mock-llm-key"

for _ in $(seq 1 40); do
  curl -fsS "http://127.0.0.1:${FINNHUB_PORT}/health" >/dev/null 2>&1 && break
  sleep 0.25
done

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25

"$here/action.sh" dev-copy-summary Main
"$here/wait.sh" 's["summary"]["lines"] > 20 and s["summary"]["loading"] is False' 60
"$here/status.sh" "$UI_RUN_DIR/summary.json" >/dev/null
python3 - "$UI_RUN_DIR/summary.json" <<'PY'
import json
import re
import sys

state = json.load(open(sys.argv[1]))["summary"]
text = state["text"]
assert state["error"] is None, state
assert text.startswith("[MARKET_SNAPSHOT]\n"), text[:80]
assert "[WATCHLIST_DATA]" in text, text[:200]
assert state["symbols"] >= 3, state
assert state["missing"] >= 1, state

# The market snapshot names the session and every macro value with the day it
# was observed, because FRED lags.
assert re.search(r"as_of: \d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z \| session: (PRE|REG|AH|CLOSED) \| eur_usd: ", text), text
assert re.search(r"VIX: [\d.]+ \(\d{4}-\d{2}-\d{2}\)", text), text
assert re.search(r"US10Y: [\d.]+% \(\d{4}-\d{2}-\d{2}\)", text), text

# One section per symbol, in the order the list holds them.
sections = re.findall(r"^### (\S+)$", text, re.M)
assert sections[:3] == ["SPY", "QQQ", "AAPL"], sections

# Every field the sources cannot supply is the literal, and no invented zero
# stands in for a missing forward multiple.
assert "ev_sales_fwd=N/A" in text and "pe_fwd=N/A" in text, text
assert "guide: rev_q=N/A | rev_fy=N/A | capex_fy=N/A" in text, text
assert "bars=" in text, text
assert "pe_ttm=" in text and "ev_sales_ttm=" in text, text
# A multiple says what it is computed over.
assert re.search(r"pe_ttm=[\d.]+ \((TTM|FY|provider)[^)]*\)", text) or "pe_ttm=N/A" in text, text

# Dates are ISO, and a news bullet is one line with its date.
for line in text.splitlines():
    if line.startswith("- ") and ": " in line and re.match(r"^- \d{4}-\d{2}-\d{2}: ", line):
        body = line.split(": ", 1)[1]
        assert "\n" not in body, line
        assert len(body) <= 220, line
        break
else:
    raise AssertionError("no dated news bullet")

# The model compressed the bullets rather than the provider headline: the stub
# answers with "Compressed item N.", which can only come through the LLM path.
assert "Compressed item" in text, text

# Fundamentals and analyst coverage came from the stub's metric map.
assert "mcap=3.28T" in text, text
assert "recent=[" in text, text
assert "B/H/S=10/1/1 (2026-" in text or "B/H/S=10/1/1 (" in text, text
# Cash and debt are dated with the period they describe, from the filing itself.
assert re.search(r"cash=[\d.]+[BMT] \(\d{4}-\d{2}-\d{2}\)", text) or "cash=N/A" in text, text
assert re.search(r"debt=[\d.]+[BMT] \(\d{4}-\d{2}-\d{2}\)", text) or "debt=N/A" in text, text
# The preview says what it read and what it could not.
assert state["news_items"] >= 1, state
assert state["news_error"] is None, state
assert state["bars_stale"] is False, state
# An ETF has no filings to read, so it is not reported as an SEC failure.
assert state["sec_errors"] == 0, state
print("summary block passed:", len(text.splitlines()), "lines,", state["missing"], "N/A fields")
PY

echo "Watchlist summary check passed."
