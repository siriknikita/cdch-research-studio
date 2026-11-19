//! Exact reproduction of the CDCH Workbench (`CDCH_Workbench_Clean.html`) for the
//! simplified mode: the same computations, number formats, pictures and exports.
//!
//! * Screen 01: CDCH from Ferris on the canvas-sized image, rendered exactly like
//!   `drawCumulativeHistogramColumns` (480 × 400 canvas, 3-column blend, vertical
//!   gradients, 14 px Arial axis numbers).
//! * Screen 02: the PyScript/NumPy pixel difference with float32 arithmetic.
//! * Screen 03: the JavaScript CDCH difference with `Float32Array` storage.
//!
//! The only intended deviation: images whose sizes require resampling are resized with
//! the `image` crate's bilinear (triangle) filter instead of the browser's / Pillow's.

use std::fmt::Write as _;

use ferris_cdch::core::js;
use ferris_cdch::{
    AlphaPolicy, Analyzer, CdchConfig, CdchResult, CenterSpec, OwnedRgbImage, INTENSITY_BINS,
};

use crate::canvas_digits::DIGITS;
use crate::loading::LoadedImage;
use crate::prepare::{prepare, resize_rgb, Preprocess};

// ---------------------------------------------------------------------------------
// JavaScript / Python number formatting
// ---------------------------------------------------------------------------------

/// `Number.prototype.toString()` for finite numbers (shortest round-trip digits, JS
/// notation rules).
pub fn js_number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if x == 0.0 {
        return "0".into();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    // Rust's `{:e}` gives the shortest round-trip digits, e.g. "1.2345e-5".
    let e = format!("{:e}", x.abs());
    let (mant, exp) = e.split_once('e').expect("exponent form");
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().expect("exponent") + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let es = if e < 0 {
            format!("e-{}", -e)
        } else {
            format!("e+{e}")
        };
        if k == 1 {
            format!("{digits}{es}")
        } else {
            format!("{}.{}{es}", &digits[..1], &digits[1..])
        }
    };
    format!("{sign}{body}")
}

/// `Number.prototype.toFixed(digits)`: exact decimal value of the binary number,
/// exact ties rounded up (away from zero for the magnitude).
pub fn js_to_fixed(x: f64, digits: usize) -> String {
    if !x.is_finite() {
        return js_number(x);
    }
    let neg = x < 0.0;
    // Exact decimal expansion with enough extra digits to decide ties.
    let s = format!("{:.*}", digits + 60, x.abs());
    let (int_part, frac) = s.split_once('.').unwrap_or((&s, ""));
    let keep = &frac[..digits];
    let rest = &frac[digits..];
    let mut num: Vec<u8> = format!("{int_part}{keep}").into_bytes();
    let round_up = rest.as_bytes().first().is_some_and(|&c| c >= b'5');
    if round_up {
        let mut i = num.len();
        loop {
            if i == 0 {
                num.insert(0, b'1');
                break;
            }
            i -= 1;
            if num[i] == b'9' {
                num[i] = b'0';
            } else {
                num[i] += 1;
                break;
            }
        }
    }
    let num = String::from_utf8(num).expect("ascii digits");
    let split = num.len() - digits;
    let mut out = if digits == 0 {
        num.clone()
    } else {
        format!("{}.{}", &num[..split], &num[split..])
    };
    // ECMAScript: "If x < 0, let s be "-"" — the sign is kept even if the digits are all 0.
    if neg {
        out.insert(0, '-');
    }
    out
}

/// Python `f"{n:,}".replace(",", " ")`.
pub fn py_grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Python `f"{x:.2f}"` (correctly rounded, ties to even on the exact binary value).
pub fn py_fixed2(x: f64) -> String {
    format!("{x:.2}")
}

// ---------------------------------------------------------------------------------
// Screen 01 · single image
// ---------------------------------------------------------------------------------

/// The Workbench canvas for an image: drawn at `scale = min(500/w, 500/h, 1)`.
pub fn single_canvas(img: &LoadedImage) -> OwnedRgbImage {
    prepare(img, AlphaPolicy::Ignore, Preprocess::WORKBENCH_CANVAS).rgb
}

/// Width and height of the histogram canvas (`<canvas width="480" height="400">`).
pub const HIST_W: usize = 480;
pub const HIST_H: usize = 400;

/// Average advance of an Arial digit at 14 px (1139/2048 em), as used by canvas text.
const DIGIT_ADVANCE: f64 = 14.0 * 1139.0 / 2048.0;

