# CDCH Research Studio

A native, offline desktop application for research with the **CDCH** (circular
distributed cumulative histogram) algorithm of Melnyk and Muzyka
([WSEAS Transactions on Signal Processing 21 (2025)](https://doi.org/10.37394/232014.2025.21.17)).
It replaces the browser-based "CDCH Workbench" with a faster, verifiable tool that keeps
the same three research screens.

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

All CDCH values come from [Ferris](https://github.com/siriknikita/ferris-cdch), the validated Rust implementation that
reproduces the original JavaScript bit for bit. The Studio does not contain a CDCH
implementation of its own. Images never leave the computer, and the application makes no
network connections.

## Simplified and advanced mode

The Studio starts in **simplified mode**: an exact replica of the CDCH Workbench HTML
interface and behaviour (screens 01 CDCH image, 02 image difference, 03 CDCH
difference, with the same Ukrainian texts, defaults, exports and file names). Deliberate
changes: vertical tabs on the left that collapse with « Згорнути », and results update
automatically, so the generate / recompute buttons are gone.
**Розширений режим** (at the bottom of the navigation) switches to the advanced interface
described above, and **Simplified mode** in its sidebar switches back. The choice is
remembered. Evidence that the replica matches the browser:
[docs/evidence/simplified_mode_browser_equivalence.md](docs/evidence/simplified_mode_browser_equivalence.md).

## Run it

```bash
cargo run --release -p cdch-research-studio            # opens the window (fetches Ferris from GitHub once)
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
