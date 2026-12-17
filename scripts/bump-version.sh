#!/usr/bin/env bash
# Bump the workspace version and scaffold the release metadata.
# Usage: scripts/bump-version.sh X.Y.Z
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="${1:?usage: bump-version.sh X.Y.Z}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "version must look like X.Y.Z" >&2
  exit 2
fi

old=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
if [ -z "$old" ]; then
  echo "could not read the workspace version" >&2
  exit 1
fi
if [ "$old" = "$version" ]; then
  echo "already at $version"
  exit 0
fi

python3 - "$old" "$version" <<'PY'
from pathlib import Path
import datetime
import sys

old, version, = sys.argv[1], sys.argv[2]
today = datetime.date.today().isoformat()

cargo = Path("Cargo.toml")
text = cargo.read_text()
text = text.replace(f'version = "{old}"', f'version = "{version}"', 1)
cargo.write_text(text)

changelog = Path("CHANGELOG.md")
body = changelog.read_text()
if f"## {version} " not in body:
    entry = f"## {version} — {today}\n\n### Added\n\n- TODO: summarize the release.\n\n"
    body = body.replace("# Changelog\n\n", "# Changelog\n\n" + entry, 1)
    changelog.write_text(body)

metainfo = Path("packaging/markets.alphacanvas.AlpaCanvas.metainfo.xml")
xml = metainfo.read_text()
if f'version="{version}"' not in xml:
    release = (
        f'    <release version="{version}" date="{today}">\n'
        "      <description>\n"
        "        <p>TODO: summarize the release.</p>\n"
        "      </description>\n"
        "    </release>\n"
    )
    xml = xml.replace("  <releases>\n", "  <releases>\n" + release, 1)
    metainfo.write_text(xml)

notes = Path(f"docs/releases/{version}.md")
if not notes.exists():
    template = Path("docs/releases/TEMPLATE.md").read_text()
    notes.write_text(
        template.replace("<version>", version).replace(
            "AlpaCanvas <one-paragraph summary of the release>",
            "AlpaCanvas " + version + " <one-paragraph summary of the release>",
        )
    )

readme = Path("README.md")
text = readme.read_text()
text = text.replace(f"**Status: v{old}.**", f"**Status: v{version}.**")
text = text.replace(f"alpacanvas-{old}-x86_64-linux", f"alpacanvas-{version}-x86_64-linux")
readme.write_text(text)
PY

cargo metadata --format-version 1 >/dev/null

echo "Bumped $old -> $version"
echo "Next: fill in CHANGELOG.md, docs/releases/$version.md, and the AppStream summary,"
echo "then run scripts/check.sh and commit with chore(release): $version."
