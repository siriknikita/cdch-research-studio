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
Xvfb with screenshots) and package on GitHub-hosted Ubuntu, macOS and Windows runners. It
has **not run**: the repository has no remote yet, and CI also needs the Ferris tag on the
Ferris remote plus a read token (`FERRIS_READ_TOKEN`).

A build for one operating system does not run on another; each platform needs its own
binary.

## Runtime requirements

| Platform | Requirements |
|---|---|
| macOS | 11.0 or newer. Unsigned bundles are blocked by Gatekeeper on first launch: right-click → Open, or `xattr -dr com.apple.quarantine "CDCH Research Studio.app"`. |
| Windows | Windows 10 or newer; no runtime installation expected (Slint links statically). OpenGL is used by the default renderer; very old GPUs/drivers may need the software renderer (`SLINT_BACKEND=winit-software`). |
| Linux | X11 or Wayland session; libraries `libgtk-3-0` (file dialogs), `libxkbcommon0`, `libfontconfig1`, OpenGL (Mesa). |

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
