//! Raster maps of CDCH matrices and vector path data for charts.
//!
//! Visual conventions follow the Workbench and never change numerical results:
//! maps have one column per ray (angle increasing to the right) and one row per
//! intensity bin (0 at the bottom, 255 at the top).

use ferris_cdch::{CdchResult, INTENSITY_BINS};

/// Colour used for `NaN` cells (empty rays), distinct from every data colour.
pub const NAN_RGB: [u8; 3] = [255, 191, 0];

/// An RGBA8 raster.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

fn map_raster(rays: usize, mut color: impl FnMut(usize, usize) -> [u8; 3]) -> Raster {
    let mut rgba = vec![0u8; rays * INTENSITY_BINS * 4];
    for v in 0..INTENSITY_BINS {
        let row = INTENSITY_BINS - 1 - v;
        for x in 0..rays {
            let c = color(x, v);
            let k = (row * rays + x) * 4;
            rgba[k..k + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    Raster {
        width: rays,
        height: INTENSITY_BINS,
        rgba,
    }
}

/// Greyscale map of a canonical CDCH: brightness `round(255 * F)` (white = all
/// samples at or below that intensity).
pub fn cdf_map(result: &CdchResult) -> Raster {
    map_raster(result.n_rays(), |x, v| {
        let f = result.cdf(x)[v];
        if f.is_nan() {
            NAN_RGB
        } else {
            let g = (255.0 * f.clamp(0.0, 1.0)).round() as u8;
            [g, g, g]
        }
    })
}

/// Diverging map of `Δ = B − A` (Workbench convention): white at 0, red where
/// `Δ > 0`, blue where `Δ < 0`, saturation `|Δ| / scale`.
pub fn signed_delta_map(delta: &[f64], rays: usize, scale: f64) -> Raster {
    let s = if scale > 0.0 { scale } else { 1.0 };
    map_raster(rays, |x, v| {
        let d = delta[x * INTENSITY_BINS + v];
        if d.is_nan() {
            return NAN_RGB;
        }
        let d = (d / s).clamp(-1.0, 1.0);
        let t = (255.0 * d.abs()).round() as u8;
        [
            if d >= 0.0 { 255 } else { 255 - t },
            255 - t,
            if d <= 0.0 { 255 } else { 255 - t },
        ]
    })
}

/// Greyscale map of `|Δ|`: brightness `round(255 * |Δ| / scale)`.
pub fn abs_delta_map(delta: &[f64], rays: usize, scale: f64) -> Raster {
    let s = if scale > 0.0 { scale } else { 1.0 };
    map_raster(rays, |x, v| {
        let d = delta[x * INTENSITY_BINS + v];
        if d.is_nan() {
            return NAN_RGB;
        }
        let g = (255.0 * (d.abs() / s).clamp(0.0, 1.0)).round() as u8;
        [g, g, g]
    })
}

/// Width and height of the coordinate system used by all chart paths.
pub const VIEWBOX: f64 = 1000.0;

fn fmt(v: f64) -> String {
    format!("{:.2}", v)
}

/// Vertical margin (fraction of the view box) so curves at the axis limits stay visible
/// inside the plot border.
const Y_MARGIN: f64 = 0.03;

fn y_of(v: f64, y_min: f64, y_max: f64) -> f64 {
    let span = if y_max > y_min { y_max - y_min } else { 1.0 };
    let t = ((v - y_min) / span).clamp(0.0, 1.0);
    VIEWBOX * (Y_MARGIN + (1.0 - 2.0 * Y_MARGIN) * (1.0 - t))
}

/// SVG path data of a polyline through `values` on a `VIEWBOX × VIEWBOX` canvas,
/// x evenly spaced, y mapped from `[y_min, y_max]` (up). Non-finite values break the
/// line. Returns an empty string when nothing can be drawn.
pub fn line_path(values: &[f64], y_min: f64, y_max: f64) -> String {
    let n = values.len();
    let mut out = String::new();
    let mut pen_down = false;
    for (i, &v) in values.iter().enumerate() {
        if !v.is_finite() {
            pen_down = false;
            continue;
        }
        let x = if n > 1 {
            VIEWBOX * i as f64 / (n - 1) as f64
        } else {
            VIEWBOX / 2.0
        };
        let y = y_of(v, y_min, y_max);
        out.push_str(if pen_down { " L " } else { " M " });
        out.push_str(&fmt(x));
        out.push(' ');
        out.push_str(&fmt(y));
        pen_down = true;
    }
    out.trim_start().to_string()
}

/// Same as [`line_path`] but with explicit x positions in `[x_min, x_max]`.
pub fn xy_path(points: &[(f64, f64)], x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> String {
    let xs = if x_max > x_min { x_max - x_min } else { 1.0 };
    let mut out = String::new();
    let mut pen_down = false;
    for &(x, v) in points {
        if !x.is_finite() || !v.is_finite() {
            pen_down = false;
            continue;
        }
        let px = VIEWBOX * ((x - x_min) / xs).clamp(0.0, 1.0);
        out.push_str(if pen_down { " L " } else { " M " });
        out.push_str(&fmt(px));
        out.push(' ');
        out.push_str(&fmt(y_of(v, y_min, y_max)));
        pen_down = true;
    }
    out.trim_start().to_string()
}

/// SVG path data of a bar chart: bar `k` spans `[edges[k], edges[k+1])` on the x range
/// `[x_min, x_max]` and rises from 0 to `values[k]` on `[0, y_max]`. Zero bars are
/// omitted.
pub fn bars_path(edges: &[f64], values: &[f64], x_min: f64, x_max: f64, y_max: f64) -> String {
    let xs = if x_max > x_min { x_max - x_min } else { 1.0 };
    let px = |x: f64| VIEWBOX * ((x - x_min) / xs).clamp(0.0, 1.0);
    let mut out = String::new();
    for (k, &v) in values.iter().enumerate() {
        if !(v.is_finite() && v > 0.0) {
            continue;
        }
        let (x0, x1) = (px(edges[k]), px(edges[k + 1]));
        // A small gap keeps adjacent bars distinguishable.
        let gap = ((x1 - x0) * 0.12).min(2.0);
        let (x0, x1) = (x0 + gap / 2.0, (x1 - gap / 2.0).max(x0 + gap / 2.0 + 0.5));
        let (y, base) = (y_of(v, 0.0, y_max), y_of(0.0, 0.0, y_max));
        out.push_str(&format!(
            "M {} {} L {} {} L {} {} L {} {} Z ",
            fmt(x0),
            fmt(base),
            fmt(x0),
            fmt(y),
            fmt(x1),
            fmt(y),
            fmt(x1),
            fmt(base)
        ));
    }
    out.trim_end().to_string()
}

/// A "nice" axis maximum `>= v` (1, 2, 2.5 or 5 times a power of ten).
pub fn nice_max(v: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return 1.0;
    }
    let p = 10f64.powf(v.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if m * p >= v * (1.0 - 1e-12) {
            return m * p;
        }
    }
    10.0 * p
}

/// Compact numeric label for axes and tables.
pub fn axis_label(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else if v.abs() >= 1000.0 || v.abs() < 0.001 {
        format!("{v:.1e}")
    } else if v.abs() >= 10.0 {
        format!("{v:.0}")
    } else if v.abs() >= 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}
