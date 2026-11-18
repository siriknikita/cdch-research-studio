//! Headless end-to-end check used as a release smoke test: no window, no network.
//! Generates synthetic images, runs all three analyses through `studio-core` and Ferris,
//! exports them and verifies the files. Returns a human-readable report.

use std::path::Path;

use ferris_cdch::{AlphaPolicy, Analyzer};
use image_diff::render::{MagnitudeScale, RenderStyle};
use image_diff::DiffConfig;
use studio_core::cdch::{analyze_single, compare_cdch, CenterMode};
use studio_core::export::{
    export_cdch_comparison, export_pixel_diff, export_single, DiffPresentation, ExportOptions,
};
use studio_core::loading::load_image;
use studio_core::pixel_diff::{compare_pixels, Alignment};
use studio_core::prepare::{prepare, Preprocess};
use studio_core::synthetic::test_card_png;

pub fn run(work: &Path) -> Result<String, String> {
    let mut log = Vec::new();
    std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let (pa, pb) = (work.join("selftest_a.png"), work.join("selftest_b.png"));
    std::fs::write(&pa, test_card_png(160, 120, 0)).map_err(|e| e.to_string())?;
    std::fs::write(&pb, test_card_png(160, 120, 1)).map_err(|e| e.to_string())?;
    let a = load_image(&pa).map_err(|e| e.to_string())?;
    let b = load_image(&pb).map_err(|e| e.to_string())?;
    log.push(format!("decoded {} and {}", a.summary(), b.summary()));

    let analyzer = Analyzer::new();
    let prep_a = prepare(&a, AlphaPolicy::Ignore, Preprocess::Original);
    let prep_b = prepare(&b, AlphaPolicy::Ignore, Preprocess::Original);
    let sa =
        analyze_single(&analyzer, &prep_a, CenterMode::Archived, 1).map_err(|e| e.to_string())?;
    if !(sa.result.is_complete() && sa.result.n_rays() == 360) {
        return Err("unexpected CDCH shape".into());
    }
    log.push(format!(
        "CDCH: {} rays, {} samples, {} µs",
        sa.result.n_rays(),
        sa.result.total_samples(),
        sa.compute_micros
    ));
    let r1 = export_single(work, &a, &prep_a, &sa, &ExportOptions::default())
        .map_err(|e| e.to_string())?;
    log.push(format!("single export: {} files", r1.files.len()));

    let diff = compare_pixels(
        &a,
        &b,
        AlphaPolicy::Ignore,
        Alignment::RequireEqual,
        &DiffConfig::default(),
        None,
    )
    .map_err(|e| e.to_string())?;
    let s = &diff.result.stats;
    log.push(format!(
        "pixel difference: {} red, {} blue, {} unchanged",
        s.positive, s.negative, s.unchanged
    ));
    let view = DiffPresentation {
        style: RenderStyle::Diverging,
        scale: MagnitudeScale::Fixed,
        tolerance_as_entered: "10 levels".into(),
    };
    let r2 = export_pixel_diff(work, &a, &b, &diff, &view, &ExportOptions::default())
        .map_err(|e| e.to_string())?;
    log.push(format!("difference export: {} files", r2.files.len()));

    let sb =
        analyze_single(&analyzer, &prep_b, CenterMode::Archived, 1).map_err(|e| e.to_string())?;
    let cmp = compare_cdch(sa, sb).map_err(|e| e.to_string())?;
    log.push(format!(
        "CDCH comparison: MAE {:.6}, max |Δ| {:.6}",
        cmp.metrics.mae, cmp.metrics.max_abs
    ));
    let r3 = export_cdch_comparison(
        work,
        &a,
        &b,
        &prep_a,
        &prep_b,
        &cmp,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    log.push(format!("comparison export: {} files", r3.files.len()));

    for r in [&r1, &r2, &r3] {
        for f in &r.files {
            let len = std::fs::metadata(r.directory.join(&f.name))
                .map_err(|e| e.to_string())?
                .len();
            if len != f.bytes || len == 0 {
                return Err(format!("export file {} has unexpected size", f.name));
            }
        }
    }
    log.push(format!(
        "Ferris {} ({}), CDCH Research Studio {}",
        ferris_cdch::VERSION,
        studio_core::provenance::FERRIS_SOURCE,
        studio_core::provenance::APP_VERSION
    ));
    log.push("SELF_TEST_OK".into());
    Ok(log.join("\n"))
}
