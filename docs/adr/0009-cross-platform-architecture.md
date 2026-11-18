# ADR 0009: Cross-platform architecture

**Status:** accepted (2026-11-18)

**Decision.** Use only cross-platform crates (Slint with winit, `image`, `rfd`, `dirs`,
`serde`, `sha2`). Keep platform-specific code in one optional crate (`window-awareness`)
behind `cfg(windows)`, with a portable trait and pure geometry that is tested everywhere.
Ferris contains no platform code. Use the Fluent style on all platforms for a consistent
interface. Build and test per platform in CI; package per platform with cargo-packager.

**Alternatives considered.** Platform-native toolkits per OS (three UIs); the Slint `native`
(Qt) style (needs Qt at runtime).

**Consequences.** Linux needs GTK 3 for file dialogs (rfd's default backend).
Verification status differs per platform (docs/PLATFORM_SUPPORT.md): only macOS arm64 has
been run; Windows has been type-checked.

**Risks and trade-offs.** OpenGL availability on old Windows machines; mitigated by Slint's
software renderer (`SLINT_BACKEND=winit-software`), which is untested here.
