//! CDCH analyses. All CDCH values come from Ferris; this module only orchestrates
//! inputs and derives comparison statistics from Ferris results.

use std::time::Instant;

use ferris_cdch::{Analyzer, CdchConfig, CdchResult, CenterSpec, INTENSITY_BINS};
use serde::{Deserialize, Serialize};

use crate::prepare::PreparedImage;

/// How the ray centre is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CenterMode {
    /// `(w // 2, h // 2)`: the archived research protocol (default).
    #[default]
    Archived,
    /// `(w / 2, h / 2)`: the "image centre" button of the original tool.
    Midpoint,
    /// A user-selected point in the prepared image's pixel coordinates.
    Explicit {
        /// x (pixels, to the right).
        x: f64,
        /// y (pixels, downward).
        y: f64,
    },
    /// The same position relative to the image size as `(x, y)` in a reference image
    /// of size `ref_w × ref_h`: `x' = round_half_up(W * x / ref_w)` clamped to
    /// `0..W-1` (likewise for y). Mirrors the Workbench option "same relative centre as
    /// screen 01".
    Relative {
        /// Reference x.
        x: f64,
        /// Reference y.
        y: f64,
        /// Reference width.
        ref_w: usize,
        /// Reference height.
        ref_h: usize,
    },
}

impl CenterMode {
    /// The Ferris centre specification for an image of `w × h`.
    pub fn to_spec(self, w: usize, h: usize) -> CenterSpec {
        match self {
            CenterMode::Archived => CenterSpec::Archived,
            CenterMode::Midpoint => CenterSpec::Midpoint,
            CenterMode::Explicit { x, y } => CenterSpec::Explicit { x, y },
            CenterMode::Relative { x, y, ref_w, ref_h } => {
                let map = |v: f64, from: usize, to: usize| {
                    let scaled = (to as f64 * v / from.max(1) as f64 + 0.5).floor();
                    scaled.clamp(0.0, to.saturating_sub(1) as f64)
                };
                CenterSpec::Explicit {
                    x: map(x, ref_w, w),
                    y: map(y, ref_h, h),
                }
            }
        }
    }

    /// Short description for the interface and exports.
    pub fn describe(self) -> String {
        match self {
            CenterMode::Archived => "archived protocol (w // 2, h // 2)".into(),
            CenterMode::Midpoint => "image midpoint (w / 2, h / 2)".into(),
            CenterMode::Explicit { x, y } => format!("explicit ({x}, {y})"),
            CenterMode::Relative { x, y, ref_w, ref_h } => {
                format!("relative to ({x}, {y}) in a {ref_w} × {ref_h} image")
            }
        }
    }
}

/// Inclusive validity range of an explicit centre so that every ray is non-empty:
/// the rounded centre must be a pixel, i.e. `-0.5 <= x < w - 0.5` (JavaScript
/// `Math.round` maps `-0.5` to `-0`, which is inside).
pub fn center_is_inside(x: f64, y: f64, w: usize, h: usize) -> bool {
    x.is_finite()
        && y.is_finite()
        && x >= -0.5
        && y >= -0.5
        && x < w as f64 - 0.5
        && y < h as f64 - 0.5
}

/// A completed single-image analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct SingleAnalysis {
    /// The Ferris result.
    pub result: CdchResult,
    /// The configuration passed to Ferris.
    pub config: CdchConfig,
    /// How the centre was chosen.
    pub center_mode: CenterMode,
    /// Wall-clock time of the Ferris call (microseconds).
    pub compute_micros: u64,
}

/// Run Ferris on a prepared image.
pub fn analyze_single(
    analyzer: &Analyzer,
    image: &PreparedImage,
    center_mode: CenterMode,
    angle_step: u32,
) -> Result<SingleAnalysis, ferris_cdch::FerrisError> {
    let (w, h) = (image.rgb.width(), image.rgb.height());
    let config = CdchConfig {
        center: center_mode.to_spec(w, h),
        angle_step,
    };
    let t0 = Instant::now();
    let result = analyzer.compute(&image.rgb.view(), &config)?;
    Ok(SingleAnalysis {
        result,
        config,
        center_mode,
        compute_micros: t0.elapsed().as_micros() as u64,
    })
}

/// Threshold below which a CDCH difference counts as zero in the fraction metrics.
/// Kept from the Workbench (`|d| > 1e-7`) for comparability of reported fractions.
pub const NONZERO_THRESHOLD: f64 = 1e-7;

/// Number of bins of the Δ distribution over `[-1, 1]`.
pub const DELTA_BINS: usize = 100;

/// Summary metrics of `Δ = B - A` over all finite matrix cells.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ComparisonMetrics {
    /// Mean absolute difference.
    pub mae: f64,
    /// Root mean square difference.
    pub rmse: f64,
    /// Largest `|Δ|`.
    pub max_abs: f64,
    /// Mean signed difference.
    pub mean_signed: f64,
    /// Fraction of cells with `|Δ| > 1e-7`.
    pub nonzero_fraction: f64,
    /// Fraction of cells with `Δ > 1e-7` (B's CDF above A's).
    pub positive_fraction: f64,
    /// Fraction of cells with `Δ < -1e-7` (B's CDF below A's).
    pub negative_fraction: f64,
    /// Number of finite cells the metrics are computed over.
    pub samples: u64,
    /// Number of cells excluded because A or B is `NaN` (empty rays).
    pub nan_cells: u64,
    /// Number of rays.
    pub rays: usize,
}

