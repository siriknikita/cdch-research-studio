//! Research data export.
//!
//! Each export is a new folder containing numerical data (lossless CSV and NumPy
//! `.npy`), visual results (PNG) and a `manifest.json` that records provenance,
//! configuration, definitions and a SHA-256 for every file. Absolute paths are never
//! written; source images are identified by file name (optional) and content hash.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ferris_cdch::INTENSITY_BINS;
use image_diff::render::{render_rgba, MagnitudeScale, RenderStyle};
use image_diff::RgbPlane;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::cdch::{CdchComparison, SingleAnalysis, NONZERO_THRESHOLD};
use crate::loading::{hex, LoadedImage};
use crate::npy::to_npy;
use crate::pixel_diff::PixelComparison;
use crate::prepare::{alpha_policy_id, PreparedImage};
use crate::provenance::{compact_timestamp, Provenance};
use crate::render::{abs_delta_map, cdf_map, signed_delta_map, Raster};

/// Export options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    /// Record source file names (not paths) in the manifest. Content hashes are
    /// always recorded.
    pub include_file_names: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            include_file_names: true,
        }
    }
}

/// One written file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ExportedFile {
    /// File name inside the export folder.
    pub name: String,
    /// What the file contains.
    pub description: String,
    /// Size in bytes.
    pub bytes: u64,
    /// SHA-256 of the contents.
    pub sha256: String,
}

/// Result of an export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportReport {
    /// The created folder.
    pub directory: PathBuf,
    /// Files written, `manifest.json` last.
    pub files: Vec<ExportedFile>,
}

struct Bundle {
    dir: PathBuf,
    files: Vec<ExportedFile>,
}

impl Bundle {
    fn create(parent: &Path, kind: &str) -> io::Result<Self> {
        if !parent.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the selected export location is not a folder",
            ));
        }
        let base = format!("cdch_{kind}_{}", compact_timestamp(SystemTime::now()));
        for k in 1..1000 {
            let name = if k == 1 {
                base.clone()
            } else {
                format!("{base}_{k}")
            };
            let dir = parent.join(name);
            match std::fs::create_dir(&dir) {
                Ok(()) => {
                    return Ok(Self {
                        dir,
                        files: Vec::new(),
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("could not create a unique export folder"))
    }

    fn write(&mut self, name: &str, description: &str, bytes: &[u8]) -> io::Result<()> {
        std::fs::write(self.dir.join(name), bytes)?;
        self.files.push(ExportedFile {
            name: name.to_string(),
            description: description.to_string(),
            bytes: bytes.len() as u64,
            sha256: hex(&Sha256::digest(bytes)),
        });
        Ok(())
    }

    fn finish(mut self, mut manifest: Value) -> io::Result<ExportReport> {
        manifest["files"] = serde_json::to_value(&self.files).map_err(io::Error::other)?;
        let text = serde_json::to_string_pretty(&manifest).map_err(io::Error::other)?;
        std::fs::write(self.dir.join("manifest.json"), &text)?;
        self.files.push(ExportedFile {
            name: "manifest.json".into(),
            description: "Provenance, configuration, definitions and checksums of this export"
                .into(),
            bytes: text.len() as u64,
            sha256: hex(&Sha256::digest(text.as_bytes())),
        });
        Ok(ExportReport {
            directory: self.dir,
            files: self.files,
        })
    }
}

/// Encode an RGBA raster as PNG.
pub fn png_bytes(width: usize, height: usize, rgba: &[u8]) -> io::Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(
            rgba,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(io::Error::other)?;
    Ok(out)
}

fn raster_png(r: &Raster) -> io::Result<Vec<u8>> {
    png_bytes(r.width, r.height, &r.rgba)
}

/// Write a single raster to a PNG file.
pub fn save_png(path: &Path, r: &Raster) -> io::Result<()> {
    std::fs::write(path, raster_png(r)?)
}

fn image_record(
    img: &LoadedImage,
    prepared: Option<&PreparedImage>,
    opts: &ExportOptions,
) -> Value {
    let mut v = json!({
        "file_name": if opts.include_file_names { Value::from(img.file_name.clone()) } else { Value::Null },
        "file_sha256": img.file_sha256,
        "format": img.format,
        "source_color": img.source_color,
        "source_bits_per_channel": img.source_bits_per_channel,
        "has_alpha": img.has_alpha,
        "fully_opaque": img.fully_opaque,
        "source_size": [img.width, img.height],
        "decoded_to": "8-bit RGBA (16-bit sources are rounded to 8 bits by the image crate)",
    });
    if let Some(p) = prepared {
        v["analysed_size"] = json!([p.rgb.width(), p.rgb.height()]);
        v["preprocess"] = serde_json::to_value(p.preprocess).unwrap_or(Value::Null);
        v["preprocess_description"] = p.preprocess.describe().into();
        v["alpha_policy"] = alpha_policy_id(p.alpha).into();
    }
    v
}

const CDCH_SEMANTICS: &str = "Canonical CDCH (Muzyka, ip-1.js) computed by Ferris. Ray i has angle \
i*angle_step degrees; 0 degrees points up (-y) and angles increase clockwise on screen. Samples are \
taken at radius r = 0, 1, ... < image width at Math.round(cx + r*cos), Math.round(cy + r*sin) until \
the first sample outside the image; repeated coordinates count with multiplicity. Intensity is \
Math.round(0.2125 R + 0.7154 G + 0.0721 B). counts[i][b] is the number of samples of ray i with \
intensity b; F[i][b] = (counts[i][0] + ... + counts[i][b]) / ray_length[i], one binary64 division. \
Rays without samples (centre outside the image) are NaN.";

fn single_summary(a: &SingleAnalysis) -> Value {
    let r = &a.result;
    json!({
        "rays": r.n_rays(),
        "total_samples": r.total_samples(),
        "min_ray_length": r.ray_lengths().iter().min(),
        "max_ray_length": r.ray_lengths().iter().max(),
        "empty_rays": r.empty_rays().len(),
    })
}

fn cdch_configuration(a: &SingleAnalysis) -> Value {
    json!({
        "angle_step_deg": a.config.angle_step,
        "rays": a.result.n_rays(),
        "center_mode": a.center_mode.describe(),
        "center": [a.result.params().center.x, a.result.params().center.y],
    })
}

fn matrix_csv(a: &SingleAnalysis) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    a.result.write_matrix_csv(&mut out)?;
    Ok(out)
}

fn counts_csv(a: &SingleAnalysis) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    a.result.write_counts_csv(&mut out)?;
    Ok(out)
}

