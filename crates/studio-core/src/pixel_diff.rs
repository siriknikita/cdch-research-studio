//! Explicit alignment of two images followed by the [`image_diff`] engine.

use std::sync::atomic::AtomicBool;

use ferris_cdch::{AlphaPolicy, OwnedRgbImage};
use image_diff::{compare, DiffConfig, DiffError, DiffResult, RgbPlane};
use serde::{Deserialize, Serialize};

use crate::loading::LoadedImage;
use crate::prepare::{crop_rgb, prepare, resize_rgb, Preprocess};

/// What to do when A and B differ in size. The default refuses to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    /// Compare only images of identical size (default).
    #[default]
    RequireEqual,
    /// Resize B to A's size (triangle/bilinear filter).
    ResizeBToA,
    /// Resize A to B's size (triangle/bilinear filter).
    ResizeAToB,
    /// Crop both to the common top-left region `min(wA, wB) × min(hA, hB)`.
    CropToCommon,
}

impl Alignment {
    /// Stable identifier for exports.
    pub fn id(self) -> &'static str {
        match self {
            Alignment::RequireEqual => "require_equal",
            Alignment::ResizeBToA => "resize_b_to_a",
            Alignment::ResizeAToB => "resize_a_to_b",
            Alignment::CropToCommon => "crop_to_common_top_left",
        }
    }
}

/// Why a pixel comparison could not be performed.
#[derive(Debug, Clone, PartialEq)]
pub enum PixelDiffError {
    /// Sizes differ and [`Alignment::RequireEqual`] is selected.
    SizeMismatch {
        /// Size of A.
        a: (usize, usize),
        /// Size of B.
        b: (usize, usize),
    },
    /// The difference engine rejected the input.
    Engine(DiffError),
}

impl std::fmt::Display for PixelDiffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PixelDiffError::SizeMismatch { a, b } => write!(
                f,
                "A is {} × {} px and B is {} × {} px. Pixel differences need equal sizes: choose an \
                 alignment (resize B to A, resize A to B, or crop to the common area), or load images \
                 of the same size.",
                a.0, a.1, b.0, b.1
            ),
            PixelDiffError::Engine(DiffError::Cancelled) => write!(f, "Cancelled."),
            PixelDiffError::Engine(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for PixelDiffError {}

/// A completed pixel comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct PixelComparison {
    /// Engine output (signed differences A − B and statistics).
    pub result: DiffResult,
    /// Alignment applied.
    pub alignment: Alignment,
    /// Alpha policy applied to both images.
    pub alpha: AlphaPolicy,
    /// Original sizes of A and B.
    pub source_sizes: [(usize, usize); 2],
    /// What alignment changed, if anything (shown to the user).
    pub alignment_note: Option<String>,
    /// A after alignment (used by the Workbench-style overlay).
    pub aligned_a: OwnedRgbImage,
    /// B after alignment.
    pub aligned_b: OwnedRgbImage,
}

/// Align (only as explicitly requested) and compare.
pub fn compare_pixels(
    a: &LoadedImage,
    b: &LoadedImage,
    alpha: AlphaPolicy,
    alignment: Alignment,
    config: &DiffConfig,
    cancel: Option<&AtomicBool>,
) -> Result<PixelComparison, PixelDiffError> {
    let pa = prepare(a, alpha, Preprocess::Original).rgb;
    let pb = prepare(b, alpha, Preprocess::Original).rgb;
    let (sa, sb) = ((pa.width(), pa.height()), (pb.width(), pb.height()));
    let (pa, pb, note) = if sa == sb {
        (pa, pb, None)
    } else {
        match alignment {
            Alignment::RequireEqual => return Err(PixelDiffError::SizeMismatch { a: sa, b: sb }),
            Alignment::ResizeBToA => {
                let rb = resize_rgb(&pb, sa.0, sa.1);
                let note = format!(
                    "B was resized from {} × {} to {} × {} (bilinear).",
                    sb.0, sb.1, sa.0, sa.1
                );
                (pa, rb, Some(note))
            }
            Alignment::ResizeAToB => {
                let ra = resize_rgb(&pa, sb.0, sb.1);
                let note = format!(
                    "A was resized from {} × {} to {} × {} (bilinear).",
                    sa.0, sa.1, sb.0, sb.1
                );
                (ra, pb, Some(note))
            }
            Alignment::CropToCommon => {
                let (w, h) = (sa.0.min(sb.0), sa.1.min(sb.1));
                let note = format!(
                    "Both images were cropped to the common top-left region of {w} × {h} (A was {} × {}, B was {} × {}).",
                    sa.0, sa.1, sb.0, sb.1
                );
                (crop_rgb(&pa, w, h), crop_rgb(&pb, w, h), Some(note))
            }
        }
    };
    let plane_a =
        RgbPlane::new(pa.width(), pa.height(), pa.as_bytes()).map_err(PixelDiffError::Engine)?;
    let plane_b =
        RgbPlane::new(pb.width(), pb.height(), pb.as_bytes()).map_err(PixelDiffError::Engine)?;
    let result = compare(&plane_a, &plane_b, config, cancel).map_err(PixelDiffError::Engine)?;
    Ok(PixelComparison {
        result,
        alignment,
        alpha,
        source_sizes: [sa, sb],
        alignment_note: note,
        aligned_a: pa,
        aligned_b: pb,
    })
}
