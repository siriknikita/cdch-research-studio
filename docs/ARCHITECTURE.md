# Architecture

```
cdch-research-studio/            (this repository)
├── app/                     package `cdch-research-studio`: Slint UI + controller
│   ├── ui/*.slint           presentation: theme, widgets, four screens, state globals
│   └── src/
│       ├── controller.rs    application state, settings, scaling, wiring
│       ├── single.rs, difference.rs, compare.rs   screen workflows
│       ├── executor.rs      background worker (or inline, for tests)
│       ├── dialogs.rs       native file dialogs behind a trait
│       ├── selftest.rs, main.rs, screenshot.rs     CLI modes
├── crates/studio-core/      research logic, no GUI
│   ├── loading.rs           decoding with limits, metadata, file hash
│   ├── prepare.rs           alpha policy → optional resize → RGB for Ferris
│   ├── cdch.rs              single analysis and CDCH comparison (values from Ferris)
│   ├── pixel_diff.rs        explicit alignment + image-diff engine
│   ├── render.rs            CDCH maps, chart path data
│   ├── export.rs, npy.rs    CSV / NumPy / PNG bundles with manifest
│   ├── provenance.rs        app + Ferris version and commit, timestamps
│   ├── settings.rs          preferences file
│   └── synthetic.rs         generated test images
├── crates/image-diff/       signed pixel differences (independent of CDCH and Ferris)
└── crates/window-awareness/ optional overlap geometry; Win32 enumeration on Windows only

            Ferris (separate repository, Git dependency, tag v0.2.0)
            └── ferris-cdch  ← only studio-core and app use it; the UI never computes CDCH
```

## Responsibilities

| Concern | Where | Notes |
|---|---|---|
| Presentation | `app/ui` | Slint markup. Reads state from four globals (`AppState`, `SingleState`, `DiffState`, `CompareState`) and invokes their callbacks. Contains no numerical code beyond pixel↔coordinate mapping for clicks. |
| Workflow and state | `app/src/{controller,single,difference,compare}.rs` | Holds loaded images and results (`Arc`), validates parameters, starts jobs, publishes results. Generation counters discard stale results; pixel-difference jobs can be cancelled. |
| Image loading | `studio-core::loading` | `image` crate with size checks **before** decoding and a decoder allocation limit. Records format, colour type, bit depth, alpha, SHA-256. Only the file name is kept, never the path. |
| Ferris integration | `studio-core::{prepare,cdch}` | Builds `OwnedRgbImage` with the chosen `AlphaPolicy`, optionally resizes, calls `Analyzer::compute`. One shared `Analyzer` caches ray geometry. |
| Image comparison | `image-diff`, `studio-core::pixel_diff` | Pure functions; alignment is explicit (`Alignment::RequireEqual` by default). |
| Histograms and visualization | `studio-core::render`, `image_diff::render`, `app/ui/widgets.slint` | Maps are RGBA rasters; charts are SVG path data drawn by Slint `Path` elements. |
| Export and persistence | `studio-core::{export,npy,settings}` | Each export is a new folder; settings are written atomically. |
| Platform integration | `rfd` (dialogs), `dirs` (config folder), `window-awareness` (Windows only) | Nothing else is platform-specific. |

## Threading

The Slint event loop owns the UI. `Executor::Threaded` runs jobs (decode, prepare,
CDCH, comparison, rendering, export) on one worker thread and returns results with
`slint::invoke_from_event_loop`. Only `Send` data crosses threads (`Arc`s, pixel
buffers); `slint::Image` values are created on the UI thread. One worker is enough:
jobs take milliseconds (CDCH of a 12-MP image: 1.6 ms; decoding it: 35 ms), and serial
execution keeps results in order. Newer requests supersede older ones (generation
counters); a running pixel difference polls a cancellation flag once per row.
Parameter changes are debounced (150 ms single-image, 200 ms difference).

`Executor::Inline` runs the same code synchronously; the interface tests use it.

## Data flow (single image)

```
file ─▶ load_image (limits, hash) ─▶ LoadedImage (RGBA)
     ─▶ prepare (AlphaPolicy, Preprocess) ─▶ PreparedImage (RGB, OwnedRgbImage)
     ─▶ analyze_single ─▶ Ferris Analyzer::compute ─▶ CdchResult
     ─▶ cdf_map / chart paths / table ─▶ Slint globals
     ─▶ export_single ─▶ folder with CSV, NPY, PNG, manifest.json
```

## Decisions

See [adr/](adr): 0001 separate Ferris repository · 0002 native rather than WebAssembly ·
0003 Slint · 0004 dependency pinning · 0005 mathematical equivalence · 0006 offline-first
· 0007 separate image-difference engine · 0008 testing · 0009 cross-platform design ·
0010 optional window awareness.
