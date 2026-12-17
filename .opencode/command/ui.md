---
description: Run the AlpaCanvas GUI and capture the requested view
---

Use the checked-in UI harness, not manual Xvfb setup. Build with
`cargo build -p alpa`, then run `tools/ui/start.sh --reset`.

Open the requested view with the matching developer action (`$ARGUMENTS`, for
example `news`, `heatmap`, or `settings`), wait for `tools/ui/status.sh` to
show it, and capture a screenshot with `tools/ui/shot.sh`. Keep the harness
running only while you inspect it, then run `tools/ui/stop.sh`.
