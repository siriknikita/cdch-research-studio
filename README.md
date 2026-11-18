# CDCH Research Studio

A native, offline desktop application for research with the **CDCH** (cumulative
directional colour histogram) algorithm. It replaces the browser-based "CDCH Workbench"
with a faster, verifiable tool that keeps the same three research screens.

![Single-image CDCH screen](docs/screenshots/single_light.png)

* **Single-image CDCH.** Choose the ray centre (by clicking, typing, presets, or "centre
  by intensity") and the angle step. Inspect the CDCH map, every ray's cumulative
  histogram and its exact numbers.
* **Image difference.** Signed pixel difference A − B with a stated measure and
  tolerance; red where A is brighter, blue where B is; separate positive and negative
  histograms and cumulative curves; synchronized zoom of A, B and the map.
* **CDCH comparison.** CDCH of A and B with identical parameters; Δ = B − A maps,
  MAE / RMSE / max |Δ|, mean |Δ| by angle and intensity, distribution of Δ and a ray
  inspector.
* **Exports for research.** Lossless CSV, NumPy `.npy` (PyTorch-ready), PNG maps and a
  `manifest.json` with provenance (Ferris version and commit, configuration, file
  hashes) in a new folder per export.
* **Presentation-friendly.** Light and dark themes, interface scaling, a presentation mode
  with nothing at the top edge, a collapsible navigation that can move to the right
  side, and keyboard shortcuts.

All CDCH values come from [Ferris](../ferris), the validated Rust implementation that
reproduces the original JavaScript bit for bit. The Studio does not contain a CDCH
implementation of its own. Images never leave the computer, and the application makes no
network connections.

## Run it

```bash
# One-time: until the Ferris tag is published, resolve Ferris from a local clone.
scripts/use-local-ferris.sh ../ferris
cargo run --release -p cdch-research-studio            # opens the window
cargo run --release -p cdch-research-studio -- a.png b.png   # with images preloaded
```

A macOS application bundle and disk image are built with
`cargo packager --release --formats app,dmg` ([docs/PACKAGING.md](docs/PACKAGING.md)).
Requirements: Rust 1.100.0 (installed automatically from `rust-toolchain.toml`). On Linux,
also GTK 3, fontconfig and xkbcommon development packages.

## Documentation

| Document | For |
|---|---|
| [docs/USER_GUIDE.md](docs/USER_GUIDE.md) | Using the application, reading the visualizations |
| [docs/RESEARCH_WORKFLOWS.md](docs/RESEARCH_WORKFLOWS.md) | Reproducible experiments, exports, comparison with the Workbench |
| [docs/DATA_FORMATS.md](docs/DATA_FORMATS.md) | Every exported file and field |
| [docs/ACCESSIBILITY.md](docs/ACCESSIBILITY.md) | Keyboard use, scaling, presentation mode, contrast |
| [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) | What runs where, and what is verified |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Structure and responsibilities |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md), [docs/TESTING.md](docs/TESTING.md), [docs/PACKAGING.md](docs/PACKAGING.md) | Building, testing, packaging |
| [docs/adr/](docs/adr) | Architectural decision records |
| [docs/IMPLEMENTATION_REPORT.md](docs/IMPLEMENTATION_REPORT.md) | Engineering report covering Ferris and the Studio |
| [CHANGELOG.md](CHANGELOG.md) | History |

## Licence

MIT OR Apache-2.0. The interface uses [Slint](https://slint.dev) under the Slint
Royalty-free Desktop, Mobile, and Web Applications License 2.0, whose attribution
requirement is met by the `AboutSlint` panel on the Settings & about screen. This is a
summary, not legal advice; review the licence terms before distributing.