/// CDCH comparison of two images under the same configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct CdchComparison {
    /// CDCH of A.
    pub a: SingleAnalysis,
    /// CDCH of B.
    pub b: SingleAnalysis,
    /// `Δ = F_B - F_A`, row-major `rays × 256` (operand order B minus A, as in the
    /// Workbench CDCH-difference screen).
    pub delta: Vec<f64>,
    /// Summary metrics.
    pub metrics: ComparisonMetrics,
    /// Mean `|Δ|` per ray (over the 256 intensity bins).
    pub mean_abs_by_angle: Vec<f64>,
    /// Mean `|Δ|` per intensity bin (over the rays).
    pub mean_abs_by_intensity: Vec<f64>,
    /// Counts of `Δ` over [`DELTA_BINS`] equal bins on `[-1, 1]` (last bin closed).
    pub delta_histogram: Vec<u64>,
}

impl CdchComparison {
    /// Bin edges of [`Self::delta_histogram`].
    pub fn delta_edges() -> Vec<f64> {
        (0..=DELTA_BINS)
            .map(|k| -1.0 + 2.0 * k as f64 / DELTA_BINS as f64)
            .collect()
    }
}

/// Why two CDCH results cannot be compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomparableError(pub String);

impl std::fmt::Display for IncomparableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for IncomparableError {}

/// Compare two analyses that used the same angle step.
pub fn compare_cdch(
    a: SingleAnalysis,
    b: SingleAnalysis,
) -> Result<CdchComparison, IncomparableError> {
    let (ra, rb) = (&a.result, &b.result);
    if ra.n_rays() != rb.n_rays() || a.config.angle_step != b.config.angle_step {
        return Err(IncomparableError(format!(
            "A has {} rays (step {}°) and B has {} rays (step {}°); both must use the same angle step",
            ra.n_rays(),
            a.config.angle_step,
            rb.n_rays(),
            b.config.angle_step
        )));
    }
    let rays = ra.n_rays();
    let (ma, mb) = (ra.matrix().as_slice(), rb.matrix().as_slice());
    let mut delta = Vec::with_capacity(ma.len());
    let (mut sum_abs, mut sum, mut sum_sq, mut max_abs) = (0f64, 0f64, 0f64, 0f64);
    let (mut n, mut nan, mut pos, mut neg, mut nonzero) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut by_angle = vec![0f64; rays];
    let mut by_angle_n = vec![0u64; rays];
    let mut by_int = vec![0f64; INTENSITY_BINS];
    let mut by_int_n = vec![0u64; INTENSITY_BINS];
    let mut hist = vec![0u64; DELTA_BINS];
    for i in 0..rays {
        for v in 0..INTENSITY_BINS {
            let d = mb[i * INTENSITY_BINS + v] - ma[i * INTENSITY_BINS + v];
            delta.push(d);
            if !d.is_finite() {
                nan += 1;
                continue;
            }
            let m = d.abs();
            n += 1;
            sum_abs += m;
            sum += d;
            sum_sq += d * d;
            max_abs = max_abs.max(m);
            by_angle[i] += m;
            by_angle_n[i] += 1;
            by_int[v] += m;
            by_int_n[v] += 1;
            if d > NONZERO_THRESHOLD {
                pos += 1;
                nonzero += 1;
            } else if d < -NONZERO_THRESHOLD {
                neg += 1;
                nonzero += 1;
            }
            // CDF values lie in [0, 1], so d in [-1, 1].
            let k = (((d + 1.0) / 2.0 * DELTA_BINS as f64).floor() as usize).min(DELTA_BINS - 1);
            hist[k] += 1;
        }
    }
    let mean = |s: f64, c: u64| if c == 0 { f64::NAN } else { s / c as f64 };
    let metrics = ComparisonMetrics {
        mae: mean(sum_abs, n),
        rmse: mean(sum_sq, n).sqrt(),
        max_abs,
        mean_signed: mean(sum, n),
        nonzero_fraction: mean(nonzero as f64, n),
        positive_fraction: mean(pos as f64, n),
        negative_fraction: mean(neg as f64, n),
        samples: n,
        nan_cells: nan,
        rays,
    };
    let mean_abs_by_angle = by_angle
        .iter()
        .zip(&by_angle_n)
        .map(|(&s, &c)| mean(s, c))
        .collect();
    let mean_abs_by_intensity = by_int
        .iter()
        .zip(&by_int_n)
        .map(|(&s, &c)| mean(s, c))
        .collect();
    Ok(CdchComparison {
        a,
        b,
        delta,
        metrics,
        mean_abs_by_angle,
        mean_abs_by_intensity,
        delta_histogram: hist,
    })
}
