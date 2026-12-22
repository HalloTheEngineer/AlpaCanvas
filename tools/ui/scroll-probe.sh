#!/usr/bin/env bash
# Scroll a burst and snapshot state before the trailing commit. An optional
# "click" injects a primary click immediately after the burst instead.
# Usage: tools/ui/scroll-probe.sh x y up|down count status-file [click]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x="${1:?usage: scroll-probe.sh x y up|down count status-file [click]}"
y="${2:?usage: scroll-probe.sh x y up|down count status-file [click]}"
direction="${3:?usage: scroll-probe.sh x y up|down count status-file [click]}"
count="${4:-1}"
status_file="${5:?usage: scroll-probe.sh x y up|down count status-file [click]}"
then_click="${6:-}"
case "$direction" in
  down) button=5 ;;
  up) button=4 ;;
  *) echo "direction must be up or down" >&2; exit 2 ;;
esac
case "$then_click" in
  ""|click) ;;
  *) echo "final argument must be click when provided" >&2; exit 2 ;;
esac

python3 - "$DISPLAY" "$x" "$y" "$button" "$count" "$status_file" "$then_click"   "$UI_ACTION_DEST" "$UI_ACTION_PATH" <<'PY'
import subprocess
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, x, y, button, count, status_file, then_click, dest, path = sys.argv[1:]
d = display.Display(screen)
xtest.fake_input(d, X.MotionNotify, x=int(x), y=int(y))
d.sync()
time.sleep(0.15)
for _ in range(int(count)):
    xtest.fake_input(d, X.ButtonPress, int(button))
    d.sync()
    time.sleep(0.02)
    xtest.fake_input(d, X.ButtonRelease, int(button))
    d.sync()
    time.sleep(0.04)
if then_click == "click":
    time.sleep(0.02)
    xtest.fake_input(d, X.ButtonPress, 1)
    d.sync()
    time.sleep(0.02)
    xtest.fake_input(d, X.ButtonRelease, 1)
    d.sync()
subprocess.run(
    [
        "gdbus", "call", "--session",
        "--dest", dest,
        "--object-path", path,
        "--method", "org.gtk.Actions.Activate",
        "dev-status", f"[<'{status_file}'>]", "{}",
    ],
    check=True,
    stdout=subprocess.DEVNULL,
)
PY
