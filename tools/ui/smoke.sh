#!/usr/bin/env bash
# End-to-end GUI smoke test: news native reader, WebKit fallback, and fonts.
# Usage: tools/ui/smoke.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

export UI_NEWS_SOURCES=local
# WebKit's bubblewrap sandbox cannot start on some CI runners. The smoke test
# only loads local fixtures, so disabling it keeps the run deterministic.
export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1

finish() {
  code=$?
  if [ "$code" -ne 0 ]; then
    echo "--- status ---" >&2
    "$here/status.sh" >&2 || true
    for log in app mock feed; do
      echo "--- $log.log ---" >&2
      tail -40 "$UI_RUN_DIR/$log.log" >&2 || true
    done
  fi
  "$here/stop.sh"
  exit "$code"
}
trap finish EXIT

"$here/start.sh" --reset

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
