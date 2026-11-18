//! # image-diff — signed pixel differences
//!
//! The pixel-difference analysis of CDCH Research Studio, kept separate from the
//! CDCH algorithm (which lives in Ferris). It reproduces the definitions of the
//! "image difference" screen of the original CDCH Workbench (`compute_and_render`
//! and `build_charts` in `CDCH_Workbench_Clean.html`) and makes each quantity
//! explicit and testable.
//!
//! ## Definitions
//!
//! For two equally sized 8-bit RGB images `A` and `B`, the **signed difference** of
//! pixel `p` is
//!
//! ```text
//! D(p) = I_A(p) - I_B(p)            (operand order: A minus B)
//! ```
//!
//! where `I` is the selected [`Measure`] evaluated in IEEE binary64:
//!
//! | Measure | `I(p)` |
//! |---|---|
//! | [`Measure::Luminance601`] (default, Workbench "grayscale") | `0.299 R + 0.587 G + 0.114 B` |
//! | [`Measure::MeanRgb`] (Workbench with "grayscale" off) | `D = ((R_A-R_B) + (G_A-G_B) + (B_A-B_B)) / 3` |
//! | [`Measure::Channel`] | one of `R`, `G`, `B` |
//!
//! `D > 0` means `A` is brighter under the measure (drawn **red**), `D < 0` means `B`
//! is brighter (drawn **blue**). With tolerance `t >= 0` (in measure levels), a pixel
//! is *positive* if `D > t`, *negative* if `D < -t`, and *unchanged* otherwise
//! (`|D| <= t`).
//!
//! Histograms are over the magnitude `|D|` on bins `[k*w, (k+1)*w)` for bin width `w`,
//! with edges `0, w, 2w, ...` and a final edge of 256 (NumPy `np.histogram` semantics,
//! as in the Workbench). The positive (negative) histogram counts positive (negative)
//! pixels only. Fractions are relative to **all** pixels; the cumulative curves are
//! normalized by the number of pixels **of their own sign**, so each ends at 1 when
//! that sign occurs (and stays 0 otherwise).
//!
//! The sign of `D` is never discarded before the statistics are formed: positive and
//! negative pixels are separated first, and only then is the magnitude binned.

#![forbid(unsafe_code)]

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod render;

/// Upper edge of the magnitude histograms. `|D| <= 255` for every measure.
pub const MAGNITUDE_LIMIT: u32 = 256;

/// Errors of the difference engine.
#[derive(Debug, Clone, PartialEq)]
pub enum DiffError {
    /// The two images have different sizes. The engine never resizes implicitly.
    DimensionMismatch {
        /// `(width, height)` of A.
        a: (usize, usize),
        /// `(width, height)` of B.
        b: (usize, usize),
    },
    /// A buffer does not match its declared size, or the image is empty.
    InvalidImage(String),
    /// Tolerance must be finite and within `0..=255` levels.
    Tolerance(f64),
    /// Bin width must be within `1..=256`.
    BinWidth(u32),
    /// The computation was cancelled.
    Cancelled,
}

impl fmt::Display for DiffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiffError::DimensionMismatch { a, b } => write!(
                f,
                "images differ in size: A is {}x{}, B is {}x{}",
                a.0, a.1, b.0, b.1
            ),
            DiffError::InvalidImage(why) => write!(f, "invalid image: {why}"),
            DiffError::Tolerance(t) => write!(f, "tolerance {t} is outside 0..=255 levels"),
            DiffError::BinWidth(w) => write!(f, "bin width {w} is outside 1..=256"),
            DiffError::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for DiffError {}

/// A borrowed, tightly packed 8-bit RGB image.
#[derive(Clone, Copy, Debug)]
pub struct RgbPlane<'a> {
    width: usize,
    height: usize,
    data: &'a [u8],
}

