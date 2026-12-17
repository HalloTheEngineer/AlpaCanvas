#!/usr/bin/env bash
# End-to-end GUI smoke test: news native reader, WebKit fallback, and fonts.
# Usage: tools/ui/smoke.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

export UI_NEWS_SOURCES=local
"$here/start.sh" --reset
trap '"$here/stop.sh"' EXIT

"$here/action.sh" dev-open-news
"$here/wait.sh" 's["news"]["present"]' 20
"$here/wait.sh" 'any("Local article" in row["headline"] for row in s["news"]["rows"])' 30

"$here/action.sh" dev-news-filter "Local"
"$here/action.sh" dev-select-news "Local article renders natively"
"$here/wait.sh" 's["news"]["reader"]["mode"] == "native"' 20

"$here/action.sh" dev-select-news "Fallback page uses the browser"
"$here/wait.sh" 's["news"]["reader"]["mode"] == "webview"' 20

"$here/action.sh" dev-set-font ibmplexsans
"$here/action.sh" dev-set-numeric-font geistmono
"$here/wait.sh" 's["font"] == "ibmplexsans" and s["numeric_font"] == "geistmono"' 5

grep -q 'font = "ibmplexsans"' "$UI_CONFIG/alpa/ui.toml"
grep -q 'numeric_font = "geistmono"' "$UI_CONFIG/alpa/ui.toml"

echo "UI smoke test passed."
