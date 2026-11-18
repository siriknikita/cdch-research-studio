# ADR 0005: Preserve mathematical equivalence; never transform silently

**Status:** accepted (2026-11-18)

**Context.** Researchers will compare Studio results with Workbench results, the archived
study and other Ferris consumers.

**Decision.**
1. All CDCH values come from Ferris, which is bitwise equal to `ip-1.js` (Ferris ADR 0005).
2. Every transformation between the file and Ferris (alpha handling, resizing, cropping) is
   an explicit user choice, shown on screen and recorded in exports. Defaults transform
   nothing.
3. Where the Workbench deviated from the canonical algorithm for display or storage
   (float32 storage, 0 for empty rays, column blur), the Studio follows the canonical
   values and documents the difference (docs/DATA_FORMATS.md).
4. The Workbench's own definitions are kept for derived statistics (Δ = B − A, the 1e-7
   threshold, mean |Δ| by angle and intensity, pixel-difference histograms), and verified
   against its JavaScript (docs/evidence).

**Alternatives considered.** Reproducing browser canvas resampling (unspecified and
browser-dependent); always resizing to 256² like the Workbench (silently changes inputs).

**Consequences.** Results on original pixels may differ from the Workbench where the
Workbench resized; the Workbench protocol remains one click away.

**Risks and trade-offs.** Two operand orders coexist (pixels A − B, CDCH B − A), inherited
from the Workbench; every label, legend and export states the order explicitly.
