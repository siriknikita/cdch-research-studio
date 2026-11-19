//! Workbench screen-02 numbers for two images as JSON (comparison with the original HTML).
//! cargo run -p studio-core --example wb_diff -- A B GRAY(0|1) PERCENT(0|1) TOL STEP OUT.json
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (ia, ib) = (
        studio_core::loading::load_image(a[0].as_ref()).unwrap(),
        studio_core::loading::load_image(a[1].as_ref()).unwrap(),
    );
    let p = studio_core::workbench::DiffParams {
        grayscale: a[2] == "1",
        percent: a[3] == "1",
        tolerance: a[4].parse().unwrap(),
        scale_b_to_a: false,
        step: a[5].parse().unwrap(),
    };
    let r = studio_core::workbench::pixel_difference(&ia, &ib, &p);
    let v = serde_json::json!({"pos": r.positive, "neg": r.negative, "same": r.same, "rel_pos": r.rel_pos, "rel_neg": r.rel_neg,
        "cdf_pos": r.cdf_pos, "cdf_neg": r.cdf_neg, "centers": r.centers,
        "red": format!("Червоних (A > B): {} ({}%)", studio_core::workbench::py_grouped(r.positive), r.percent_of(r.positive)),
        "result_sum": r.result_rgb.iter().map(|&b| b as u64).sum::<u64>()});
    std::fs::write(&a[6], v.to_string()).unwrap();
}
