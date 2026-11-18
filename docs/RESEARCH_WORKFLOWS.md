# Research workflows

The Studio is an instrument: each number it shows can be exported, traced to the exact
Ferris commit, and reproduced. These workflows show how to keep it that way.

## 1. A reproducible single-image measurement

1. Open the image (screen 01). Note the size line: it is what CDCH sees.
2. Choose the centre deliberately. **Archived centre** matches the archived study and
   the Ferris default; **Image centre** matches the original tool's button.
3. Choose the angle step; 1° (360 rays) is the archived protocol.
4. **Export results…**. Keep the source image together with the export folder: the
   manifest identifies it by SHA-256, not by path.

To reproduce later with any other Ferris consumer (Python, CLI or Rust), use the
manifest's `configuration.center`, `angle_step_deg`, `image.alpha_policy` and
`image.preprocess`, and Ferris at `provenance.ferris_commit`. The matrix must be
bit-identical; compare `cdch_matrix.npy` byte for byte.

## 2. Comparing two images

Decide which question you are asking:

* **"Where do the pixels differ?"** Use screen 02. The answer depends on the measure
  (luminance, mean RGB, one channel) and the tolerance. State both.
* **"How do the CDCH descriptors differ?"** Use screen 03. The answer depends on the
  centre rule, the angle step and the preprocessing. The metrics summarize Δ = F_B − F_A.

Both screens refuse to proceed silently in ambiguous situations: different sizes on
screen 02 require an explicit alignment choice; different angle steps on screen 03 are
impossible by construction (one step is used for both images).

## 3. Reproducing a Workbench result

| Workbench setting | Studio setting |
|---|---|
| Screen 01 (image wider or taller than 500 px) | Screen 01 → Preprocessing "Fit within 500 × 500" |
| Screen 01 centre fields | Centre X / Y (same pixel coordinates) |
| Screen 02, grayscale on / off | Measure "Luminance (Rec. 601)" / "Mean of R, G, B differences" |
| Screen 02, automatic resize | "If the sizes differ" → resize B to A (or A to B) |
| Screen 03 | Screen 03 → Preprocessing "Resize both to 256 × 256", centre "archived" (= 128, 128 for 256²) |

Expected agreement, **verified** with `scripts/crosscheck_workbench.mjs` on a 256 × 256
pair (`docs/evidence/`): screen-03 fractions are identical, and matrices, MAE, RMSE and
max |Δ| agree within the Workbench's float32 rounding (≤ 3·10⁻⁸ absolute). Expected but
**not bit-exact**:

* Resized inputs: the Studio resizes with a bilinear (triangle) filter; browsers and
  Pillow use their own filters, so resized pixels differ slightly.
* Screen-02 values: the Workbench computes in float32, the Studio in float64; pixels
  within ~10⁻⁵ of the tolerance may be classified differently.
* The Workbench's single-image picture blurs each column with its neighbours for display;
  the Studio shows the unblurred values.

## 4. Batch experiments and machine learning

The Studio is interactive. For batch work, use Ferris directly:

* Rust: `ferris_cdch::Analyzer` shared across threads (Ferris `docs/API.md`).
* Python: the `cdch_ferris` bindings (`batch_cdch`, `batch_features`) in the Ferris repository.
* The Studio's NumPy exports (`cdch_matrix.npy`, `cdch_delta.npy`, `signed_difference.npy`)
  load directly as tensors: `torch.from_numpy(numpy.load("cdch_matrix.npy"))`.

The desktop application has no machine-learning dependency, and none is needed for
these exports.

## 5. What an export does not prove

An export is reproducible only together with its source images (verify their SHA-256),
the recorded preprocessing and alpha policy, and the Ferris commit. Faster computation
does not change what CDCH can or cannot detect; performance and scientific conclusions
must be reported separately.