impl<'a> RgbPlane<'a> {
    /// Borrow `width * height * 3` bytes (R, G, B per pixel, row-major).
    pub fn new(width: usize, height: usize, data: &'a [u8]) -> Result<Self, DiffError> {
        if width == 0 || height == 0 {
            return Err(DiffError::InvalidImage(format!(
                "{width}x{height} has no pixels"
            )));
        }
        let expected = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(3))
            .ok_or_else(|| DiffError::InvalidImage("size overflows".into()))?;
        if data.len() != expected {
            return Err(DiffError::InvalidImage(format!(
                "buffer has {} bytes, expected {expected}",
                data.len()
            )));
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }
    /// Width in pixels.
    pub fn width(&self) -> usize {
        self.width
    }
    /// Height in pixels.
    pub fn height(&self) -> usize {
        self.height
    }
    /// Packed RGB bytes.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
}

/// An RGB channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Red.
    Red,
    /// Green.
    Green,
    /// Blue.
    Blue,
}

/// The intensity measure whose difference is analysed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Measure {
    /// Rec. 601 luma `0.299 R + 0.587 G + 0.114 B` (the Workbench default,
    /// "compare by brightness (grayscale)"). Note that CDCH itself uses different
    /// coefficients (0.2125, 0.7154, 0.0721); this measure belongs to the
    /// difference screen only.
    #[default]
    Luminance601,
    /// Mean of the three per-channel differences (the Workbench with grayscale off).
    MeanRgb,
    /// A single channel.
    Channel(Channel),
}

impl Measure {
    /// Stable identifier used in exports.
    pub fn id(self) -> &'static str {
        match self {
            Measure::Luminance601 => "luminance_rec601",
            Measure::MeanRgb => "mean_rgb",
            Measure::Channel(Channel::Red) => "channel_red",
            Measure::Channel(Channel::Green) => "channel_green",
            Measure::Channel(Channel::Blue) => "channel_blue",
        }
    }

    /// Human-readable formula.
    pub fn formula(self) -> &'static str {
        match self {
            Measure::Luminance601 => {
                "D = (0.299 R_A + 0.587 G_A + 0.114 B_A) - (0.299 R_B + 0.587 G_B + 0.114 B_B)"
            }
            Measure::MeanRgb => "D = ((R_A - R_B) + (G_A - G_B) + (B_A - B_B)) / 3",
            Measure::Channel(Channel::Red) => "D = R_A - R_B",
            Measure::Channel(Channel::Green) => "D = G_A - G_B",
            Measure::Channel(Channel::Blue) => "D = B_A - B_B",
        }
    }

    #[inline]
    fn diff(self, a: &[u8], b: &[u8]) -> f64 {
        let f = |v: u8| v as f64;
        match self {
            Measure::Luminance601 => {
                let la = 0.299 * f(a[0]) + 0.587 * f(a[1]) + 0.114 * f(a[2]);
                let lb = 0.299 * f(b[0]) + 0.587 * f(b[1]) + 0.114 * f(b[2]);
                la - lb
            }
            Measure::MeanRgb => {
                ((f(a[0]) - f(b[0])) + (f(a[1]) - f(b[1])) + (f(a[2]) - f(b[2]))) / 3.0
            }
            Measure::Channel(c) => {
                let i = match c {
                    Channel::Red => 0,
                    Channel::Green => 1,
                    Channel::Blue => 2,
                };
                f(a[i]) - f(b[i])
            }
        }
    }
}

/// Parameters of a difference analysis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffConfig {
    /// Intensity measure.
    pub measure: Measure,
    /// Tolerance `t` in measure levels (`0..=255`). Pixels with `|D| <= t` are unchanged.
    pub tolerance: f64,
    /// Histogram bin width in levels (`1..=256`).
    pub bin_width: u32,
}

impl Default for DiffConfig {
    /// The Workbench defaults: luminance, tolerance 10 levels, bin width 4.
    fn default() -> Self {
        Self {
            measure: Measure::Luminance601,
            tolerance: 10.0,
            bin_width: 4,
        }
    }
}

impl DiffConfig {
    /// Tolerance given in percent of the full range: `t = p * 255 / 100` (the
    /// Workbench "tolerance in percent" mode).
    pub fn tolerance_from_percent(percent: f64) -> f64 {
        percent * 255.0 / 100.0
    }

    /// Check the parameters.
    pub fn validate(&self) -> Result<(), DiffError> {
        if !self.tolerance.is_finite() || !(0.0..=255.0).contains(&self.tolerance) {
            return Err(DiffError::Tolerance(self.tolerance));
        }
        if !(1..=MAGNITUDE_LIMIT).contains(&self.bin_width) {
            return Err(DiffError::BinWidth(self.bin_width));
        }
        Ok(())
    }

