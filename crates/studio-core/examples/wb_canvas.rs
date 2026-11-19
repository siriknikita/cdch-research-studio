//! Render the Workbench screen-01 histogram canvas for an image (used to compare with
//! the original HTML in a browser).
//!
//! cargo run -p studio-core --example wb_canvas -- IMAGE X Y STEP OUT.png
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let img = studio_core::loading::load_image(a[0].as_ref()).expect("image");
    let canvas = studio_core::workbench::single_canvas(&img);
    let (x, y, step): (f64, f64, u32) = (
        a[1].parse().unwrap(),
        a[2].parse().unwrap(),
        a[3].parse().unwrap(),
    );
    let r = studio_core::workbench::single_cdch(&ferris_cdch::Analyzer::new(), &canvas, x, y, step)
        .expect("cdch");
    let px = studio_core::workbench::histogram_canvas(&r);
    let png = studio_core::export::png_bytes(
        studio_core::workbench::HIST_W,
        studio_core::workbench::HIST_H,
        &px,
    )
    .unwrap();
    std::fs::write(&a[4], png).unwrap();
}