/// Draw `text` (digits only) in black at pen position `x`, baseline `y`.
fn fill_digits(rgba: &mut [u8], w: usize, h: usize, text: &str, x: f64, y: f64) {
    let mut pen = x;
    let base = y.round() as i64;
    for ch in text.chars() {
        let Some(d) = ch.to_digit(10) else { continue };
        let g = &DIGITS[d as usize];
        let ox = pen.round() as i64 + g.dx as i64;
        let oy = base + g.dy as i64;
        for gy in 0..g.height {
            for gx in 0..g.width {
                let a = g.alpha[gy * g.width + gx];
                let (px, py) = (ox + gx as i64, oy + gy as i64);
                if a == 0 || px < 0 || py < 0 || px >= w as i64 || py >= h as i64 {
                    continue;
                }
                let k = (py as usize * w + px as usize) * 4;
                // Source-over of opaque black with coverage `a`.
                let da = rgba[k + 3] as u32;
                let sa = a as u32;
                let out_a = sa + da * (255 - sa) / 255;
                for c in 0..3 {
                    let dc = rgba[k + c] as u32;
                    rgba[k + c] =
                        (dc * da * (255 - sa) / 255).checked_div(out_a).unwrap_or(0) as u8;
                }
                rgba[k + 3] = out_a as u8;
            }
        }
        pen += DIGIT_ADVANCE;
    }
}

/// `drawCumulativeHistogramColumns(histograms)` onto a transparent 480 × 400 canvas.
pub fn histogram_canvas(result: &CdchResult) -> Vec<u8> {
    let (w, h) = (HIST_W, HIST_H);
    let mut rgba = vec![0u8; w * h * 4];
    let left = 40usize;
    let canvas_height = (h - 20) as f64; // 380
    let n = result.n_rays();

    // Y labels: for (i = 0; i <= 255; i += 50) fillText(i, 5, y + 10)
    for i in (0..=255).step_by(50) {
        let y = (canvas_height - 1.0) - (i as f64 / 255.0) * (canvas_height - 1.0);
        fill_digits(&mut rgba, w, h, &i.to_string(), 5.0, y + 10.0);
    }
    // X labels with the original's step / multiplier table.
    let (step, multiplier) = match n {
        90 => (45, 4),
        120 => (60, 3),
        180 => (60, 2),
        360 => (60, 1),
        _ => (n.max(1), 1),
    };
    let mut i = 0usize;
    while i <= n {
        let x = (left + i) as f64;
        if i == n {
            fill_digits(&mut rgba, w, h, "360", x, canvas_height + 10.0);
            break;
        }
        let label = if i == 0 {
            "0".to_string()
        } else {
            (i * multiplier).to_string()
        };
        fill_digits(&mut rgba, w, h, &label, x, canvas_height + 10.0);
        i += step;
    }

    // Columns: gradient from the 3-column blend, rect (left + index, -8, 2, 380).
    let rows: Vec<&[f64]> = (0..n).map(|r| result.cdf(r)).collect();
    for index in 0..n {
        let cur = rows[index];
        let lft = if index > 0 { rows[index - 1] } else { cur };
        let rgt = if index + 1 < n { rows[index + 1] } else { cur };
        let blended: Vec<f64> = (0..INTENSITY_BINS)
            .map(|y| js::round(((cur[y] + lft[y] + rgt[y]) / 3.0) * 255.0))
            .collect();
        for py in 0..372usize.min(h) {
            // Gradient (0,0)→(0,380); stop for intensity y at offset 1 − y/255.
            let t = (py as f64 + 0.5) / canvas_height;
            let u = ((1.0 - t) * 255.0).clamp(0.0, 255.0);
            let k = (u.floor() as usize).min(254);
            let f = u - k as f64;
            let c = (blended[k] * (1.0 - f) + blended[k + 1] * f)
                .round()
                .clamp(0.0, 255.0) as u8;
            for px in [left + index, left + index + 1] {
                if px < w {
                    let o = (py * w + px) * 4;
                    rgba[o..o + 4].copy_from_slice(&[c, c, c, 255]);
                }
            }
        }
    }
    rgba
}

/// Compute the CDCH exactly as the Workbench's "Згенерувати CDCH" does on the canvas.
pub fn single_cdch(
    analyzer: &Analyzer,
    canvas: &OwnedRgbImage,
    x: f64,
    y: f64,
    step: u32,
) -> Result<CdchResult, ferris_cdch::FerrisError> {
    analyzer.compute(
        &canvas.view(),
        &CdchConfig {
            center: CenterSpec::Explicit { x, y },
            angle_step: step,
        },
    )
}

// ---------------------------------------------------------------------------------
// Screen 02 · pixel difference (PyScript / NumPy float32)
// ---------------------------------------------------------------------------------

/// Parameters of the pixel-difference screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffParams {
    /// "Порівнювати за яскравістю (grayscale)".
    pub grayscale: bool,
    /// "Допуск у відсотках (0–100%)".
    pub percent: bool,
    /// Slider value (levels, or percent when `percent`).
    pub tolerance: i32,
    /// "Масштабувати B під A (інакше A під B)".
    pub scale_b_to_a: bool,
    /// "Інтервал гістограми" (1..=64).
    pub step: u32,
}