    /// Histogram edges `0, w, 2w, ..., 256` (the last bin may be narrower).
    pub fn bin_edges(&self) -> Vec<u32> {
        let mut edges: Vec<u32> = (0..MAGNITUDE_LIMIT)
            .step_by(self.bin_width as usize)
            .collect();
        edges.push(MAGNITUDE_LIMIT);
        edges
    }
}

/// Summary statistics of a difference analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct DiffStats {
    /// Number of pixels.
    pub total: u64,
    /// Pixels with `D > t` (red).
    pub positive: u64,
    /// Pixels with `D < -t` (blue).
    pub negative: u64,
    /// Pixels with `|D| <= t`.
    pub unchanged: u64,
    /// Mean of `D` over all pixels.
    pub mean_signed: f64,
    /// Mean of `|D|` over all pixels.
    pub mean_abs: f64,
    /// Root mean square of `D`.
    pub rms: f64,
    /// Largest `D` (0 if no pixel has `D > 0`).
    pub max_positive: f64,
    /// Smallest `D` (0 if no pixel has `D < 0`).
    pub min_negative: f64,
}

impl DiffStats {
    /// `positive / total`.
    pub fn positive_fraction(&self) -> f64 {
        self.positive as f64 / self.total as f64
    }
    /// `negative / total`.
    pub fn negative_fraction(&self) -> f64 {
        self.negative as f64 / self.total as f64
    }
    /// `unchanged / total`.
    pub fn unchanged_fraction(&self) -> f64 {
        self.unchanged as f64 / self.total as f64
    }
}

/// Magnitude histograms of the positive and negative pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct DiffHistograms {
    /// Bin edges (`len = bins + 1`).
    pub edges: Vec<u32>,
    /// Counts of `|D|` over positive pixels (`D > t`).
    pub positive: Vec<u64>,
    /// Counts of `|D|` over negative pixels (`D < -t`).
    pub negative: Vec<u64>,
    /// Counts of `|D|` over all pixels (including unchanged ones).
    pub absolute: Vec<u64>,
}

impl DiffHistograms {
    /// Number of bins.
    pub fn bins(&self) -> usize {
        self.positive.len()
    }
    /// Bin centres, `(e_k + e_{k+1}) / 2`.
    pub fn centers(&self) -> Vec<f64> {
        self.edges
            .windows(2)
            .map(|e| (e[0] + e[1]) as f64 / 2.0)
            .collect()
    }
    /// Positive counts divided by all pixels (the Workbench red chart).
    pub fn positive_fraction(&self, total: u64) -> Vec<f64> {
        self.positive
            .iter()
            .map(|&c| c as f64 / total as f64)
            .collect()
    }
    /// Negative counts divided by all pixels (the Workbench blue chart).
    pub fn negative_fraction(&self, total: u64) -> Vec<f64> {
        self.negative
            .iter()
            .map(|&c| c as f64 / total as f64)
            .collect()
    }
    /// Cumulative positive histogram normalized by the number of positive pixels.
    pub fn cumulative_positive(&self) -> Vec<f64> {
        cumulative_normalized(&self.positive)
    }
    /// Cumulative negative histogram normalized by the number of negative pixels.
    pub fn cumulative_negative(&self) -> Vec<f64> {
        cumulative_normalized(&self.negative)
    }
}

/// `cumsum(counts) / max(1, sum(counts))`, accumulated in integers so the curve is
/// exactly monotone and ends at exactly 1 (or stays 0 when there are no counts).
pub fn cumulative_normalized(counts: &[u64]) -> Vec<f64> {
    let total: u64 = counts.iter().sum();
    let denom = total.max(1) as f64;
    let mut cum = 0u64;
    counts
        .iter()
        .map(|&c| {
            cum += c;
            cum as f64 / denom
        })
        .collect()
}

/// The complete result of a difference analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct DiffResult {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// The configuration used.
    pub config: DiffConfig,
    /// Signed difference `D = I_A - I_B` per pixel, row-major.
    pub signed: Vec<f64>,
    /// Summary statistics.
    pub stats: DiffStats,
    /// Magnitude histograms.
    pub histograms: DiffHistograms,
}

