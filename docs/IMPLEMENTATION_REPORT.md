# Implementation report: Ferris library extraction and CDCH Research Studio

Date: 2026-11-18. All work and measurements on one machine: Apple M4 Pro (14 logical
CPUs, 24 GiB), macOS 27.2.1 arm64. Toolchains: Rust 1.91.1 (Ferris default), 1.100.0
(Studio, pinned), 1.85.0 (Ferris MSRV check); Node 22.23.4; cargo-packager 0.11.8.

Terminology used below: **verified** = executed successfully here; **type-checked** =
compiled for the target without running; **configured** = files written and validated,
never executed; **manual** = needs a person and was not done.

## 1. Initial state

* **Ferris** (`../ferris`): Git repository, `main` at `553ff8c`, clean, private GitHub
  remote, no tags. Five crates (`cdch-core`, `cdch-features`, `cdch-python`, `cdch-cli`,
  `cdch-bench`), verified bitwise against `ip-1.js` on 713 cases (v0.1.0). No public facade,
  licence texts, CI or GUI. Baseline: tests passed; `cargo fmt --check` and
  `clippy -D warnings` failed (pre-existing). Full inventory:
  `ferris/docs/ENGINEERING_INVENTORY.md`.
* **HTML Workbench** (`../../../cdch-research/CDCH_Workbench_Clean.html`, outside both
  repositories, not modified): three screens (single CDCH with `ip-1.js` verbatim; pixel
  difference in PyScript/NumPy; CDCH difference in JavaScript), loading PyScript and
  Chart.js from CDNs.
* **Studio:** did not exist.

## 2. Final structure

```
cdch-rust-rewrite/
├── ferris/                   Git repo (main, tag v0.2.0) — the library
│   ├── crates/ferris-cdch    NEW public API
│   ├── crates/cdch-core      canonical CDCH (+ single-pass counts and matrix)
│   ├── crates/{cdch-features,cdch-python,cdch-cli,cdch-bench}
│   ├── oracle/               ip-1.js, archived oracle, diff + NEW centroid worker
│   ├── examples/independent-consumer   NEW
│   ├── docs/                 NEW API, compatibility, validation, benchmarking, ADRs, …
│   └── .github/workflows/ci.yml        NEW
└── cdch-research-studio/     NEW Git repo (main, tag v0.1.0) — the application
    ├── app/                  Slint UI + controller (package cdch-research-studio)
    ├── crates/studio-core    research logic: loading, preparation, Ferris, export
    ├── crates/image-diff     signed pixel differences (independent of Ferris)
    ├── crates/window-awareness  optional Windows overlap detection
    ├── scripts/              local-Ferris resolution, lock update, Workbench cross-check
    ├── docs/                 user, research, data, accessibility, platform, ADR, evidence
    ├── packaging/, Packager.toml, .github/workflows/ci.yml
```

Neither repository is nested in the other. The Studio depends on Ferris; Ferris has no
reference to the Studio.

## 3. Implemented features

**Ferris 0.2.0:** `ferris-cdch` with typed configuration (`CdchConfig`, `CenterSpec`),
borrowed and owned RGB / RGBA / grey images, explicit `AlphaPolicy`, `Analyzer` (thread-safe
plan cache), `CdchResult` (matrix, counts, ray lengths, CSV), `intensity_centroid`, typed
errors, `build_info`; `SamplingPlan::histograms_and_matrix_into`; differential checks of
the new paths; centroid oracle; independent consumer; documentation; CI; licences.

**CDCH Research Studio 0.1.0:**

| Requirement | Status |
|---|---|
| Screen A: image selection, preview, metadata, explicit parameters with validation, centre by click / text / presets / intensity centroid, debounced or explicit computation, CDCH map with axes, hover probe, ray inspector (CDF chart, counts chart, exact 256-row table, ray drawn on the image), reset to defaults, exports, error messages | verified (interface tests, screenshots) |
| Screen B: two inputs, previews, synchronized zoom and pan of A / B / map, explicit size handling (refuse, resize B→A, A→B, crop), signed map (red / blue / neutral), statistics, separate positive / negative histograms, cumulative curves, measure choice, percent tolerance, swap, exports | verified (except pointer dragging: manual) |
| Screen C: two inputs or pair from B, Δ = B − A maps, |Δ| map, probes, metrics, mean |Δ| by angle / intensity, Δ distribution with cumulative curve, ray inspector, Workbench 256² protocol, relative centre, exports | verified |
| Exports: CSV (lossless), NumPy, PNG, `manifest.json` with Ferris version + commit, app version + revision, configuration, sizes, semantics, operand order, schema version, timestamp, SHA-256 of sources and files; no absolute paths | verified (tests read back every file) |
| Offline-first: no network code; works with network denied | verified (`cargo tree`, source search, sandbox run) |
| Light theme default, dark theme, interface scaling, presentation mode (no top-edge controls), collapsible and movable navigation, keyboard shortcuts, reduced window sizes | verified (tests + screenshots) |
| Persistence and recovery: preferences restored on reopen, damaged file recovered | verified (interface test) |
| Windows window awareness (optional) | type-checked; never run |
| Native file dialogs | implemented; manual |

