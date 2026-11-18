//! Latency of each stage of the Studio pipeline on synthetic images (no GUI).
//!
//! ```text
//! cargo run --release -p studio-core --example pipeline_bench [REPEATS]
//! ```
//! Prints one JSON object. Each stage is timed separately (median of REPEATS runs, after
//! one warm-up run); "complete" is load + prepare + CDCH + map for one image.

use std::time::Instant;

use ferris_cdch::{AlphaPolicy, Analyzer};
use image_diff::DiffConfig;
use serde_json::json;
use studio_core::cdch::{analyze_single, compare_cdch, CenterMode};
use studio_core::export::{export_single, ExportOptions};
use studio_core::loading::load_image_bytes;
use studio_core::pixel_diff::{compare_pixels, Alignment};
use studio_core::prepare::{prepare, Preprocess};
use studio_core::render::cdf_map;
use studio_core::synthetic::test_card_png;

fn median_ms(repeats: usize, mut f: impl FnMut()) -> f64 {
    f();
    let mut v: Vec<f64> = (0..repeats)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn main() {
    let repeats: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(15);
    let tmp = std::env::temp_dir().join("studio-pipeline-bench");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut rows = Vec::new();
    for (w, h) in [(256usize, 256usize), (1024, 1024), (4000, 3000)] {
        let (png_a, png_b) = (test_card_png(w, h, 0), test_card_png(w, h, 1));
        let a = load_image_bytes("a.png", &png_a).unwrap();
        let b = load_image_bytes("b.png", &png_b).unwrap();
        let pa = prepare(&a, AlphaPolicy::Ignore, Preprocess::Original);
        let pb = prepare(&b, AlphaPolicy::Ignore, Preprocess::Original);
        let analyzer = Analyzer::new();
        let sa = analyze_single(&analyzer, &pa, CenterMode::Archived, 1).unwrap();
        let sb = analyze_single(&analyzer, &pb, CenterMode::Archived, 1).unwrap();

        let decode = median_ms(repeats, || drop(load_image_bytes("a.png", &png_a).unwrap()));
        let prep = median_ms(repeats, || {
            drop(prepare(&a, AlphaPolicy::Ignore, Preprocess::Original))
        });
        // Warm plan cache (the Studio reuses one Analyzer).
        let cdch = median_ms(repeats, || {
            drop(analyze_single(&analyzer, &pa, CenterMode::Archived, 1).unwrap())
        });
        let cold = median_ms(repeats.min(5), || {
            drop(analyze_single(&Analyzer::new(), &pa, CenterMode::Archived, 1).unwrap())
        });
        let map = median_ms(repeats, || drop(cdf_map(&sa.result)));
        let complete = median_ms(repeats, || {
            let img = load_image_bytes("a.png", &png_a).unwrap();
            let p = prepare(&img, AlphaPolicy::Ignore, Preprocess::Original);
            let s = analyze_single(&analyzer, &p, CenterMode::Archived, 1).unwrap();
            drop(cdf_map(&s.result));
        });
        let compare = median_ms(repeats, || {
            drop(compare_cdch(sa.clone(), sb.clone()).unwrap())
        });
        let diff = median_ms(repeats.min(9), || {
            drop(
                compare_pixels(
                    &a,
                    &b,
                    AlphaPolicy::Ignore,
                    Alignment::RequireEqual,
                    &DiffConfig::default(),
                    None,
                )
                .unwrap(),
            )
        });
        let export = median_ms(repeats.min(5), || {
            let r = export_single(&tmp, &a, &pa, &sa, &ExportOptions::default()).unwrap();
            std::fs::remove_dir_all(r.directory).unwrap();
        });
        rows.push(json!({
            "size": [w, h], "samples": sa.result.total_samples(),
            "ms": {
                "decode_png": decode, "prepare_rgb": prep,
                "cdch_ferris_warm_plan": cdch, "cdch_ferris_cold_plan": cold,
                "cdch_map_render": map, "complete_single_image": complete,
                "cdch_comparison_metrics": compare, "pixel_difference": diff,
                "export_single_bundle": export,
            }
        }));
    }
    let host = json!({
        "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
        "threads_used": 1, "repeats": repeats,
        "ferris": ferris_cdch::VERSION,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"host": host, "results": rows})).unwrap()
    );
}
