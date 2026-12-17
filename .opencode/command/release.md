---
description: Bump and verify the next AlpaCanvas release
---

Follow the `alpacanvas-release` skill. Start with
`scripts/bump-version.sh $ARGUMENTS`, fill in the generated CHANGELOG and
release-notes TODOs, refresh screenshots if the UI changed, then run
`scripts/check.sh` and `tools/ui/smoke.sh`. Stop before tagging and show me
the diff.
