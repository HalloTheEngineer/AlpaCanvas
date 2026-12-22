#!/usr/bin/env bash
# Poll dev-status until a Python expression over "s" is true.
# Usage: tools/ui/wait.sh 's["news"]["reader"]["mode"] == "native"' [seconds]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

expression="${1:?usage: wait.sh <python expression> [seconds]}"
timeout="${2:-15}"

python3 - "$here" "$expression" "$timeout" <<'PY'
import json
import os
import subprocess
import sys
import time

here, expression, timeout = sys.argv[1], sys.argv[2], float(sys.argv[3])
interval = float(os.environ.get("UI_WAIT_INTERVAL", "0.2"))
deadline = time.time() + timeout
last = None
while time.time() < deadline:
    result = subprocess.run([f"{here}/status.sh"], capture_output=True, text=True)
    try:
        status = json.loads(result.stdout)
    except json.JSONDecodeError:
        last = result.stdout or result.stderr
        time.sleep(interval)
        continue
    if eval(expression, {"s": status}):
        capture = os.environ.get("UI_WAIT_STATUS_FILE")
        if capture:
            with open(capture, "w") as stream:
                json.dump(status, stream)
        if os.environ.get("UI_WAIT_VERBOSE") == "1":
            print(json.dumps(status))
        else:
            print(f"ok: {expression}")
        sys.exit(0)
    last = status
    time.sleep(interval)
print(f"timed out waiting for: {expression}", file=sys.stderr)
print(last, file=sys.stderr)
sys.exit(1)
PY
