#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
limit="${1:-800}"
allowlist="$root/scripts/file-size-allowlist.txt"
failed=0
declare -A allowed=()

if [[ -f "$allowlist" ]]; then
    while IFS= read -r path; do
        [[ -z "$path" || "$path" == \#* ]] && continue
        allowed["$path"]=1
    done < "$allowlist"
fi

while IFS= read -r file; do
    lines="$(wc -l < "$file")"
    rel="${file#"$root/"}"
    if (( lines > limit )) && [[ -z "${allowed[$rel]:-}" ]]; then
        printf '%s: %s lines, limit %s\n' "$rel" "$lines" "$limit" >&2
        failed=1
    fi
done < <(find "$root/apps" "$root/crates" -name '*.rs' -type f | sort)

if (( failed )); then
    echo "File-size check failed. Split the file or update the temporary allowlist." >&2
    exit 1
fi
echo "File-size check passed (limit: $limit lines)."
