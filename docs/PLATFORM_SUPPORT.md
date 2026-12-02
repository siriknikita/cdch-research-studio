# Platform support

The Studio uses only cross-platform Rust and Slint APIs, plus `rfd` for native file
dialogs and `dirs` for the configuration folder. The only platform-specific module is the
optional Windows window-geometry reader (`crates/window-awareness`), compiled only on
Windows.

## Status (2026-11-18)

| Target | Built | Tests run | GUI run | Package | Status |
|---|---|---|---|---|---|
| macOS arm64 (Apple Silicon) | yes | **yes**: all unit, integration and interface tests | **yes**: screenshots at several sizes; release and bundled binaries | `.app` and `.dmg` built and smoke-tested (unsigned) | **verified** |
| macOS x86_64 | yes (cross-compiled on arm64, links) | no | no (Rosetta not installed on the build machine) | not built | compiles only |
| Windows x86_64 (MSVC) | `cargo check` + `clippy -D warnings` of the whole workspace incl. tests, cross-target from macOS | no | no | NSIS config only | **type-checked, never run** |
| Linux x86_64 | no (cross-check needs a target sysroot for fontconfig) | no | no | deb / AppImage config only | **unverified** |

CI (`.github/workflows/ci.yml`) is configured to test, build, smoke-test (Linux also under
Xvfb with screenshots) and package on GitHub-hosted Ubuntu, macOS and Windows runners.
Results of its runs are recorded in docs/IMPLEMENTATION_REPORT.md §19.

A build for one operating system does not run on another; each platform needs its own
binary.

## Runtime requirements

| Platform | Requirements |
|---|---|
| macOS | 11.0 or newer. Unsigned bundles are blocked by Gatekeeper on first launch: right-click → Open, or `xattr -dr com.apple.quarantine "CDCH Research Studio.app"`. |
| Windows | Windows 10 or newer; no runtime installation expected (Slint links statically). OpenGL is used by the default renderer; very old GPUs/drivers may need the software renderer (`SLINT_BACKEND=winit-software`). |
| Linux | X11 or Wayland session; libraries `libgtk-3-0` (file dialogs), `libxkbcommon0`, `libfontconfig1`, OpenGL (Mesa). |

## Windows 7, 8 and 8.1 (experimental)

The standard Windows target requires Windows 10 (Rust 1.78 and later). For Windows 7–8.1
the Studio can be cross-compiled from macOS to the tier-3 target `x86_64-win7-windows-gnu`
with mingw-w64 (`brew install mingw-w64`) and `rust-src` for the pinned toolchain
(`rustup component add rust-src`). `scripts/build-windows-legacy.sh` does the whole build
and by default enables the `simplified-only` feature (no advanced interface):

```sh
scripts/build-windows-legacy.sh                   # simplified screens only, release
scripts/build-windows-legacy.sh --with-advanced   # keep the advanced interface
scripts/build-windows-legacy.sh --out ~/Downloads # also copy the .exe there
```

Other options: `--features LIST`, `--debug`, `--no-audit`; see `--help`.

The result is a single `.exe` with the GCC runtime linked in. It imports only functions
that exist on Windows 8 (checked with `x86_64-w64-mingw32-objdump -p`), but it links
against the Universal C Runtime, which Windows 8.1 has only with update KB2999226 (or a
Visual C++ 2015+ redistributable). The build has **not been run on Windows 7–8.1**.

## Windows-specific feature: window awareness (optional)

`window-awareness` enumerates visible top-level windows of other processes with
`EnumWindows`, skips cloaked (`DWMWA_CLOAKED`) and minimized windows, reads visible
bounds with `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)` (fallback
`GetWindowRect`), and records only the class name and the executable name. It never reads
titles or contents, never injects code and never changes other windows. The Studio uses
it only to move **its own** navigation when the experimental option is enabled.

Limitations:

* Meeting toolbars are not guaranteed to be separate top-level windows; controls drawn
  inside a full-screen meeting window or by the compositor are invisible to this method.
* The result is purely geometric: transparent or click-through windows count as
  obstructions (false positives), and anything that is not a window is missed (false
  negatives).
* Bounds are physical pixels of the virtual desktop; correct values need per-monitor DPI
  awareness (Slint's winit backend enables it). Mixed-DPI multi-monitor setups have not
  been tested.
* No special permission is required on Windows. On macOS, an equivalent
  (`CGWindowListCopyWindowInfo`) would need the Screen Recording permission for some
  attributes, which is why it is not implemented there.
* The code is type-checked for `x86_64-pc-windows-msvc` but has **never been executed**.

## Planned / not implemented

* Code signing and notarization (macOS), Authenticode signing (Windows).
* A universal (arm64 + x86_64) macOS build.
* Linux Flatpak packaging.