/// Export a single-image CDCH analysis.
pub fn export_single(
    parent: &Path,
    image: &LoadedImage,
    prepared: &PreparedImage,
    analysis: &SingleAnalysis,
    opts: &ExportOptions,
) -> io::Result<ExportReport> {
    let mut b = Bundle::create(parent, "single")?;
    let r = &analysis.result;
    let rows = r.n_rays();
    b.write(
        "cdch_matrix.csv",
        "Canonical CDCH matrix: one row per ray (angle_deg, ray_length, F_0..F_255); lossless decimal",
        &matrix_csv(analysis)?,
    )?;
    b.write(
        "cdch_counts.csv",
        "Integer intensity histogram per ray (angle_deg, ray_length, count_0..count_255)",
        &counts_csv(analysis)?,
    )?;
    b.write(
        "cdch_matrix.npy",
        "Canonical CDCH matrix, float64, shape (rays, 256)",
        &to_npy(&[rows, INTENSITY_BINS], r.matrix().as_slice())?,
    )?;
    b.write(
        "cdch_counts.npy",
        "Intensity histograms, uint32, shape (rays, 256)",
        &to_npy(&[rows, INTENSITY_BINS], r.counts_flat())?,
    )?;
    b.write(
        "ray_lengths.npy",
        "Samples per ray, uint32, shape (rays,)",
        &to_npy(&[rows], r.ray_lengths())?,
    )?;
    b.write(
        "cdch_map.png",
        "CDCH map: x = ray (angle), y = intensity (0 at bottom), brightness = round(255 F)",
        &raster_png(&cdf_map(r))?,
    )?;
    let manifest = json!({
        "provenance": Provenance::now(),
        "analysis": "single_image_cdch",
        "image": image_record(image, Some(prepared), opts),
        "configuration": cdch_configuration(analysis),
        "summary": single_summary(analysis),
        "semantics": CDCH_SEMANTICS,
        "reproducibility": "Reproducible from the source image identified by file_sha256, the preprocessing and alpha policy recorded under image, the configuration, and the Ferris commit under provenance.",
    });
    b.finish(manifest)
}

/// How a pixel difference was presented to the user (recorded with the export).
#[derive(Clone, Debug, PartialEq)]
pub struct DiffPresentation {
    /// Map style.
    pub style: RenderStyle,
    /// Colour scale.
    pub scale: MagnitudeScale,
    /// The tolerance as the user entered it, e.g. `"10 levels"` or `"5 percent"`.
    pub tolerance_as_entered: String,
}

