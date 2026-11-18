# ADR 0007: A separate image-difference engine, independent of CDCH

**Status:** accepted (2026-11-18)

**Context.** The Workbench's second screen compares images pixel by pixel; its third
compares CDCH descriptors. Users can confuse the two.

**Decision.** Pixel differences live in their own crate, `image-diff`, which does not
depend on Ferris. Ferris does not contain image-difference code. The interface labels the
screens "Image difference" (pixels) and "CDCH comparison" (descriptors) and states it on
each screen.

**Details.** `D = I_A − I_B` for a named measure (Rec. 601 luminance by default, mean RGB
difference, or one channel), computed in binary64; strict tolerance (`|D| > t`); positive
and negative pixels separated **before** magnitudes are binned; NumPy-compatible bins;
fractions of all pixels; cumulative curves per sign; explicit alignment only. Visualization
is a separate function that never changes the data.

**Alternatives considered.** Adding difference functions to Ferris (would blur Ferris's
purpose and versioning contract); keeping the Workbench's Python code (needs Python at runtime).

**Consequences.** The engine is pure and dependency-free, and is tested on its own
(15 tests).

**Risks and trade-offs.** float64 instead of the Workbench's float32 can classify pixels
within ~1e-5 of the tolerance differently (documented).
