# Simplified mode: equivalence with the Workbench in a browser (2026-11-19)

Reference: `CDCH_Workbench_Clean.html`, served from `127.0.0.1` and opened in Chrome
(macOS 27.2.1 arm64). The Studio's outputs were produced by `crates/studio-core/src/workbench.rs`
(examples `wb_canvas`, `wb_diff`, `wb_pair`) and by the simplified interface itself. The
inputs were the two example images next to the HTML file. Their licence is unknown, so they
are not in this repository and the comparison images are not committed either. The
automated tests use synthetic images instead.

| Screen | What was compared | Result |
|---|---|---|
| 01 CDCH image | `drawCumulativeHistogramColumns` canvas (480 × 400), centre 128/128, step 1° | gradient columns within 1 grey level at every pixel (89 % identical; canvas gradient interpolation); the axis-label digit boxes are identical |
| 02 Image difference | statistics text, positive/negative histogram arrays, cumulative arrays (mean RGB, tolerance 3, bin 7; grayscale, tolerance 3 %, bin 4) | arrays exactly equal; text identical, e.g. `Червоних (A > B): 2 146 (3.27%)` |
| 02 Image difference | Chart.js layout (category axis, autoskip 16/64 and 32/64, nice ticks, bar width, spline tension 0.15) | same tick values, labels and positions; the bars render slightly darker than in Chart.js |
| 03 CDCH difference | `cdch_difference_stats.json` (16,247 bytes), `cdch_difference_signed.csv` (1,048,452 bytes) | byte-identical |
| 03 CDCH difference | `cdch_difference_signed.png` | 0 differing values |
| 03 CDCH difference | metric tiles | identical: MAE 0.037164, RMSE 0.066434, max abs Δ 0.343949, 65.28 % |

Replicated JavaScript and Python semantics: `Math.round`, `parseInt`, `Number`, `toFixed`
(including `-0.0000`), `Number.prototype.toString`, Python `{:,}` grouping with a space,
Python banker's rounding, float32 arithmetic for the pixel difference, Float32Array
storage of the CDFs, and `alert()` texts.