## 4. Preserved mathematical behaviour

* Ferris: bitwise equality with `ip-1.js` (V8 directions, `Math.round`, binary64 luma,
  width-limited radius, multiplicity, integer counts, one division, `NaN` for empty rays).
  Evidence: 713/713 cases, 15/15 mutants, 5,680/5,680 centroid comparisons
  (`ferris/reports/differential_v0.2.0`).
* Studio: passes pixels to Ferris unchanged (test: Studio result == direct Ferris call). Its
  comparison metrics equal the Workbench's own screen-3 JavaScript (extracted at run time
  from the HTML file) on a 256² image pair: fractions identical, matrices within 2.96·10⁻⁸
  (float32 storage in the Workbench), MAE / RMSE / max |Δ| within 1.5·10⁻⁸ relative, for 1°
  and 5° steps (`docs/evidence/workbench_crosscheck_step{1,5}.txt`). The example images
  were used only for this run; they are not committed and no test depends on them.
* Documented deviations from the Workbench: no silent resizing; float64 instead of float32
  for pixel differences; canonical `NaN` instead of 0 for empty rays; no display blur.

## 5. Dependency architecture

`Cargo.toml`: `ferris-cdch = { git = "https://github.com/siriknikita/ferris-cdch.git", tag = "v0.2.0" }`.
`Cargo.lock` (committed): `git+…?tag=v0.2.0#bc2549736b717d2e64d840fc20a16680efbf861b`.
During development the tag existed only locally, so `scripts/use-local-ferris.sh` wrote a
git-ignored Cargo source replacement that read the same tag from a local clone, while the
committed files already described the published state. Ferris has since been published
(§19). The override is removed, and a plain `cargo build --locked` fetches commit `bc25497`
from GitHub without credentials (verified). ADR 0004 explains why `[patch]`, path and
`file://` dependencies were rejected (each was tried or analysed; `[patch]` fails because
Cargo still fetches the original remote).

## 6. Commands executed

Ferris: see `ferris/docs/IMPLEMENTATION_REPORT.md` §5. Studio (Rust 1.100.0):

```bash
cargo fmt --all -- --check                                    # pass
cargo clippy --workspace --all-targets -- -D warnings         # pass
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings  # pass (type-check)
cargo check  --workspace --all-targets --target x86_64-pc-windows-msvc                 # pass
cargo check  --workspace --all-targets --target x86_64-unknown-linux-gnu               # blocked: fontconfig needs a target sysroot
cargo build  --release -p cdch-research-studio --target x86_64-apple-darwin            # pass; not run (no Rosetta)
cargo test   --workspace                                      # 35 passed, 0 failed
cargo build  --release --workspace                            # pass
target/release/cdch-research-studio --self-test DIR           # SELF_TEST_OK
target/release/cdch-research-studio --screenshot DIR …        # 5 configurations × 4 screens
cargo packager --release --formats app,dmg                    # .app + .dmg
hdiutil verify "dist/CDCH Research Studio_0.1.0_aarch64.dmg"  # VALID
sandbox-exec -p '(version 1)(allow default)(deny network*)' <app> --self-test / --screenshot   # pass offline
node scripts/crosscheck_workbench.mjs …                       # CROSSCHECK_OK (1°, 5°)
cargo run --release -p studio-core --example pipeline_bench   # docs/evidence/pipeline_bench.json
actionlint .github/workflows/ci.yml                           # pass
```

## 7. Test and build results

