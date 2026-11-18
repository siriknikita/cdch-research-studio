//! Visualizations of a [`DiffResult`]. Rendering never alters the numerical result.

use crate::{classify, DiffResult, RgbPlane};

/// Colour of the most positive difference (A brighter): red.
pub const POSITIVE_RGB: [u8; 3] = [178, 24, 43];
/// Colour of the most negative difference (B brighter): blue.
pub const NEGATIVE_RGB: [u8; 3] = [33, 102, 172];
/// Colour of unchanged pixels (`|D| <= t`): neutral white.
pub const NEUTRAL_RGB: [u8; 3] = [255, 255, 255];

/// How colour intensity is scaled with `|D|`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MagnitudeScale {
    /// Full colour at `|D| = 255` levels. Maps are comparable across image pairs.
    #[default]
    Fixed,
    /// Full colour at the largest `|D|` of this pair. Small differences become
    /// visible, but colours are not comparable across pairs.
    Auto,
}

/// Visualization style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RenderStyle {
    /// Diverging map on a neutral background: unchanged pixels white, positive pixels
    /// blend linearly from white to red and negative pixels from white to blue, with
    /// blend factor `|D| / s` (`s` from [`MagnitudeScale`]). **Default.**
    #[default]
    Diverging,
    /// The original Workbench rendering: unchanged pixels show image A; positive
    /// pixels are `(v, 0, 0)` and negative pixels `(0, 0, v)` with
    /// `v = trunc(255 * clip((|D| - t) / max(1, M - t), 0, 1))`, where `M` is the
    /// largest magnitude of that sign (at least 1).
    WorkbenchOverlay,
}

fn lerp(from: [u8; 3], to: [u8; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
    [mix(from[0], to[0]), mix(from[1], to[1]), mix(from[2], to[2])]
}

/// Render the difference map as RGBA8 (`width * height * 4` bytes).
///
/// `a` is required only for [`RenderStyle::WorkbenchOverlay`]; it must have the same
/// size as the result.
pub fn render_rgba(
    result: &DiffResult,
    style: RenderStyle,
    scale: MagnitudeScale,
    a: Option<&RgbPlane<'_>>,
) -> Vec<u8> {
    let t = result.config.tolerance;
    let mut out = Vec::with_capacity(result.signed.len() * 4);
    match style {
        RenderStyle::Diverging => {
            let s = match scale {
                MagnitudeScale::Fixed => 255.0,
                MagnitudeScale::Auto => result
                    .stats
                    .max_positive
                    .max(-result.stats.min_negative)
                    .max(f64::MIN_POSITIVE),
            };
            for &d in &result.signed {
                let rgb = match classify(d, t) {
                    1 => lerp(NEUTRAL_RGB, POSITIVE_RGB, d / s),
                    -1 => lerp(NEUTRAL_RGB, NEGATIVE_RGB, -d / s),
                    _ => NEUTRAL_RGB,
                };
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        RenderStyle::WorkbenchOverlay => {
            let max_pos = result.stats.max_positive.max(1.0);
            let max_neg = (-result.stats.min_negative).max(1.0);
            let level = |m: f64, max: f64| {
                ((m - t) / (max - t).max(1.0)).clamp(0.0, 1.0) * 255.0
            };
            for (i, &d) in result.signed.iter().enumerate() {
                let base = a
                    .map(|img| {
                        let p = &img.data()[3 * i..3 * i + 3];
                        [p[0], p[1], p[2]]
                    })
                    .unwrap_or(NEUTRAL_RGB);
                let rgb = match classify(d, t) {
                    // NumPy `astype(np.uint8)` truncates toward zero.
                    1 => [level(d, max_pos) as u8, 0, 0],
                    -1 => [0, 0, level(-d, max_neg) as u8],
                    _ => base,
                };
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    out
}
