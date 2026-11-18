//! Explicit preprocessing between a decoded image and the CDCH input.
//!
//! Order of operations: alpha removal (Ferris [`AlphaPolicy`]) first, then the optional
//! resize, so resampling never mixes transparent and opaque colours. Nothing here
//! happens unless the user selects it; the chosen steps are recorded with results.

use ferris_cdch::{AlphaPolicy, OwnedRgbImage, RgbaImage};
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use crate::loading::LoadedImage;

/// Optional geometric preprocessing before CDCH.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Preprocess {
    /// Use the decoded pixels unchanged (default).
    #[default]
    Original,
    /// Downscale (never upscale) to fit within `max × max`, keeping the aspect ratio,
    /// with the size rule of the Workbench canvas: `scale = min(max/w, max/h, 1)`,
    /// new size `floor(w * scale) × floor(h * scale)` (at least 1).
    FitWithin {
        /// Bounding size in pixels (the Workbench uses 500).
        max: u32,
    },
    /// Resize to exactly `width × height` (the Workbench CDCH-difference screen uses
    /// 256 × 256), ignoring the aspect ratio.
    Resize {
        /// Target width.
        width: u32,
        /// Target height.
        height: u32,
    },
}

impl Preprocess {
    /// The Workbench single-image canvas: fit within 500 × 500.
    pub const WORKBENCH_CANVAS: Preprocess = Preprocess::FitWithin { max: 500 };
    /// The Workbench CDCH-difference protocol: 256 × 256.
    pub const WORKBENCH_256: Preprocess = Preprocess::Resize {
        width: 256,
        height: 256,
    };

    /// Target size for a source of `w × h`.
    pub fn target_size(self, w: usize, h: usize) -> (usize, usize) {
        match self {
            Preprocess::Original => (w, h),
            Preprocess::FitWithin { max } => {
                let m = max as f64;
                let scale = (m / w as f64).min(m / h as f64).min(1.0);
                (
                    ((w as f64 * scale).floor() as usize).max(1),
                    ((h as f64 * scale).floor() as usize).max(1),
                )
            }
            Preprocess::Resize { width, height } => (width.max(1) as usize, height.max(1) as usize),
        }
    }

    /// Human-readable description for the interface and exports.
    pub fn describe(self) -> String {
        match self {
            Preprocess::Original => "original pixels (no resizing)".into(),
            Preprocess::FitWithin { max } => format!(
                "downscaled to fit within {max} × {max} (triangle/bilinear filter, Workbench canvas rule)"
            ),
            Preprocess::Resize { width, height } => {
                format!("resized to {width} × {height} (triangle/bilinear filter)")
            }
        }
    }
}

/// Stable identifier of an alpha policy for exports.
pub fn alpha_policy_id(p: AlphaPolicy) -> String {
    match p {
        AlphaPolicy::Ignore => "ignore".into(),
        AlphaPolicy::CompositeOver {
            background: [255, 255, 255],
        } => "composite_over_white".into(),
        AlphaPolicy::CompositeOver {
            background: [0, 0, 0],
        } => "composite_over_black".into(),
        AlphaPolicy::CompositeOver {
            background: [r, g, b],
        } => format!("composite_over_rgb_{r}_{g}_{b}"),
    }
}

/// Human-readable alpha policy.
pub fn alpha_policy_text(p: AlphaPolicy) -> String {
    match p {
        AlphaPolicy::Ignore => "transparency ignored (stored colours used)".into(),
        AlphaPolicy::CompositeOver {
            background: [255, 255, 255],
        } => "transparency composited over white".into(),
        AlphaPolicy::CompositeOver {
            background: [0, 0, 0],
        } => "transparency composited over black".into(),
        AlphaPolicy::CompositeOver { background } => {
            format!("transparency composited over {background:?}")
        }
    }
}

/// The CDCH input derived from a loaded image.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedImage {
    /// The 8-bit RGB pixels passed to Ferris.
    pub rgb: OwnedRgbImage,
    /// Size of the decoded source.
    pub source_size: (usize, usize),
    /// Geometric preprocessing applied.
    pub preprocess: Preprocess,
    /// Alpha policy applied.
    pub alpha: AlphaPolicy,
}

impl PreparedImage {
    /// True when the pixels differ in geometry from the source.
    pub fn resized(&self) -> bool {
        (self.rgb.width(), self.rgb.height()) != self.source_size
    }
}

/// Apply the alpha policy, then the preprocessing.
pub fn prepare(img: &LoadedImage, alpha: AlphaPolicy, preprocess: Preprocess) -> PreparedImage {
    let rgba = RgbaImage::new(img.width, img.height, &img.rgba)
        .expect("LoadedImage guarantees a valid RGBA buffer");
    let rgb = OwnedRgbImage::from_rgba(&rgba, alpha);
    let (tw, th) = preprocess.target_size(img.width, img.height);
    let rgb = if (tw, th) == (img.width, img.height) {
        rgb
    } else {
        resize_rgb(&rgb, tw, th)
    };
    PreparedImage {
        rgb,
        source_size: (img.width, img.height),
        preprocess,
        alpha,
    }
}

/// Resize packed RGB with the `image` crate's triangle (bilinear) filter.
pub fn resize_rgb(src: &OwnedRgbImage, width: usize, height: usize) -> OwnedRgbImage {
    let buf = image::RgbImage::from_raw(
        src.width() as u32,
        src.height() as u32,
        src.as_bytes().to_vec(),
    )
    .expect("valid RGB buffer");
    let out = image::imageops::resize(&buf, width as u32, height as u32, FilterType::Triangle);
    OwnedRgbImage::new(width, height, out.into_raw()).expect("resize produces a valid buffer")
}

/// Copy the top-left `width × height` region.
pub fn crop_rgb(src: &OwnedRgbImage, width: usize, height: usize) -> OwnedRgbImage {
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        let start = y * src.width() * 3;
        data.extend_from_slice(&src.as_bytes()[start..start + width * 3]);
    }
    OwnedRgbImage::new(width, height, data).expect("crop within bounds")
}
