# Changelog

## [0.1.0] — 2026-11-18

First version.

- Three research screens rebuilt natively from the CDCH Workbench: single-image CDCH,
  image difference (A − B), CDCH comparison (Δ = B − A); settings and about screen.
- All CDCH values from Ferris 0.2.0 (Git dependency, tag v0.2.0, commit pinned in
  Cargo.lock); no CDCH code in this repository.
- `image-diff`: signed pixel differences with explicit measures, strict tolerance, separate
  positive/negative histograms and cumulative curves, diverging and Workbench-overlay maps.
- Exports: lossless CSV, NumPy, PNG and `manifest.json` with provenance and checksums.
- Explicit preprocessing (Workbench canvas sizes) and alignment choices; nothing implicit.
- Light/dark theme, interface scaling, presentation mode, movable navigation, keyboard
  shortcuts; preferences persisted and recovered.
- Optional Windows overlap avoidance (`window-awareness`, experimental, never run).
- Headless `--self-test`, `--screenshot` mode; interface workflow tests; CI (not run);
  macOS `.app`/`.dmg` packaging.
