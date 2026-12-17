# Releasing AlpaCanvas

Releases are published from tags with the release workflow. Every version has
a checked-in release-notes file under `docs/releases/<version>.md`.

## Checklist

1. Run `scripts/bump-version.sh X.Y.Z`. It updates `Cargo.toml`,
   `Cargo.lock`, `CHANGELOG.md`, the README status and install version, the
   AppStream release entry, and `docs/releases/X.Y.Z.md` from the template.
2. Fill in the generated changelog, release-notes, and AppStream TODOs, and
   refresh any screenshots with `tools/ui/`.
3. Verify locally with `scripts/check.sh`, `tools/ui/smoke.sh`, and
   `cargo build --release --locked`.
4. Commit and push `main`.
5. Tag and push the tag:

   ```bash
   git tag -a v<version> -m "AlpaCanvas <version>"
   git push origin v<version>
   ```

6. The release workflow checks that
   `docs/releases/<version>.md` exists and contains the Install section and
   CHANGELOG link. It then builds the tarball and publishes the release with:

   - title `AlpaCanvas <version>`
   - the checked-in notes file as the body
   - the tarball and checksum assets

7. Verify the release page and run
   `scripts/verify-release.sh <version> --install`, which checks the checksum,
   tests a clean prefix, installs to `~/.local`, and prints `alpa --version`.

## Release note structure

The template keeps the same outer structure as earlier releases:

1. `AlpaCanvas <version>` summary paragraph
2. version-pinned screenshot
3. optional `## Added`, `## Improved`, `## Fixed`, and `## Notes` sections
4. `## Install` block
5. `Full details: [CHANGELOG.md](...)` link

Sections are flexible; keep the summary, screenshot, Install block, and
CHANGELOG link in every release.

## Editing an existing release

Release metadata can be corrected without moving the tag or replacing assets:

```bash
gh release edit v<version> \
  --title "AlpaCanvas <version>" \
  --notes-file docs/releases/<version>.md
```