| Area | Result |
|---|---|
| Ferris tests | 36 passed (1.91.1); `ferris-cdch` 17 + 2 doctests on 1.85.0 |
| Ferris differential | 713/713 bitwise, 15/15 mutants, centroid 5,680/5,680 |
| Ferris independent consumer | OK at `v0.2.0` (`bc25497`), fresh clone |
| Studio tests | 35 passed: image-diff 15, studio-core 12, window-awareness 5, app 2, interface scenario 1 (≈60 interface steps) |
| Studio release binary | 21 MB; self-test OK; GUI renders |
| macOS bundle | `.app` 20 MB, `.dmg` 8.8 MB; self-test and GUI from inside the bundle; DMG verified |
| Clean checkout | fresh `git clone` of both repositories into `/tmp/clean-checkout`, **empty `CARGO_HOME`**: no path dependencies outside the workspace; declared dependency alone fails as expected (tag not on the private remote); with `scripts/use-local-ferris.sh ../ferris`: `cargo build --locked --release` OK, `cargo test --locked` 35 passed, `--self-test` OK, `Cargo.lock` unchanged (`docs/evidence/clean_checkout.txt`) |

## 8. Benchmarks

Ferris (128², 360 rays, one core, median): matrix 56.2 µs (v0.1.0: 56.3), public
`Analyzer::compute` 65.9 µs, plan construction 428 µs; batch features A 17,757 img/s per
core and 179,683 img/s on 14 threads.

Studio pipeline (one thread, median of 15, Rust 1.100.0):

| Image | decode PNG | prepare | CDCH (cached plan / cold) | map | complete single image | pixel difference | CDCH comparison | export bundle |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 × 256 | 0.76 ms | 0.06 | 0.18 / 1.60 | 0.11 | 0.79 | 0.31 | 0.39 | 9.5 |
| 1024 × 1024 | 4.67 | 0.54 | 0.41 / 4.93 | 0.08 | 5.72 | 4.37 | 0.32 | 9.7 |
| 4000 × 3000 | 35.3 | 6.13 | 1.61 / 19.95 | 0.08 | 43.3 | 49.3 | 0.32 | 9.8 |

Decoding dominates for large images; CDCH is not the bottleneck. These are engineering
measurements only, and imply nothing about CDCH's scientific validity.

## 9. Platforms

macOS arm64: **verified**. macOS x86_64: compiled and linked, not run. Windows x86_64:
**type-checked** (whole workspace, clippy clean), never run. Linux x86_64: **unverified**.
Details: `docs/PLATFORM_SUPPORT.md`.

## 10. CI

Both repositories have `actionlint`-validated workflows with SHA-pinned actions and
`contents: read` permissions. After publication (§19) GitHub triggered them, but **no job
started**: every run ended in `startup_failure` with the annotation "The job was not started
because recent account payments have failed or your spending limit needs to be increased."
This is an account billing block, not a workflow error, so CI has still **never executed**.
Ferris is public, so Studio CI needs no credentials. The Studio's release job runs only when
started manually on a `v*` tag, and creates a draft release.

## 11. Packaging

macOS `.app` / `.dmg`: verified (unsigned, not notarized). Windows NSIS (per-user) and Linux
`.deb` / AppImage: configured, built only in CI (never run). Signing needs certificates
held by the publisher (`docs/PACKAGING.md`).

## 12. Known limitations

* No drag-and-drop of files (no file-drop API in Slint 1.19).
* Resizing filters differ from browsers / Pillow (explicit options only, documented).
* No screen-reader test; Tab order and pointer hover not covered by automated tests.
* Native dialogs not exercised automatically or manually.
* The 14-thread Ferris batch figures vary by about ±15 % between runs.
* The Ferris reference-port benchmark slowed (test-only code; documented).

## 13. Outstanding technical risks

* Cross-platform behaviour (Windows / Linux GUI, OpenGL availability, file dialogs on
  Linux without GTK) is unproven until CI or a person runs it.
* Cross-platform bitwise identity of Ferris is expected but unverified.
* Ferris's direction table was recorded under Node 22, while the archived study used Node 24.
* Slint testing APIs are not 1.0-stable; upgrading Slint may require test changes.

## 14. Future research extensions

Batch mode in the Studio (folders of images → one export); parameter sweeps (centres,
steps) with exported tensors; additional, separately named CDCH variants (per-channel,
multi-centre) registered as new methods in Ferris; a Rust port of the frequency extractor
for hybrid models; PyTorch dataset helpers reading the export schema; universal macOS
build; signed installers.

## 15. Running the application

```bash
git clone https://github.com/siriknikita/cdch-research-studio.git && cd cdch-research-studio
cargo run --release -p cdch-research-studio  # or: … -- imageA.png imageB.png
# packaged: cargo packager --release --formats app,dmg, then copy "dist/CDCH Research Studio.app"
# to /Applications (installed on the development Mac; reports Ferris bc25497)
```