/// Result of `compute_and_render`.
#[derive(Clone, Debug, PartialEq)]
pub struct DiffResult {
    pub width: usize,
    pub height: usize,
    /// Original sizes of A and B.
    pub dims_a: (usize, usize),
    pub dims_b: (usize, usize),
    /// "Розміри були різні — вирівняли до W×H." when a resize happened.
    pub size_note: Option<String>,
    /// "10 рівнів" or "5%".
    pub tolerance_display: String,
    pub total: u64,
    pub positive: u64,
    pub negative: u64,
    pub same: u64,
    /// Result image, packed RGB.
    pub result_rgb: Vec<u8>,
    /// Bin centres (chart labels).
    pub centers: Vec<f64>,
    /// Positive / negative histograms as fractions of all pixels.
    pub rel_pos: Vec<f64>,
    pub rel_neg: Vec<f64>,
    /// Cumulative curves normalized by the pixels of their own colour.
    pub cdf_pos: Vec<f64>,
    pub cdf_neg: Vec<f64>,
}

impl DiffResult {
    /// The four (or five) lines of the statistics box.
    pub fn percent_of(&self, n: u64) -> String {
        py_fixed2(100.0 * n as f64 / self.total as f64)
    }
}

fn to_rgb(img: &LoadedImage) -> OwnedRgbImage {
    // PIL Image.convert("RGB") drops alpha.
    prepare(img, AlphaPolicy::Ignore, Preprocess::Original).rgb
}

/// `compute_and_render()` of the Workbench.
pub fn pixel_difference(a: &LoadedImage, b: &LoadedImage, p: &DiffParams) -> DiffResult {
    let (mut ra, mut rb) = (to_rgb(a), to_rgb(b));
    let dims_a = (ra.width(), ra.height());
    let dims_b = (rb.width(), rb.height());
    let mut size_note = None;
    if dims_a != dims_b {
        if p.scale_b_to_a {
            rb = resize_rgb(&rb, dims_a.0, dims_a.1);
        } else {
            ra = resize_rgb(&ra, dims_b.0, dims_b.1);
        }
        size_note = Some(format!(
            "Розміри були різні — вирівняли до {}×{}.",
            ra.width(),
            ra.height()
        ));
    }
    let (w, h) = (ra.width(), ra.height());

    let tol_raw = p.tolerance;
    let (tol_used, tolerance_display) = if p.percent {
        (tol_raw as f64 * 255.0 / 100.0, format!("{tol_raw}%"))
    } else {
        (tol_raw as f64, format!("{tol_raw} рівнів"))
    };
    // NumPy compares a float32 array with a Python float in float32.
    let tol32 = tol_used as f32;

    let (pa, pb) = (ra.as_bytes(), rb.as_bytes());
    let n = w * h;
    let mut diff = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = (&pa[3 * i..3 * i + 3], &pb[3 * i..3 * i + 3]);
        let f = |v: u8| v as f32;
        let d = if p.grayscale {
            let la = (0.299f32 * f(x[0]) + 0.587f32 * f(x[1])) + 0.114f32 * f(x[2]);
            let lb = (0.299f32 * f(y[0]) + 0.587f32 * f(y[1])) + 0.114f32 * f(y[2]);
            la - lb
        } else {
            let s = ((f(x[0]) - f(y[0])) + (f(x[1]) - f(y[1]))) + (f(x[2]) - f(y[2]));
            s / 3.0f32
        };
        diff.push(d);
    }
    let class = |d: f32| -> i8 {
        if d.abs() > tol32 {
            if d > 0.0 {
                1
            } else if d < 0.0 {
                -1
            } else {
                0
            }
        } else {
            0
        }
    };
    let (mut n_pos, mut n_neg) = (0u64, 0u64);
    let (mut max_pos, mut min_neg) = (f32::NEG_INFINITY, f32::INFINITY);
    for &d in &diff {
        match class(d) {
            1 => {
                n_pos += 1;
                max_pos = max_pos.max(d);
            }
            -1 => {
                n_neg += 1;
                min_neg = min_neg.min(d);
            }
            _ => {}
        }
    }
    let max_pos = if n_pos > 0 {
        (max_pos as f64).max(1.0)
    } else {
        1.0
    };
    let max_neg = if n_neg > 0 {
        (-(min_neg as f64)).max(1.0)
    } else {
        1.0
    };
    let den_pos = ((max_pos - tol_used).max(1.0)) as f32;
    let den_neg = ((max_neg - tol_used).max(1.0)) as f32;

    let mut result = pa.to_vec();
    for (i, &d) in diff.iter().enumerate() {
        let c = class(d);
        if c == 0 {
            continue;
        }
        let m = if c > 0 { d } else { -d };
        let v = ((m - tol32) / if c > 0 { den_pos } else { den_neg }).clamp(0.0, 1.0) * 255.0f32;
        let v = v.clamp(0.0, 255.0) as u8; // astype(np.uint8) truncates
        let px = &mut result[3 * i..3 * i + 3];
        px.copy_from_slice(&if c > 0 { [v, 0, 0] } else { [0, 0, v] });
    }

    // Histograms over |D| with edges 0, step, ..., 256.
    let step = p.step.clamp(1, 64);
    let mut edges: Vec<u32> = (0..=256).step_by(step as usize).collect();
    if *edges.last().unwrap() < 256 {
        edges.push(256);
    }
    let bins = edges.len() - 1;
    let mut h_pos = vec![0u64; bins];
    let mut h_neg = vec![0u64; bins];
    for &d in &diff {
        let c = class(d);
        if c == 0 {
            continue;
        }
        let v = (d.abs()) as f64;
        // np.histogram: e_k <= v < e_{k+1}, last bin closed.
        let mut k = edges
            .partition_point(|&e| (e as f64) <= v)
            .saturating_sub(1);
        if k >= bins {
            k = bins - 1;
        }
        if c > 0 {
            h_pos[k] += 1;
        } else {
            h_neg[k] += 1;
        }
    }
    let total = n as u64;
    let rel = |h: &[u64]| {
        h.iter()
            .map(|&c| c as f64 / total.max(1) as f64)
            .collect::<Vec<_>>()
    };
    let cdf = |h: &[u64], cnt: u64| {
        let denom = cnt.max(1) as f64;
        let mut acc = 0.0;
        h.iter()
            .map(|&c| {
                acc += c as f64 / denom;
                acc
            })
            .collect::<Vec<_>>()
    };
    DiffResult {
        width: w,
        height: h,
        dims_a,
        dims_b,
        size_note,
        tolerance_display,
        total,
        positive: n_pos,
        negative: n_neg,
        same: total - n_pos - n_neg,
        result_rgb: result,
        centers: edges
            .windows(2)
            .map(|e| (e[0] + e[1]) as f64 / 2.0)
            .collect(),
        rel_pos: rel(&h_pos),
        rel_neg: rel(&h_neg),
        cdf_pos: cdf(&h_pos, n_pos),
        cdf_neg: cdf(&h_neg, n_neg),
    }
}

