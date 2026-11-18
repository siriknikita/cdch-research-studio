//! Compare the CDCHs of two image files exactly as the Studio's comparison screen does
//! and print the results as JSON (used by scripts/crosscheck_workbench.mjs).
//!
//! ```text
//! cargo run --release -p studio-core --example cdch_compare -- A.png B.png [STEP] > out.json
//! ```

use ferris_cdch::{AlphaPolicy, Analyzer};
use serde_json::json;
use studio_core::cdch::{analyze_single, compare_cdch, CenterMode};
use studio_core::loading::load_image;
use studio_core::prepare::{prepare, Preprocess};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: cdch_compare A B [STEP]");
        std::process::exit(2);
    }
    let step: u32 = args.get(2).map(|s| s.parse()).transpose()?.unwrap_or(1);
    let (a, b) = (load_image(args[0].as_ref())?, load_image(args[1].as_ref())?);
    let analyzer = Analyzer::new();
    let pa = prepare(&a, AlphaPolicy::Ignore, Preprocess::Original);
    let pb = prepare(&b, AlphaPolicy::Ignore, Preprocess::Original);
    let sa = analyze_single(&analyzer, &pa, CenterMode::Archived, step)?;
    let sb = analyze_single(&analyzer, &pb, CenterMode::Archived, step)?;
    let cmp = compare_cdch(sa, sb)?;
    let m = &cmp.metrics;
    println!(
        "{}",
        json!({
            "mae": m.mae, "rmse": m.rmse, "maxAbs": m.max_abs,
            "nonzeroFraction": m.nonzero_fraction, "positiveFraction": m.positive_fraction,
            "negativeFraction": m.negative_fraction, "samples": m.samples,
            "byAngle": cmp.mean_abs_by_angle, "byIntensity": cmp.mean_abs_by_intensity,
            "A": cmp.a.result.matrix().as_slice(), "B": cmp.b.result.matrix().as_slice(),
            "center": [cmp.a.result.params().center.x, cmp.a.result.params().center.y],
            "size": [cmp.a.result.width(), cmp.a.result.height()],
        })
    );
    Ok(())
}
