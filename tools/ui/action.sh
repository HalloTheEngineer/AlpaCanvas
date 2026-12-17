#!/usr/bin/env bash
# Activate one developer action. Usage: tools/ui/action.sh <action> [string]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

action="${1:?usage: action.sh <action> [string]}"
if [ "$#" -ge 2 ]; then
  params="[<'$2'>]"
else
  params="[]"
fi
gdbus call --session \
  --dest "$UI_ACTION_DEST" \
  --object-path "$UI_ACTION_PATH" \
  --method org.gtk.Actions.Activate \
  "$action" "$params" "{}" >/dev/null