/// Export a pixel-difference analysis.
pub fn export_pixel_diff(
    parent: &Path,
    a: &LoadedImage,
    b_img: &LoadedImage,
    cmp: &PixelComparison,
    view: &DiffPresentation,
    opts: &ExportOptions,
) -> io::Result<ExportReport> {
    let (style, scale) = (view.style, view.scale);
    let mut b = Bundle::create(parent, "difference")?;
    let r = &cmp.result;
    let h = &r.histograms;
    let total = r.stats.total;
    let (fp, fneg) = (h.positive_fraction(total), h.negative_fraction(total));
    let (cp, cn) = (h.cumulative_positive(), h.cumulative_negative());
    let mut csv = String::from(
        "bin_low,bin_high,bin_center,positive_count,positive_fraction_of_all,negative_count,negative_fraction_of_all,absolute_count,cumulative_positive,cumulative_negative\n",
    );
    for k in 0..h.bins() {
        let _ = writeln!(
            csv,
            "{},{},{:?},{},{:?},{},{:?},{},{:?},{:?}",
            h.edges[k],
            h.edges[k + 1],
            (h.edges[k] + h.edges[k + 1]) as f64 / 2.0,
            h.positive[k],
            fp[k],
            h.negative[k],
            fneg[k],
            h.absolute[k],
            cp[k],
            cn[k]
        );
    }
    b.write(
        "difference_histograms.csv",
        "Magnitude histograms of |D| for positive (D > t) and negative (D < -t) pixels, fractions of all pixels, and cumulative curves normalized per sign",
        csv.as_bytes(),
    )?;
    b.write(
        "signed_difference.npy",
        "Signed difference D = I_A - I_B per pixel, float64, shape (height, width)",
        &to_npy(&[r.height, r.width], &r.signed)?,
    )?;
    let plane = RgbPlane::new(
        cmp.aligned_a.width(),
        cmp.aligned_a.height(),
        cmp.aligned_a.as_bytes(),
    )
    .ok();
    let png = png_bytes(
        r.width,
        r.height,
        &render_rgba(r, style, scale, plane.as_ref()),
    )?;
    b.write(
        "difference_map.png",
        "Difference map: red where A is brighter (D > t), blue where B is brighter (D < -t)",
        &png,
    )?;
    let s = &r.stats;
    let manifest = json!({
        "provenance": Provenance::now(),
        "analysis": "pixel_difference",
        "note": "Pixel differences are a separate analysis from CDCH; they do not involve Ferris.",
        "images": {"A": image_record(a, None, opts), "B": image_record(b_img, None, opts)},
        "configuration": {
            "operand_order": "D = I_A - I_B (A minus B)",
            "measure": r.config.measure.id(),
            "measure_formula": r.config.measure.formula(),
            "tolerance_levels": r.config.tolerance,
            "tolerance_as_entered": view.tolerance_as_entered,
            "bin_width_levels": r.config.bin_width,
            "alignment": cmp.alignment.id(),
            "alignment_note": cmp.alignment_note,
            "alpha_policy": alpha_policy_id(cmp.alpha),
            "compared_size": [r.width, r.height],
            "render_style": format!("{style:?}"),
            "render_scale": format!("{scale:?}"),
        },
        "statistics": {
            "total_pixels": s.total,
            "positive_pixels": s.positive,
            "negative_pixels": s.negative,
            "unchanged_pixels": s.unchanged,
            "positive_fraction": s.positive_fraction(),
            "negative_fraction": s.negative_fraction(),
            "unchanged_fraction": s.unchanged_fraction(),
            "mean_signed": s.mean_signed,
            "mean_abs": s.mean_abs,
            "rms": s.rms,
            "max_positive": s.max_positive,
            "min_negative": s.min_negative,
        },
        "semantics": {
            "classification": "positive if D > t, negative if D < -t, unchanged if |D| <= t",
            "histograms": "bins [e_k, e_k+1) over |D| with edges 0, w, 2w, ..., 256 (NumPy np.histogram semantics); positive/negative histograms count only pixels of that class; *_fraction_of_all divides by all pixels; cumulative_* is the running sum divided by the number of pixels of that class",
        },
        "reproducibility": "Reproducible from both source images (file_sha256), the alignment, alpha policy and configuration recorded here.",
    });
    b.finish(manifest)
}

