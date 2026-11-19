//! Workbench screen-03 exports for two images (comparison with the original HTML).
//! cargo run -p studio-core --example wb_pair -- A B STEP OUT_DIR
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (ia, ib) = (
        studio_core::loading::load_image(a[0].as_ref()).unwrap(),
        studio_core::loading::load_image(a[1].as_ref()).unwrap(),
    );
    let r = studio_core::workbench::cdch_pair(
        &ferris_cdch::Analyzer::new(),
        &ia,
        &ib,
        a[2].parse().unwrap(),
        (128.0, 128.0),
    )
    .unwrap();
    let out = std::path::Path::new(&a[3]);
    std::fs::write(
        out.join("cdch_difference_stats.json"),
        studio_core::workbench::stats_json(&r),
    )
    .unwrap();
    std::fs::write(
        out.join("cdch_difference_signed.csv"),
        studio_core::workbench::signed_csv(&r),
    )
    .unwrap();
    let px = studio_core::workbench::draw_map(
        &r.signed,
        r.rays,
        studio_core::workbench::MapMode::Signed,
        r.max_abs,
    );
    std::fs::write(
        out.join("cdch_difference_signed.png"),
        studio_core::export::png_bytes(r.rays, 256, &px).unwrap(),
    )
    .unwrap();
}
