#!/usr/bin/env bash
# Scroll with the wheel. Usage: tools/ui/scroll.sh x y up|down [count]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x="${1:?usage: scroll.sh x y up|down [count]}"
y="${2:?usage: scroll.sh x y up|down [count]}"
direction="${3:?usage: scroll.sh x y up|down [count]}"
count="${4:-5}"
case "$direction" in
  down) button=5 ;;
  up) button=4 ;;
  *) echo "direction must be up or down" >&2; exit 2 ;;
esac

python3 - "$DISPLAY" "$x" "$y" "$button" "$count" <<'PY'
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, x, y, button, count = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
d = display.Display(screen)
xtest.fake_input(d, X.MotionNotify, x=x, y=y)
try:
    d.sync()
except Exception:
    pass
time.sleep(0.15)
for _ in range(count):
    xtest.fake_input(d, X.ButtonPress, button)
    try:
        d.sync()
    except Exception:
        pass
    time.sleep(0.02)
    xtest.fake_input(d, X.ButtonRelease, button)
    try:
        d.sync()
    except Exception:
        pass
    time.sleep(0.04)
PY