## 16. Importing Ferris into another project

```toml
[dependencies]
ferris-cdch = { git = "https://github.com/siriknikita/ferris-cdch.git", tag = "v0.2.0" }
```

```rust
let result = ferris_cdch::Analyzer::new().compute(&image.view(), &ferris_cdch::CdchConfig::default())?;
```

No credentials are needed (public repository). To test an unreleased Ferris revision, use
`ferris/scripts/verify_independent_consumer.sh REPO REV` or a local source replacement
(`scripts/use-local-ferris.sh`).

## 17. Git commits and tags

| Repository | Commits (this work) | Tags |
|---|---|---|
| Ferris | `4c96576` public API · `d597002` benchmarks · `e19146d` docs/CI/licences · `7bcb962` report · `bc25497` merge into `main` · `ec1cac7` consumer script fix · `c97416e` inventory path fix · `957ae5a` rename/public URLs, CLAUDE.md · (validation status update). Commits after the tag are documentation and tooling only. | `v0.2.0` (annotated, on `bc25497`) |
| Studio | `e5a0407` workspace + image-diff · `7231938` core + app · `41b75d8` interface tests · `31769fc` scaling fix, cross-check, screenshots · `97d9091` docs/CI/packaging · `0613d54` pin Ferris · `87dda2a` report · `67c35b5` public Ferris URL, CLAUDE.md · (publication update) | `v0.1.0` (annotated, on the final commit) |

## 18. Remaining actions for the owner

1. **Fix GitHub billing** (Settings → Billing & plans): until then no Actions job runs in
   either repository, and Linux/Windows remain unverified.
2. **Signing**: Apple Developer ID / notarization, Windows code-signing certificate.
3. **Studio visibility**: the repository is private. Make it public with
   `gh repo edit siriknikita/cdch-research-studio --visibility public --accept-visibility-change-consequences`
   if desired.
4. **Confirm the licence choice** (MIT OR Apache-2.0, Slint under its royalty-free
   licence) before distributing binaries.

## 19. Simplified mode (2026-11-19)

The owner asked for a mode that shows exactly the CDCH Workbench interface for a
demonstration, switchable with the existing (advanced) mode.

* `studio-core::workbench` reimplements the page's own pipeline: canvas sizes, the
  float32 pixel difference, the screen-03 Float32Array CDFs, JavaScript/Python number
  formatting, the histogram canvas (Arial digit masks generated by
  `scripts/gen_canvas_digits.py`), and Chart.js tick and label rules. CDCH values still
  come only from Ferris.
* `app/ui/wb/*` and `app/src/simple.rs` form the interface and its controller. Deliberate
  differences from the page: vertical, collapsible tabs, and automatic recomputation on
  every change (no «Згенерувати CDCH», «Перерахувати», «Обчислити різницю CDCH»
  buttons; requested by the owner). Queued jobs that a newer change has superseded are
  skipped before they start.
* Exactness against Chrome: [evidence](evidence/simplified_mode_browser_equivalence.md).
  The JSON and CSV exports are byte-identical, the PNG is identical, the chart data is equal,
  and the histogram canvas is within 1 grey level.
* Known cosmetic differences: Chart.js bars look slightly lighter in the browser; fonts are
  the system fonts available to Slint, so text metrics differ slightly from Chrome.
* Tests: 44 passed; clippy and fmt clean.

## 20. Publication (2026-11-18, authorized by the owner)

* Before publication, the Ferris history was audited. There were no secret patterns or
  credential files in any commit; the only images are the study's own plots; there are no
  photographs. Published along with the code are the commit author's university e-mail
  address and numeric features and trained models derived from DIV2K in `study/`.
* `project-ferris-rust-cdch` was renamed to **`ferris-cdch`** (GitHub redirects the old URL),
  and `main`, all phase branches (including `phase-k-library`) and tag `v0.2.0` were pushed.
  The repository was made **public** and given a description and topics. Anonymous access
  was verified (HTTP 200, tag → `bc25497`).
* `cdch-research-studio` was created as a **private** repository and `main` and `v0.1.0`
  were pushed.
* The Studio now fetches Ferris from GitHub. After removing the local override:
  `cargo build --locked --release` OK, 35/35 tests, clippy clean, self-test OK.
* A `release` environment exists in the Studio repository. Required reviewers and tag
  policies were rejected by GitHub for a private repository on the current plan; the
  release job is manual-only instead.
* CI was triggered by the pushes; all runs ended in `startup_failure` (billing; §10).