// ---------------------------------------------------------------------------------
// Screen 03 · CDCH difference (JavaScript, Float32Array)
// ---------------------------------------------------------------------------------

/// Processing size of the CDCH-difference screen.
pub const PAIR_N: usize = 256;

/// The pair computation of `runCDCHPair`.
#[derive(Clone, Debug, PartialEq)]
pub struct PairResult {
    pub step: u32,
    pub center: (f64, f64),
    pub rays: usize,
    /// `A`, `B`, `signed` (B − A) and `absolute`, each `rays × 256`, values as stored in
    /// `Float32Array`s (widened to f64 exactly).
    pub a: Vec<f64>,
    pub b: Vec<f64>,
    pub signed: Vec<f64>,
    pub absolute: Vec<f64>,
    pub mae: f64,
    pub rmse: f64,
    pub max_abs: f64,
    pub nonzero_fraction: f64,
    pub positive_fraction: f64,
    pub negative_fraction: f64,
    pub samples: usize,
    pub by_angle: Vec<f64>,
    pub by_intensity: Vec<f64>,
    pub original_a: (usize, usize),
    pub original_b: (usize, usize),
    pub files: [String; 2],
}

/// `sourceCenter()`: the screen-01 centre mapped into the 256 × 256 processing canvas.
pub fn source_center(x: f64, y: f64, canvas_w: usize, canvas_h: usize) -> (f64, f64) {
    let n = PAIR_N as f64;
    let w = if canvas_w == 0 {
        256.0
    } else {
        canvas_w as f64
    };
    let h = if canvas_h == 0 {
        256.0
    } else {
        canvas_h as f64
    };
    (
        js::round(n * x / w).clamp(0.0, n - 1.0),
        js::round(n * y / h).clamp(0.0, n - 1.0),
    )
}

/// One CDCH as the Workbench stores it: `Float32Array` columns, empty rays as 0.
fn f32_matrix(r: &CdchResult) -> Vec<f64> {
    let mut out = Vec::with_capacity(r.n_rays() * INTENSITY_BINS);
    for i in 0..r.n_rays() {
        let empty = r.ray_length(i) == 0;
        for &v in r.cdf(i) {
            out.push(if empty { 0.0 } else { (v as f32) as f64 });
        }
    }
    out
}

