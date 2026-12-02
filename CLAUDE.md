# CDCH Research Studio — notes for Claude Code

Native, offline desktop app (Rust + Slint 1.19) for CDCH (circular distributed cumulative
histogram; Melnyk and Muzyka, WSEAS Trans. Signal Process. 21 (2025)) research. All CDCH
values come from **Ferris** (`ferris-cdch`, Git dependency on github.com/siriknikita/ferris-cdch, tag in
Cargo.toml, commit in Cargo.lock). The Ferris source is usually checked out next to this
repo at `../ferris`.

## Invariants
- No CDCH arithmetic in this repo. Need something new from CDCH? Add it to Ferris (with
  oracle tests), release a tag, bump the tag here.
- Never resize/crop/convert images implicitly; every transformation is a user choice
  recorded in exports (docs/adr/0005).
- Operand orders are fixed and labelled: pixel difference D = A − B; CDCH Δ = F_B − F_A.
- No network code, telemetry or update checks (docs/adr/0006).
- Tests use generated images only (`studio_core::synthetic`); never commit images of unknown
  licence. The example images in ../../../cdch-research are for manual runs only.

## Layout
`app/ui/*.slint` (UI, state globals in state.slint), `app/src` (controller, per-screen
workflows, worker executor, dialogs, --self-test, --screenshot), `crates/studio-core`
(loading, preparation, Ferris calls, comparison, rendering, export, settings),
`crates/image-diff` (pixel differences, no Ferris), `crates/window-awareness` (optional,
Windows-only enumeration).

## Commands
```bash
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                     # includes the Slint interface workflow test
cargo build --release --workspace
target/release/cdch-research-studio --self-test /tmp/st
target/release/cdch-research-studio --screenshot /tmp/shots --size 1360x860 A.png B.png   # then look at the PNGs
cargo packager --release --formats app,dmg   # macOS bundle into dist/
```
UI changes: always check screenshots (light, dark, --presentation, --size 900x600).
Ferris tag only local? `scripts/use-local-ferris.sh ../ferris`, `scripts/update-ferris-lock.sh ../ferris`.

## Windows builds
- Windows 10+: target `x86_64-pc-windows-msvc`, only type-checked from macOS
  (`cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc`), never run.
- Windows 7/8/8.1: `scripts/build-windows-legacy.sh [--with-advanced] [--out DIR]`
  (`--help` for all options). It cross-compiles to `x86_64-win7-windows-gnu` with
  `-Zbuild-std`, uses the `simplified-only` feature by default (no advanced mode, no mode
  switch) and fails if the .exe imports a Windows 10-only function: fix that, don't
  skip it with `--no-audit`. Needs `brew install mingw-w64` and
  `rustup component add rust-src`; ask before installing them. The .exe needs the UCRT
  (KB2999226 on 8.1) and has not been run on Windows 7-8.1 (docs/PLATFORM_SUPPORT.md).
- Touching the mode switch or settings? Also run clippy and tests with
  `-p cdch-research-studio --features simplified-only`.

## Docs
docs/IMPLEMENTATION_REPORT.md (state, evidence, open items), docs/TESTING.md,
docs/PLATFORM_SUPPORT.md, docs/DATA_FORMATS.md, docs/adr/.
