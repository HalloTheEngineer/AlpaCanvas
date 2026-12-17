#!/usr/bin/env bash
# Print the dev-status JSON snapshot. Usage: tools/ui/status.sh [file]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

file="${1:-$UI_RUN_DIR/status.json}"
mkdir -p "$(dirname "$file")"
"$here/action.sh" dev-status "$file"
cat "$file"
