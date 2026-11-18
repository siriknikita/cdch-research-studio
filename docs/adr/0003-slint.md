# ADR 0003: Slint for the user interface

**Status:** accepted (2026-11-18)

**Context.** A Rust GUI toolkit was needed for a desktop tool on Windows, macOS and Linux,
with custom visualizations, accessibility and testability.

**Decision.** Slint 1.19 (Fluent style on all platforms, winit backend, FemtoVG renderer),
used under the **Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0**.
Its attribution requirement is met by the `AboutSlint` widget on the Settings & about
screen. The Studio's own code is MIT OR Apache-2.0.

**Alternatives considered.** egui (immediate mode, simpler, but weaker accessibility and a
look less suited to a polished instrument); iced (younger widget set); GTK/Qt bindings
(system libraries, C/C++ build complexity); Tauri (WebView, see ADR 0002).

**Rationale.** Declarative markup separates presentation from Rust logic; standard
widgets support keyboard focus and an accessibility tree; an official testing backend
(`i-slint-backend-testing`) drives the real interface in tests; static linking yields a
single executable; `Window::take_snapshot` enables screenshot verification.

**Consequences.** Rust ≥ 1.95 (pinned 1.100.0). Charts are drawn with `Path` elements from
SVG path data generated in Rust. File drag and drop is not available in this Slint version.

**Licence notes (not legal advice).** The royalty-free licence covers desktop applications,
not embedded systems; Slint may not be distributed on its own, and an application may not
expose Slint's APIs. GPLv3 and a commercial licence are the alternatives. Review the
current terms before distribution.

**Risks and trade-offs.** Slint's testing APIs (`ElementHandle`) need debug info compiled
in (enabled for non-release builds only) and are not 1.0-stable.