/// Export a CDCH comparison of two images.
pub fn export_cdch_comparison(
    parent: &Path,
    a: &LoadedImage,
    b_img: &LoadedImage,
    prep_a: &PreparedImage,
    prep_b: &PreparedImage,
    cmp: &CdchComparison,
    opts: &ExportOptions,
) -> io::Result<ExportReport> {
    let mut b = Bundle::create(parent, "comparison")?;
    let rows = cmp.metrics.rays;
    let step = cmp.a.config.angle_step;
    // Workbench-compatible layout (angle_deg, intensity_0..intensity_255), lossless values.
    let mut csv = String::from("angle_deg");
    for v in 0..INTENSITY_BINS {
        let _ = write!(csv, ",intensity_{v}");
    }
    csv.push('\n');
    for i in 0..rows {
        let _ = write!(csv, "{}", i as u32 * step);
        for v in 0..INTENSITY_BINS {
            let _ = write!(csv, ",{:?}", cmp.delta[i * INTENSITY_BINS + v]);
        }
        csv.push('\n');
    }
    b.write(
        "cdch_delta_signed.csv",
        "Signed CDCH difference Delta = F_B - F_A per ray and intensity (Workbench column layout, lossless decimal)",
        csv.as_bytes(),
    )?;
    b.write(
        "cdch_a.npy",
        "CDCH matrix of A, float64, shape (rays, 256)",
        &to_npy(&[rows, INTENSITY_BINS], cmp.a.result.matrix().as_slice())?,
    )?;
    b.write(
        "cdch_b.npy",
        "CDCH matrix of B, float64, shape (rays, 256)",
        &to_npy(&[rows, INTENSITY_BINS], cmp.b.result.matrix().as_slice())?,
    )?;
    b.write(
        "cdch_delta.npy",
        "Delta = F_B - F_A, float64, shape (rays, 256)",
        &to_npy(&[rows, INTENSITY_BINS], &cmp.delta)?,
    )?;
    let mut dist = String::from("delta_low,delta_high,count,cumulative_fraction\n");
    let edges = CdchComparison::delta_edges();
    let cum = image_diff::cumulative_normalized(&cmp.delta_histogram);
    for k in 0..cmp.delta_histogram.len() {
        let _ = writeln!(
            dist,
            "{:?},{:?},{},{:?}",
            edges[k],
            edges[k + 1],
            cmp.delta_histogram[k],
            cum[k]
        );
    }
    b.write(
        "delta_distribution.csv",
        "Distribution of Delta over all finite cells: equal bins on [-1, 1] (last bin closed) and the cumulative fraction",
        dist.as_bytes(),
    )?;
    let scale = cmp.metrics.max_abs;
    b.write(
        "cdch_delta_map.png",
        "Delta map: white 0, red Delta > 0 (B above A), blue Delta < 0, scaled by max |Delta|",
        &raster_png(&signed_delta_map(&cmp.delta, rows, scale))?,
    )?;
    b.write(
        "cdch_abs_delta_map.png",
        "|Delta| map, brightness scaled by max |Delta|",
        &raster_png(&abs_delta_map(&cmp.delta, rows, scale))?,
    )?;
    b.write(
        "cdch_a_map.png",
        "CDCH map of A",
        &raster_png(&cdf_map(&cmp.a.result))?,
    )?;
    b.write(
        "cdch_b_map.png",
        "CDCH map of B",
        &raster_png(&cdf_map(&cmp.b.result))?,
    )?;
    let manifest = json!({
        "provenance": Provenance::now(),
        "analysis": "cdch_comparison",
        "images": {
            "A": image_record(a, Some(prep_a), opts),
            "B": image_record(b_img, Some(prep_b), opts),
        },
        "configuration": {
            "operand_order": "Delta = F_B - F_A (B minus A, as in the Workbench CDCH-difference screen)",
            "A": cdch_configuration(&cmp.a),
            "B": cdch_configuration(&cmp.b),
        },
        "metrics": cmp.metrics,
        "nonzero_threshold": NONZERO_THRESHOLD,
        "mean_abs_by_angle": cmp.mean_abs_by_angle,
        "mean_abs_by_intensity": cmp.mean_abs_by_intensity,
        "semantics": {
            "cdch": CDCH_SEMANTICS,
            "metrics": "computed over finite cells only; mae = mean |Delta|, rmse = sqrt(mean Delta^2); fractions use |Delta| > nonzero_threshold",
            "mean_abs_by_angle": "per ray, mean |Delta| over the 256 intensity bins",
            "mean_abs_by_intensity": "per intensity bin, mean |Delta| over the rays",
        },
        "reproducibility": "Reproducible from both source images (file_sha256), the preprocessing, alpha policy and configuration recorded per image, and the Ferris commit under provenance.",
    });
    b.finish(manifest)
}