/// `runCDCHPair`: both images on 256 × 256 canvases, CDCH from Ferris, difference
/// statistics with the original's arithmetic.
pub fn cdch_pair(
    analyzer: &Analyzer,
    a: &LoadedImage,
    b: &LoadedImage,
    step: u32,
    center: (f64, f64),
) -> Result<PairResult, ferris_cdch::FerrisError> {
    let pa = prepare(a, AlphaPolicy::Ignore, Preprocess::WORKBENCH_256).rgb;
    let pb = prepare(b, AlphaPolicy::Ignore, Preprocess::WORKBENCH_256).rgb;
    let cfg = CdchConfig {
        center: CenterSpec::Explicit {
            x: center.0,
            y: center.1,
        },
        angle_step: step,
    };
    let ra = analyzer.compute(&pa.view(), &cfg)?;
    let rb = analyzer.compute(&pb.view(), &cfg)?;
    let (ma, mb) = (f32_matrix(&ra), f32_matrix(&rb));
    let rays = ra.n_rays();
    let (mut sum, mut sum_sq, mut max) = (0f64, 0f64, 0f64);
    let (mut positive, mut negative, mut nonzero) = (0usize, 0usize, 0usize);
    let mut signed = Vec::with_capacity(ma.len());
    let mut absolute = Vec::with_capacity(ma.len());
    let mut by_angle = Vec::with_capacity(rays);
    let mut by_intensity = vec![0f64; INTENSITY_BINS];
    for i in 0..rays {
        let mut angle_sum = 0f64;
        for v in 0..INTENSITY_BINS {
            let d = mb[i * INTENSITY_BINS + v] - ma[i * INTENSITY_BINS + v];
            let ab = d.abs();
            signed.push((d as f32) as f64);
            absolute.push((ab as f32) as f64);
            sum += ab;
            sum_sq += d * d;
            max = max.max(ab);
            angle_sum += ab;
            by_intensity[v] += ab;
            if d > 1e-7 {
                positive += 1;
                nonzero += 1;
            } else if d < -1e-7 {
                negative += 1;
                nonzero += 1;
            }
        }
        by_angle.push(angle_sum / 256.0);
    }
    let count = rays * INTENSITY_BINS;
    let c = count as f64;
    Ok(PairResult {
        step,
        center,
        rays,
        a: ma,
        b: mb,
        signed,
        absolute,
        mae: sum / c,
        rmse: (sum_sq / c).sqrt(),
        max_abs: max,
        nonzero_fraction: nonzero as f64 / c,
        positive_fraction: positive as f64 / c,
        negative_fraction: negative as f64 / c,
        samples: count,
        by_angle,
        by_intensity: by_intensity.iter().map(|v| v / rays as f64).collect(),
        original_a: (a.width, a.height),
        original_b: (b.width, b.height),
        files: [a.file_name.clone(), b.file_name.clone()],
    })
}

/// Which map `drawMap` draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapMode {
    /// CDCH values in grey.
    Gray,
    /// Signed Δ: white 0, red positive, blue negative, scaled by `max_abs`.
    Signed,
    /// |Δ| in grey, scaled by `max_abs`.
    Absolute,
}

