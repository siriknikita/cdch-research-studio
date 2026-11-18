# Data formats

Every **Export results…** creates a new folder `cdch_<kind>_<YYYYMMDD-HHMMSS>` (suffix
`_2`, `_3`, … if needed) inside the folder you choose. Nothing is overwritten. All files
are listed with their size and SHA-256 in the folder's `manifest.json`.

Numbers in CSV files use the shortest decimal that parses back to the identical IEEE
binary64 value (lossless); `NaN` marks an empty ray. NumPy files are format version 1.0,
little-endian, C order, and load with `numpy.load(path)`; in PyTorch use
`torch.from_numpy(numpy.load(path))`.

## Common: `manifest.json`

| Field | Meaning |
|---|---|
| `provenance.schema` | `cdch-research-studio/export/1` |
| `provenance.application_version`, `application_revision` | Studio version and Git revision (`-modified` if built from uncommitted sources) |
| `provenance.ferris_version`, `ferris_source`, `ferris_commit` | Ferris version, Git URL with tag, exact commit |
| `provenance.canonical_cdch_sha256` | SHA-256 of the canonical `ip-1.js` that Ferris reproduces |
| `provenance.platform`, `created_utc` | e.g. `macos-aarch64`, RFC 3339 time |
| `image` / `images.A`, `images.B` | `file_name` (null if disabled in Settings), `file_sha256`, `format`, `source_color`, `source_bits_per_channel`, `has_alpha`, `fully_opaque`, `source_size`; for CDCH: `analysed_size`, `preprocess`, `preprocess_description`, `alpha_policy` |
| `configuration` | parameters of the analysis (below) |
| `semantics` | the definitions of the exported quantities, in words |
| `reproducibility` | what is needed to reproduce the result |
| `files` | `name`, `description`, `bytes`, `sha256` of every other file |

No absolute paths, user names or host names are written.

## Single-image CDCH (`cdch_single_*`)

| File | Content |
|---|---|
| `cdch_matrix.csv` | header `angle_deg,ray_length,F_0,…,F_255`; one row per ray |
| `cdch_counts.csv` | header `angle_deg,ray_length,count_0,…,count_255` |
| `cdch_matrix.npy` | float64 `(rays, 256)` |
| `cdch_counts.npy` | uint32 `(rays, 256)` |
| `ray_lengths.npy` | uint32 `(rays,)` |
| `cdch_map.png` | `rays × 256` px; x = ray, y = intensity (0 at the bottom), grey = round(255 F) |

`configuration`: `angle_step_deg`, `rays`, `center_mode` (text), `center` `[x, y]`
(resolved, in analysed-image pixels). `summary`: `rays`, `total_samples`,
`min_ray_length`, `max_ray_length`, `empty_rays`.

Definition: ray *i* has angle *i*·step (0° up, clockwise); `F[i][b] = (counts[i][0] + … +
counts[i][b]) / ray_length[i]`. See Ferris `docs/MATHEMATICAL_COMPATIBILITY.md`.

## Image difference (`cdch_difference_*`)

| File | Content |
|---|---|
| `signed_difference.npy` | float64 `(height, width)`: D = I_A − I_B |
| `difference_histograms.csv` | `bin_low, bin_high, bin_center, positive_count, positive_fraction_of_all, negative_count, negative_fraction_of_all, absolute_count, cumulative_positive, cumulative_negative` |
| `difference_map.png` | the map as displayed (style and scale in the manifest) |

`configuration`: `operand_order` (`D = I_A - I_B`), `measure` (`luminance_rec601`,
`mean_rgb`, `channel_red|green|blue`), `measure_formula`, `tolerance_levels`,
`tolerance_as_entered`, `bin_width_levels`, `alignment` (`require_equal`,
`resize_b_to_a`, `resize_a_to_b`, `crop_to_common_top_left`), `alignment_note`,
`alpha_policy`, `compared_size`, `render_style`, `render_scale`. `statistics`: counts and
fractions of positive / negative / unchanged pixels, `mean_signed`, `mean_abs`, `rms`,
`max_positive`, `min_negative`.

Definitions: positive ⇔ D > t; negative ⇔ D < −t; unchanged ⇔ |D| ≤ t. Bins are
`[e_k, e_{k+1})` over |D| with edges 0, w, 2w, …, 256. `*_fraction_of_all` divides by all
pixels; `cumulative_*` divides the running count by the number of pixels of that class
(and is 0 throughout if there are none). The absolute values |D| are `abs()` of the
signed array; they are not stored separately.

## CDCH comparison (`cdch_comparison_*`)

| File | Content |
|---|---|
| `cdch_delta_signed.csv` | Δ = F_B − F_A; header `angle_deg,intensity_0,…,intensity_255` (the Workbench's layout, but lossless instead of 8 decimals) |
| `cdch_a.npy`, `cdch_b.npy`, `cdch_delta.npy` | float64 `(rays, 256)` |
| `delta_distribution.csv` | `delta_low,delta_high,count,cumulative_fraction`; 100 equal bins on [−1, 1] |
| `cdch_delta_map.png`, `cdch_abs_delta_map.png`, `cdch_a_map.png`, `cdch_b_map.png` | maps (Δ: white 0, red > 0, blue < 0, scaled by max \|Δ\|) |

`configuration`: `operand_order`, and per image `angle_step_deg`, `rays`, `center_mode`,
`center`. `metrics`: `mae`, `rmse`, `max_abs`, `mean_signed`, `nonzero_fraction`,
`positive_fraction`, `negative_fraction` (threshold `nonzero_threshold = 1e-7`, as in the
Workbench), `samples`, `nan_cells`, `rays`. Arrays `mean_abs_by_angle` (per ray, over 256
bins) and `mean_abs_by_intensity` (per bin, over rays).

## Differences from the Workbench's exports

| Workbench | Studio |
|---|---|
| `cdch_difference_stats.json` with `mae`, `rmse`, `maxAbs`, `nonzeroFraction`, …, `byAngle`, `byIntensity` | `manifest.json` → `metrics`, `mean_abs_by_angle`, `mean_abs_by_intensity` (same definitions; values agree within float32 rounding, docs/evidence) |
| `cdch_difference_signed.csv`, 8 decimals | `cdch_delta_signed.csv`, lossless |
| CDF stored as `Float32Array`; empty rays 0 | binary64; empty rays `NaN` and excluded from metrics (`nan_cells`) |
| `histogram_image.png` (blurred display) | `cdch_map.png` (unblurred values) |

## Settings file

`settings.json` in the configuration folder (`~/Library/Application Support/cdch-research-studio`
on macOS, `%APPDATA%\cdch-research-studio` on Windows, `~/.config/cdch-research-studio` on
Linux; overridable with `CDCH_STUDIO_CONFIG_DIR`) holds theme, layout and last parameters
only: no image paths, no personal data. Unknown or out-of-range values fall back to
defaults; an unreadable file is renamed `settings.json.corrupt`.
