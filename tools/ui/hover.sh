#!/usr/bin/env bash
# Move the pointer without clicking, to capture a hover state.
# Usage: tools/ui/hover.sh x y [settle-ms]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x="${1:?usage: hover.sh x y [settle-ms]}"
y="${2:?usage: hover.sh x y [settle-ms]}"
settle="${3:-350}"

python3 - "$DISPLAY" "$x" "$y" "$settle" <<'PY'
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, x, y, settle = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
d = display.Display(screen)
xtest.fake_input(d, X.MotionNotify, x=x, y=y)
d.sync()
# Leave the event loop a moment to run the enter/motion handlers so :hover
# styles are painted before the caller takes its screenshot.
time.sleep(settle / 1000.0)
PY
