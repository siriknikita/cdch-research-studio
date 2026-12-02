# Changelog

## [Unreleased]

- Cargo feature `simplified-only` (off by default): builds the Studio with the simplified
  (Workbench) screens only. The «Розширений режим» button is not shown, a saved
  advanced-mode preference is ignored (and kept) and `--screenshot --advanced` is rejected. Used for
  the Windows 7/8/8.1 build (docs/PLATFORM_SUPPORT.md).
- `scripts/build-windows-legacy.sh`: cross-compiles the Windows 7/8/8.1 build
  (`x86_64-win7-windows-gnu`, simplified-only by default; `--with-advanced`,
  `--features`, `--debug`, `--out`, `--no-audit`) and checks the executable's imports for
  Windows 10-only functions.
- **Simplified mode** (now the default): a replica of the CDCH Workbench HTML interface
  and behaviour in Rust, with vertical, collapsible navigation tabs. Screen 01 draws the
  histogram canvas like the page; screen 02 reproduces the float32 pixel difference,
  statistics text and Chart.js charts; screen 03 writes byte-identical JSON and CSV and
  an identical PNG. Switch with «Розширений режим» / «Simplified mode»; the mode and the
  navigation state are persisted.
- Simplified mode computes automatically: screen 01 regenerates on every change of
  centre or step, screen 03 recomputes whenever the pair, step or centre changes; the
  «Згенерувати CDCH», «Перерахувати» and «Обчислити різницю CDCH» buttons are gone.
  Superseded jobs (e.g. while dragging a slider) are skipped before they start.
- `studio-core::workbench`: the Workbench semantics (JavaScript number formatting,
  Python grouping and rounding, canvas rendering, Chart.js tick and skip rules).
- `--screenshot` captures the simplified mode by default (`--advanced` for the old one).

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