/// `drawMap(id, matrix, mode, maxAbs)`: RGBA, `rays × 256`.
pub fn draw_map(matrix: &[f64], rays: usize, mode: MapMode, max_abs: f64) -> Vec<u8> {
    let w = rays;
    let mut data = vec![0u8; w * 256 * 4];
    let scale = if max_abs == 0.0 { 1.0 } else { max_abs };
    for x in 0..w {
        for v in 0..256 {
            let k = ((255 - v) * w + x) * 4;
            let val = matrix[x * 256 + v];
            let px = match mode {
                MapMode::Signed => {
                    let d = (val / scale).clamp(-1.0, 1.0);
                    let t = js::round(255.0 * d.abs()) as u8;
                    [
                        if d >= 0.0 { 255 } else { 255 - t },
                        255 - t,
                        if d <= 0.0 { 255 } else { 255 - t },
                    ]
                }
                MapMode::Gray => {
                    let g = js::round(255.0 * val.clamp(0.0, 1.0)) as u8;
                    [g, g, g]
                }
                MapMode::Absolute => {
                    let g = js::round(255.0 * (val / scale).clamp(0.0, 1.0)) as u8;
                    [g, g, g]
                }
            };
            data[k..k + 4].copy_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    data
}

/// The probe text of the matrices.
pub fn probe_text(r: &PairResult, col: usize, intensity: usize) -> String {
    let a = r.a[col * 256 + intensity];
    let b = r.b[col * 256 + intensity];
    format!(
        "θ={}° · I={} · A={} · B={} · Δ={}",
        col as u32 * r.step,
        intensity,
        js_to_fixed(a, 4),
        js_to_fixed(b, 4),
        js_to_fixed(b - a, 4)
    )
}

/// The six metric tiles: (label, value).
pub fn metric_tiles(r: &PairResult) -> Vec<(String, String)> {
    vec![
        ("MAE".into(), js_to_fixed(r.mae, 6)),
        ("RMSE".into(), js_to_fixed(r.rmse, 6)),
        ("Макс. |Δ|".into(), js_to_fixed(r.max_abs, 6)),
        (
            "Комірок |Δ| > 10⁻⁷".into(),
            format!("{}%", js_to_fixed(r.nonzero_fraction * 100.0, 2)),
        ),
        ("CDCH-напрямів".into(), r.rays.to_string()),
        ("Розмір матриці".into(), format!("{} × 256", r.rays)),
    ]
}

fn json_array_f64(out: &mut String, values: &[f64], indent: &str) {
    if values.is_empty() {
        out.push_str("[]");
        return;
    }
    out.push_str("[\n");
    for (i, v) in values.iter().enumerate() {
        let _ = write!(out, "{indent}  {}", js_number(*v));
        out.push_str(if i + 1 < values.len() { ",\n" } else { "\n" });
    }
    let _ = write!(out, "{indent}]");
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).expect("string serializes")
}

/// `cdch_difference_stats.json`: `JSON.stringify({files, stats, byAngle, byIntensity}, null, 2)`.
pub fn stats_json(r: &PairResult) -> String {
    let mut o = String::from("{\n");
    let _ = writeln!(
        o,
        "  \"files\": [\n    {},\n    {}\n  ],",
        json_string(&r.files[0]),
        json_string(&r.files[1])
    );
    o.push_str("  \"stats\": {\n");
    let pairs: [(&str, String); 9] = [
        ("mae", js_number(r.mae)),
        ("rmse", js_number(r.rmse)),
        ("maxAbs", js_number(r.max_abs)),
        ("nonzeroFraction", js_number(r.nonzero_fraction)),
        ("positiveFraction", js_number(r.positive_fraction)),
        ("negativeFraction", js_number(r.negative_fraction)),
        ("samples", js_number(r.samples as f64)),
        ("angles", js_number(r.rays as f64)),
        ("step", js_number(r.step as f64)),
    ];
    for (k, v) in pairs {
        let _ = writeln!(o, "    \"{k}\": {v},");
    }
    let arr2 =
        |a: f64, b: f64| format!("[\n      {},\n      {}\n    ]", js_number(a), js_number(b));
    let _ = writeln!(o, "    \"center\": {},", arr2(r.center.0, r.center.1));
    let _ = writeln!(
        o,
        "    \"originalDimensionsA\": {},",
        arr2(r.original_a.0 as f64, r.original_a.1 as f64)
    );
    let _ = writeln!(
        o,
        "    \"originalDimensionsB\": {},",
        arr2(r.original_b.0 as f64, r.original_b.1 as f64)
    );
    let _ = writeln!(
        o,
        "    \"processingSize\": {}",
        arr2(PAIR_N as f64, PAIR_N as f64)
    );
    o.push_str("  },\n  \"byAngle\": ");
    json_array_f64(&mut o, &r.by_angle, "  ");
    o.push_str(",\n  \"byIntensity\": ");
    json_array_f64(&mut o, &r.by_intensity, "  ");
    o.push_str("\n}");
    o
}

/// `cdch_difference_signed.csv`: header and rows with `toFixed(8)`, joined by `\n`.
pub fn signed_csv(r: &PairResult) -> String {
    let mut rows = Vec::with_capacity(r.rays + 1);
    let mut header = String::from("angle_deg");
    for i in 0..256 {
        let _ = write!(header, ",intensity_{i}");
    }
    rows.push(header);
    for i in 0..r.rays {
        let mut row = (i as u32 * r.step).to_string();
        for v in 0..256 {
            row.push(',');
            row.push_str(&js_to_fixed(r.signed[i * 256 + v], 8));
        }
        rows.push(row);
    }
    rows.join("\n")
}

// ---------------------------------------------------------------------------------
// Chart.js-like axes for screen 02
// ---------------------------------------------------------------------------------

/// Chart.js `niceNum`.
fn nice_num(range: f64) -> f64 {
    let exponent = range.log10().floor();
    let fraction = range / 10f64.powf(exponent);
    let nice = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * 10f64.powf(exponent)
}

/// Number of decimals of `x` as JavaScript would print it (Chart.js `_decimalPlaces`).
fn decimal_places(x: f64) -> usize {
    let s = js_number(x);
    if let Some((_, e)) = s.split_once("e-") {
        let mant = s.split('e').next().unwrap_or("");
        let frac = mant.split_once('.').map(|(_, f)| f.len()).unwrap_or(0);
        return frac + e.parse::<usize>().unwrap_or(0);
    }
    s.split_once('.').map(|(_, f)| f.len()).unwrap_or(0)
}

/// Y-axis ticks of a Chart.js linear scale starting at zero, for a plot of `height` px,
/// after auto-skipping: (value, label) with labels formatted from the pre-skip spacing.
pub fn chart_y_ticks(data_max: f64, height: f64) -> (f64, Vec<(f64, String)>) {
    let max = if data_max > 0.0 { data_max } else { 1.0 };
    let max_ticks = (height / 14.4).ceil().clamp(2.0, 11.0);
    let max_spaces = max_ticks - 1.0;
    let mut spacing = nice_num(max / max_spaces);
    let num_spaces = (max / spacing).ceil();
    if num_spaces > max_spaces {
        spacing = nice_num(num_spaces * spacing / max_spaces);
    }
    let nice_max = (max / spacing).ceil() * spacing;
    let decimals = decimal_places(spacing);
    let factor = 10f64.powi(decimals as i32);
    let nice_max = (nice_max * factor).round() / factor;
    let n = ((nice_max / spacing) + 1e-9).round() as usize;
    let mut values: Vec<f64> = (0..n)
        .map(|j| ((j as f64 * spacing) * factor).round() / factor)
        .collect();
    values.push(nice_max);
    // Label precision from the spacing (Chart.js formatNumeric with ticks[2] - ticks[1]).
    let delta = if values.len() > 3 {
        values[2] - values[1]
    } else {
        values[1] - values[0]
    };
    let log = delta.abs().log10();
    let dec = if log.is_nan() {
        1
    } else {
        (-log.floor()).clamp(0.0, 20.0) as usize
    };
    let label = |v: f64| {
        if v == 0.0 {
            "0".to_string()
        } else {
            format!("{v:.dec$}")
        }
    };
    // Auto-skip: keep every k-th tick so labels (14.4 px + 3 px padding) do not overlap.
    let fit = (height / (14.4 + 3.0)).floor().max(1.0) as usize;
    let skip = values.len().div_ceil(fit).max(1);
    let ticks = values
        .iter()
        .enumerate()
        .filter(|(i, _)| i % skip == 0)
        .map(|(_, &v)| (v, label(v)))
        .collect();
    (nice_max, ticks)
}

/// Category-axis auto-skip: the shown label indices for `n` labels over `width` px.
pub fn chart_x_skip(n: usize, width: f64) -> usize {
    let limit = ((width / 18.0).floor() as usize).max(1);
    if n <= limit {
        return 1;
    }
    let even = n as f64 / limit as f64;
    // Chart.js picks the smallest factor of the label count that is >= the even spacing.
    (1..=n)
        .filter(|&f| n.is_multiple_of(f))
        .find(|&f| f as f64 >= even)
        .unwrap_or(n)
}

/// Chart.js `splineCurve` control points (tension `t`) for a polyline in pixel space.
pub fn spline_controls(pts: &[(f64, f64)], t: f64) -> Vec<((f64, f64), (f64, f64))> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let cur = pts[i];
            let prev = if i > 0 { pts[i - 1] } else { cur };
            let next = if i + 1 < n { pts[i + 1] } else { cur };
            let d01 = ((cur.0 - prev.0).powi(2) + (cur.1 - prev.1).powi(2)).sqrt();
            let d12 = ((next.0 - cur.0).powi(2) + (next.1 - cur.1).powi(2)).sqrt();
            let mut s01 = d01 / (d01 + d12);
            let mut s12 = d12 / (d01 + d12);
            if !s01.is_finite() {
                s01 = 0.0;
            }
            if !s12.is_finite() {
                s12 = 0.0;
            }
            let (fa, fb) = (t * s01, t * s12);
            (
                (
                    cur.0 - fa * (next.0 - prev.0),
                    cur.1 - fa * (next.1 - prev.1),
                ),
                (
                    cur.0 + fb * (next.0 - prev.0),
                    cur.1 + fb * (next.1 - prev.1),
                ),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::test_card;

    #[test]
    fn js_number_formatting() {
        assert_eq!(js_number(0.0), "0");
        assert_eq!(js_number(65536.0), "65536");
        assert_eq!(js_number(0.1), "0.1");
        assert_eq!(js_number(1e-7), "1e-7");
        assert_eq!(js_number(1.5e-7), "1.5e-7");
        assert_eq!(js_number(0.000001), "0.000001");
        assert_eq!(js_number(123.456), "123.456");
        assert_eq!(js_number(1e21), "1e+21");
        assert_eq!(js_number(-2.5), "-2.5");
        assert_eq!(js_number(0.037163972307174), "0.037163972307174");
    }

    #[test]
    fn to_fixed_matches_javascript() {
        assert_eq!(js_to_fixed(0.0371639723, 6), "0.037164");
        assert_eq!(js_to_fixed(0.125, 2), "0.13", "exact tie rounds up like JS");
        assert_eq!(
            js_to_fixed(1.005, 2),
            "1.00",
            "1.005 is below the tie in binary"
        );
        assert_eq!(js_to_fixed(-0.00001, 4), "-0.0000", "JS keeps the sign");
        assert_eq!(js_to_fixed(-0.0, 4), "0.0000", "-0 is not < 0");
        assert_eq!(js_to_fixed(-0.1234, 4), "-0.1234");
        assert_eq!(js_to_fixed(9.99995, 4), "10.0000");
        assert_eq!(js_to_fixed(65.2756, 2), "65.28");
    }

    #[test]
    fn grouping() {
        assert_eq!(py_grouped(65536), "65 536");
        assert_eq!(py_grouped(999), "999");
        assert_eq!(py_grouped(1234567), "1 234 567");
    }

    #[test]
    fn histogram_canvas_geometry() {
        let img = test_card(64, 48, 0);
        let canvas = single_canvas(&img);
        let r = single_cdch(&Analyzer::new(), &canvas, 32.0, 24.0, 1).unwrap();
        let px = histogram_canvas(&r);
        assert_eq!(px.len(), HIST_W * HIST_H * 4);
        let at = |x: usize, y: usize| &px[(y * HIST_W + x) * 4..(y * HIST_W + x) * 4 + 4];
        // Columns occupy x in [40, 401) and y in [0, 372); opaque grey.
        assert_eq!(at(40, 0)[3], 255);
        assert_eq!(at(400, 371)[3], 255, "last column is two pixels wide");
        assert_eq!(at(401, 100)[3], 0);
        assert_eq!(
            at(100, 372)[3],
            0,
            "the rect ends 8 px above the canvas height"
        );
        let p = at(200, 100);
        assert!(p[0] == p[1] && p[1] == p[2]);
        // Bottom rows show low intensities (F near 0 = dark) and the top shows F = 1 (white).
        assert_eq!(at(200, 0)[0], 255);
        // Axis numbers are drawn left of the plot and below it.
        assert!(
            (0..40).any(|x| (378..390).any(|y| at(x, y)[3] > 0)),
            "label 0 on the y axis (baseline 389)"
        );
        assert!(
            (40..60).any(|x| (380..392).any(|y| at(x, y)[3] > 0)),
            "label 0 on the x axis"
        );
    }

    #[test]
    fn pixel_difference_identity_and_stats() {
        let a = test_card(40, 30, 0);
        let p = DiffParams {
            grayscale: true,
            percent: false,
            tolerance: 10,
            scale_b_to_a: false,
            step: 4,
        };
        let r = pixel_difference(&a, &a, &p);
        assert_eq!(
            (r.positive, r.negative, r.same, r.total),
            (0, 0, 1200, 1200)
        );
        assert_eq!(r.tolerance_display, "10 рівнів");
        assert_eq!(r.centers.len(), 64);
        assert_eq!(
            r.result_rgb,
            to_rgb(&a).into_bytes(),
            "unchanged pixels keep A"
        );
        let b = test_card(40, 30, 1);
        let r = pixel_difference(&a, &b, &p);
        assert_eq!(r.positive + r.negative + r.same, r.total);
        assert!((r.cdf_pos.last().unwrap() - 1.0).abs() < 1e-12);
        let pp = DiffParams {
            percent: true,
            tolerance: 100,
            ..p
        };
        let r = pixel_difference(&a, &b, &pp);
        assert_eq!(r.same, r.total);
        assert_eq!(r.tolerance_display, "100%");
        // Different sizes: resized, with the original's note.
        let small = test_card(20, 15, 1);
        let r = pixel_difference(&a, &small, &p);
        assert_eq!((r.width, r.height), (20, 15), "A scaled to B by default");
        assert_eq!(
            r.size_note.as_deref(),
            Some("Розміри були різні — вирівняли до 20×15.")
        );
        let r = pixel_difference(
            &a,
            &small,
            &DiffParams {
                scale_b_to_a: true,
                ..p
            },
        );
        assert_eq!((r.width, r.height), (40, 30));
    }

    #[test]
    fn pair_metrics_and_exports() {
        let a = test_card(256, 256, 0);
        let b = test_card(256, 256, 2);
        let r = cdch_pair(&Analyzer::new(), &a, &b, 10, (128.0, 128.0)).unwrap();
        assert_eq!(r.rays, 36);
        assert_eq!(r.samples, 36 * 256);
        assert!(
            r.a.iter().all(|v| (*v as f32) as f64 == *v),
            "Float32Array storage"
        );
        let tiles = metric_tiles(&r);
        assert_eq!(tiles[5].1, "36 × 256");
        let json = stats_json(&r);
        assert!(json.starts_with("{\n  \"files\": [\n    \"test_card_256x256_v0.png\""));
        assert!(json.contains("\"processingSize\": [\n      256,\n      256\n    ]"));
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["stats"]["angles"], 36);
        assert_eq!(parsed["byAngle"].as_array().unwrap().len(), 36);
        let csv = signed_csv(&r);
        assert!(!csv.ends_with('\n'));
        let second = csv.lines().nth(2).unwrap();
        assert!(second.starts_with("10,"));
        assert!(second
            .split(',')
            .skip(1)
            .all(|f| f.split_once('.').map(|(_, d)| d.len()) == Some(8)));
        let map = draw_map(&r.signed, r.rays, MapMode::Signed, r.max_abs);
        assert_eq!(map.len(), 36 * 256 * 4);
        assert_eq!(source_center(128.0, 128.0, 0, 0), (128.0, 128.0));
        assert_eq!(source_center(250.0, 10.0, 500, 400), (128.0, 6.0));
        assert!(probe_text(&r, 1, 200).starts_with("θ=10° · I=200 · A="));
    }

    #[test]
    fn chart_ticks_like_chart_js() {
        // Values observed in the Workbench with Chart.js 4.4.1 (151 px plot).
        let (max, ticks) = chart_y_ticks(0.004547119140625, 151.2);
        assert_eq!(max, 0.005);
        assert_eq!(
            ticks.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(),
            ["0", "0.0010", "0.0020", "0.0030", "0.0040", "0.0050"]
        );
        let (max, ticks) = chart_y_ticks(0.005188, 151.2);
        assert_eq!(max, 0.006);
        assert_eq!(
            ticks.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(),
            ["0", "0.001", "0.002", "0.003", "0.004", "0.005", "0.006"]
        );
        let (_, ticks) = chart_y_ticks(1.0, 151.2);
        assert_eq!(
            ticks.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(),
            ["0", "0.2", "0.4", "0.6", "0.8", "1.0"]
        );
        assert_eq!(chart_x_skip(64, 424.3), 4);
        assert_eq!(chart_x_skip(64, 935.3), 2);
    }
}
