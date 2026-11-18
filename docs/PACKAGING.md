# Packaging

Packages are built with [cargo-packager](https://github.com/crabnebula-dev/cargo-packager)
0.11.8 from `Packager.toml`, into `dist/` (git-ignored).

```bash
cargo install cargo-packager --version 0.11.8 --locked
cargo packager --release --formats app,dmg        # macOS
cargo packager --release --formats nsis           # Windows (on Windows)
cargo packager --release --formats deb,appimage   # Linux (on Linux)
```

| Platform | Format | Status |
|---|---|---|
| macOS arm64 | `CDCH Research Studio.app`, `CDCH Research Studio_0.1.0_aarch64.dmg` | **built and tested locally**: Info.plist (identifier `org.cdch.researchstudio`, version 0.1.0, minimum macOS 11.0), icon, `--self-test` and `--screenshot` from inside the bundle, `hdiutil verify` of the DMG. Unsigned (ad-hoc linker signature only), not notarized. |
| Windows x86_64 | NSIS installer, per-user (no administrator rights) | configured; built only by CI (never run) |
| Linux x86_64 | `.deb` (depends on libgtk-3-0, libxkbcommon0, libfontconfig1), AppImage | configured; built only by CI (never run) |

For a nontechnical user on Windows, the NSIS installer (per-user install, Start-menu
entry) is the intended distribution. The plain `cdch-research-studio.exe` also runs
without installation.

## Signing and notarization (not done)

* **macOS:** distribution outside the App Store needs a Developer ID certificate,
  `codesign --options runtime`, and notarization (`xcrun notarytool submit … --wait`,
  then `xcrun stapler staple`). Without them, Gatekeeper blocks the first launch (users
  can right-click → Open).
* **Windows:** without Authenticode signing, SmartScreen warns on first launch.

Both need certificates owned by the publisher and are outside this repository.

## Release artifacts in CI

The `package` job uploads the packages of each runner as workflow artifacts. The `release`
job runs only when started manually (Actions → CI → Run workflow, selecting a `v*` tag)
and creates a **draft** GitHub release. Nothing is published automatically. (Required
reviewers and tag policies on the `release` environment are not available for private
repositories on the current GitHub plan; the manual trigger is the safeguard.)

## Size

Release binary about 21 MB (Slint, its renderers and fonts are linked statically);
`.app` 20 MB; `.dmg` 8.8 MB (arm64).
