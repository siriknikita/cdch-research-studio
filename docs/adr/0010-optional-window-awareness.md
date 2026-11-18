# ADR 0010: Optional Windows window awareness for presentations

**Status:** accepted as experimental (2026-11-18)

**Context.** The intended user presents through video calls whose toolbars can cover parts
of the screen.

**Problem.** Can the Studio keep its navigation usable when other windows overlap it,
without intruding on the conferencing application?

**Decision.** Presentation mode and a manual "navigation on the right" option solve the
problem without any OS integration and are the primary mechanism. In addition, an
**optional, off-by-default** Windows-only feature checks every 2 s which visible top-level
windows of other processes overlap the navigation edge (`EnumWindows`,
`DWMWA_CLOAKED`, `DWMWA_EXTENDED_FRAME_BOUNDS`) and moves the Studio's own navigation to the
clearer side (threshold 30 %, hysteresis 10 %). Only geometry, class names and executable
names are read: no titles, contents, participants or messages. No other window is modified;
nothing is injected.

**Alternatives considered.** Detecting Zoom specifically (fragile, intrusive, unnecessary);
moving or resizing other windows (not ours to change); macOS `CGWindowList` (needs Screen
Recording permission for some data; not implemented).

**Consequences.** Works only for overlays that are real top-level windows. False positives
for transparent windows, false negatives for compositor-drawn controls (documented in
docs/PLATFORM_SUPPORT.md). The geometry is unit-tested; the Win32 code is type-checked but
has never run.

**Risks and trade-offs.** Periodic enumeration costs little (a few hundred windows every
2 s) and stops when the option is off. The core application does not depend on this crate's
results.
