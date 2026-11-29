# Releasing AlpaCanvas

Releases are published from tags with the release workflow. Every version has
a checked-in release-notes file under `docs/releases/<version>.md`.

## Checklist

1. Bump the workspace version in `Cargo.toml`. Run a build so `Cargo.lock`
   picks up the new version.
2. Update `CHANGELOG.md`, the README status and install version, the AppStream
   release entry, and any screenshots.
3. Add `docs/releases/<version>.md` using
   [`docs/releases/TEMPLATE.md`](releases/TEMPLATE.md).
4. Verify locally:

   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   cargo check -p alpa --no-default-features --locked
   cargo build --release --locked
   appstreamcli validate --no-net \
     packaging/markets.alphacanvas.AlpaCanvas.metainfo.xml
   desktop-file-validate \
     packaging/markets.alphacanvas.AlpaCanvas.desktop
   ```

5. Commit and push `main`.
6. Tag and push the tag:

   ```bash
   git tag -a v<version> -m "AlpaCanvas <version>"
   git push origin v<version>
   ```

7. The release workflow checks that
   `docs/releases/<version>.md` exists and contains the Install section and
   CHANGELOG link. It then builds the tarball and publishes the release with:

   - title `AlpaCanvas <version>`
   - the checked-in notes file as the body
   - the tarball and checksum assets

8. Verify the release page, checksum, `alpa --version`, and a clean-prefix
   install.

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
