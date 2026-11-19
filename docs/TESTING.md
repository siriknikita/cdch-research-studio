# Testing

## Automated tests

| Layer | Location | What it checks |
|---|---|---|
| Image-difference unit tests (15) | `crates/image-diff/src/tests.rs` | identical images; uniform positive and negative differences; mixed signs (sign kept before binning, swap symmetry); strict tolerance and boundary magnitudes (|D| = 255, |D| = t); NumPy bin-edge semantics over all quarter levels; count conservation and monotone cumulative curves for 75 parameter combinations; channel selection; invalid sizes, tolerances and bin widths; determinism; cancellation; rendering colours, neutral zero, monotone colour intensity, Workbench-overlay formula, rendering does not modify data |
| Core workflow tests (9 + 10 unit) | `crates/studio-core/tests/workflows.rs` | decoding PNG/JPEG/WebP/BMP/TIFF/GIF, 16-bit and greyscale sources, transparency detection; corrupt, truncated, non-image, missing and oversized (declared 100,000²) files; preprocessing rules; centre modes; single-image analysis equal to a direct Ferris call; all three export bundles (file set, checksums, CSV/NPY round trips, no absolute paths, file-name opt-out); size-mismatch refusal and each alignment; CDCH comparison (operand order cell by cell, metric identities, mismatched steps); settings round trip, sanitizing and corrupt-file recovery; timestamps; NPY header layout |
| Window-awareness tests (5) | `crates/window-awareness/src/lib.rs` | rectangle geometry, edge bands, union area without double counting, hysteresis of the side recommendation, provider availability per platform |
| Workbench unit tests (7, part of the 10) | `crates/studio-core/src/workbench.rs` | JavaScript `toFixed`/`Number` formatting, Python grouping, histogram canvas, Chart.js ticks and skipping, pixel difference, CDCH pair statistics |
| App unit tests (4) | `app/src/util.rs`, `app/src/simple.rs` | formatting, bounded display buffers, `parseInt` and Python rounding helpers |
| **Interface workflow tests** (1 scenario test) | `app/tests/ui_workflows.rs` | the real `AppWindow` and controller on Slint's testing backend, driven through accessibility labels and keyboard events (details below) |
| Headless end-to-end | `cdch-research-studio --self-test` | synthetic images → decode → all three analyses → all three exports → file checks, on the release binary |

The interface test first drives the **simplified mode** (default): all three Workbench
screens, invalid-step alerts, centre by intensity, image difference with both tolerance
units and size alignment, CDCH difference, and every export compared with
`studio_core::workbench`. It then clicks «Розширений режим» and reproduces the complete
advanced workflow: launch → navigation by
mouse and shortcuts → open an image (cancelled dialog first) → automatic CDCH → probe and
per-ray table → invalid centres rejected and recovered → angle step change → click-to-set
centre → centre by intensity (valid and invalid ranges) → export (cancelled, then real;
manifest checked) → PNG → reset → open A and a differently sized B (refused with an
actionable message) → explicit alignment → equal-size pair → statistics, histograms,
probe → percent tolerance → swap → export → CDCH comparison (disabled without images,
pair from screen 02, step 2°, probes, ray inspector, relative centre, 256 × 256 protocol,
export) → theme, scaling, presentation mode, Esc, sidebar, restore layout → **close and
reopen** (theme, last screen and parameters restored, images not remembered, app usable)
→ damaged preferences file (notice shown, dismissed, defaults used).

Run everything with `cargo test --workspace` (the interface tests need no display).

## Results (2026-11-18, macOS 27.2.1 arm64, Rust 1.100.0)

| Command | Result |
|---|---|
| `cargo test --workspace` | 44 tests passed (15 + 10 + 9 + 5 + 4 + 1 interface scenario), 0 failed (2026-11-19, with simplified mode) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean (macOS host and `x86_64-pc-windows-msvc`) |
| `cargo fmt --all -- --check` | clean |
| `cargo build --release --workspace` | success; binary 21 MB |
| `--self-test` (release, `.app` bundle) | `SELF_TEST_OK` |
| `--screenshot` (release, `.app` bundle) | four screens rendered at 900 × 600, 1360 × 860, 1920 × 1080 at 130 %, presentation, dark |
| `scripts/crosscheck_workbench.mjs` (1° and 5°) | `CROSSCHECK_OK` (docs/evidence) |
| Clean checkout (fresh clones of both repositories, declared dependency only) | see docs/IMPLEMENTATION_REPORT.md §7 |

## Manual verification (not automatable here)

The tests script the dialogs and use Slint's testing backend; the following were checked
by hand or need a person:

The tests script the dialogs and use Slint's testing backend. These checks need a person
and have **not yet been performed**:

1. **Native dialogs.** Open image… shows the system dialog filtered to images; Export
   results… asks for a folder; Save map as PNG… asks for a file name; Cancel changes nothing.
2. **Pointer interaction.** Clicking the image moves the red marker (the same code path is
   tested through `pick-center`); hovering the maps updates the probe text; dragging the
   zoomed difference views scrolls all three together.
3. **Screen reader.** VoiceOver / NVDA announce navigation tabs, buttons and status lines.

Verified by command, not by hand:

* **Rendering.** `--screenshot` renders every screen with the real renderer and window
  system; images were inspected for 900 × 600, 1360 × 860, 1920 × 1080 at 130 %,
  presentation mode and dark theme (`docs/screenshots/`).
* **Offline operation.** No networking crate appears in `cargo tree` (no reqwest, hyper,
  ureq, curl, tokio, rustls, native-tls, openssl…), and there are no `std::net` uses or URLs
  in the code. The packaged binary was run under a macOS sandbox profile that denies all
  network access (`sandbox-exec -p '(version 1)(allow default)(deny network*)'`; curl
  confirmed it was blocked): `--self-test` printed `SELF_TEST_OK` and `--screenshot`
  rendered all four screens with both images loaded and analysed.

## CI status

`.github/workflows/ci.yml` (validated with `actionlint`) defines lint, tests and release
builds on Ubuntu, macOS and Windows, a GUI smoke test under Xvfb on Linux, packaging on all
three, a manually triggered draft release for tags, and a RustSec audit. The repository is
on GitHub and pushes trigger the workflow, but **no job has executed yet**: GitHub refuses to
start jobs because of an account billing problem (`startup_failure`, "recent account
payments have failed or your spending limit needs to be increased").
