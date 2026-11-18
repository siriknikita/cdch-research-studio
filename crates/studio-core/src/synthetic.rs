//! Deterministic synthetic test images, so tests and demos never depend on images of
//! unknown licence.

use crate::loading::LoadedImage;

/// A radial pattern with a bright disc, a colour gradient and a dark diagonal band.
/// `variant` shifts the disc and changes the band so pairs differ in a controlled way.
pub fn test_card(width: usize, height: usize, variant: u32) -> LoadedImage {
    let mut rgba = Vec::with_capacity(width * height * 4);
    let shift = variant as f64 * 0.08;
    let (cx, cy) = (width as f64 * (0.45 + shift), height as f64 * 0.5);
    let r0 = width.min(height) as f64 * 0.28;
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = (x as f64, y as f64);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let mut r = (fx / width.max(1) as f64 * 200.0) as u8;
            let mut g = (fy / height.max(1) as f64 * 180.0) as u8 + 30;
            let mut b = 90u8;
            if d < r0 {
                let k = 1.0 - d / r0;
                r = r.saturating_add((k * 120.0) as u8);
                g = g.saturating_add((k * 120.0) as u8);
                b = b.saturating_add((k * 150.0) as u8);
            }
            let band = (x + y + variant as usize * 7) % 41 < 4;
            if band {
                r /= 3;
                g /= 3;
                b /= 3;
            }
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    LoadedImage::from_rgba(
        &format!("test_card_{width}x{height}_v{variant}.png"),
        width,
        height,
        rgba,
    )
    .expect("valid synthetic image")
}

/// Encode a test card as PNG bytes.
pub fn test_card_png(width: usize, height: usize, variant: u32) -> Vec<u8> {
    let img = test_card(width, height, variant);
    crate::export::png_bytes(width, height, &img.rgba).expect("PNG encoding")
}