impl DiffResult {
    /// `|D|` per pixel, row-major.
    pub fn absolute(&self) -> Vec<f64> {
        self.signed.iter().map(|d| d.abs()).collect()
    }

    /// Classification of pixel `i`: `1` positive, `-1` negative, `0` unchanged.
    pub fn class(&self, i: usize) -> i8 {
        classify(self.signed[i], self.config.tolerance)
    }
}

#[inline]
fn classify(d: f64, tolerance: f64) -> i8 {
    if d.abs() > tolerance {
        if d > 0.0 {
            1
        } else {
            -1
        }
    } else {
        0
    }
}

/// Index of the bin `[e_k, e_{k+1})` containing `v` (`0 <= v < 256`), decided by
/// exact comparisons with the integer edges.
#[inline]
fn bin_index(v: f64, width: u32, bins: usize) -> usize {
    let w = width as f64;
    let mut k = (v / w).floor() as usize;
    if k >= bins {
        k = bins - 1;
    }
    // Correct any rounding of the division so that e_k <= v < e_{k+1} holds exactly.
    while k > 0 && (k as f64) * w > v {
        k -= 1;
    }
    while k + 1 < bins && ((k + 1) as f64) * w <= v {
        k += 1;
    }
    k
}

/// Compute the signed difference `A - B` and its statistics.
///
/// `cancel` is polled once per row; when it becomes `true` the function returns
/// [`DiffError::Cancelled`].
pub fn compare(
    a: &RgbPlane<'_>,
    b: &RgbPlane<'_>,
    config: &DiffConfig,
    cancel: Option<&AtomicBool>,
) -> Result<DiffResult, DiffError> {
    config.validate()?;
    if a.width != b.width || a.height != b.height {
        return Err(DiffError::DimensionMismatch {
            a: (a.width, a.height),
            b: (b.width, b.height),
        });
    }
    let (w, h) = (a.width, a.height);
    let edges = config.bin_edges();
    let bins = edges.len() - 1;
    let mut hist_pos = vec![0u64; bins];
    let mut hist_neg = vec![0u64; bins];
    let mut hist_abs = vec![0u64; bins];
    let mut signed = Vec::with_capacity(w * h);
    let (mut n_pos, mut n_neg) = (0u64, 0u64);
    let (mut sum, mut sum_abs, mut sum_sq) = (0f64, 0f64, 0f64);
    let (mut max_pos, mut min_neg) = (0f64, 0f64);
    let t = config.tolerance;
    for y in 0..h {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(DiffError::Cancelled);
        }
        let row = y * w * 3..(y + 1) * w * 3;
        for (pa, pb) in a.data[row.clone()]
            .as_chunks::<3>()
            .0
            .iter()
            .zip(b.data[row].as_chunks::<3>().0)
        {
            let d = config.measure.diff(pa, pb);
            signed.push(d);
            let m = d.abs();
            sum += d;
            sum_abs += m;
            sum_sq += d * d;
            max_pos = max_pos.max(d);
            min_neg = min_neg.min(d);
            let k = bin_index(m, config.bin_width, bins);
            hist_abs[k] += 1;
            match classify(d, t) {
                1 => {
                    n_pos += 1;
                    hist_pos[k] += 1;
                }
                -1 => {
                    n_neg += 1;
                    hist_neg[k] += 1;
                }
                _ => {}
            }
        }
    }
    let total = (w * h) as u64;
    let n = total as f64;
    Ok(DiffResult {
        width: w,
        height: h,
        config: *config,
        signed,
        stats: DiffStats {
            total,
            positive: n_pos,
            negative: n_neg,
            unchanged: total - n_pos - n_neg,
            mean_signed: sum / n,
            mean_abs: sum_abs / n,
            rms: (sum_sq / n).sqrt(),
            max_positive: max_pos,
            min_negative: min_neg,
        },
        histograms: DiffHistograms {
            edges,
            positive: hist_pos,
            negative: hist_neg,
            absolute: hist_abs,
        },
    })
}

#[cfg(test)]
mod tests;
