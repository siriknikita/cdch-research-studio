//! Formatting and image-conversion helpers.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Largest side of images handed to the interface for display. Analyses always use
/// full-resolution data; only the on-screen texture is reduced.
pub const DISPLAY_MAX_SIDE: u32 = 2048;

/// RGBA bytes to a display buffer, downscaled (triangle filter) if larger than
/// [`DISPLAY_MAX_SIDE`].
pub fn display_buffer(rgba: &[u8], width: usize, height: usize) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = (width as u32, height as u32);
    if w <= DISPLAY_MAX_SIDE && h <= DISPLAY_MAX_SIDE {
        return SharedPixelBuffer::clone_from_slice(rgba, w, h);
    }
    let scale = DISPLAY_MAX_SIDE as f64 / w.max(h) as f64;
    let (tw, th) = (
        ((w as f64 * scale) as u32).max(1),
        ((h as f64 * scale) as u32).max(1),
    );
    let buf = image::RgbaImage::from_raw(w, h, rgba.to_vec()).expect("valid RGBA");
    let small = image::imageops::resize(&buf, tw, th, image::imageops::FilterType::Triangle);
    SharedPixelBuffer::clone_from_slice(small.as_raw(), tw, th)
}

/// Packed RGB to a display buffer.
pub fn display_buffer_rgb(
    rgb: &[u8],
    width: usize,
    height: usize,
) -> SharedPixelBuffer<Rgba8Pixel> {
    let rgba: Vec<u8> = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    display_buffer(&rgba, width, height)
}

pub fn to_image(buf: SharedPixelBuffer<Rgba8Pixel>) -> Image {
    Image::from_rgba8(buf)
}

/// Fixed-point with `digits` decimals; `NaN` and infinities spelled out.
pub fn fixed(v: f64, digits: usize) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v.is_infinite() {
        if v > 0.0 {
            "∞".into()
        } else {
            "−∞".into()
        }
    } else {
        format!("{v:.digits$}")
    }
}

/// Percentage with two decimals.
pub fn percent(fraction: f64) -> String {
    format!("{:.2} %", fraction * 100.0)
}

/// Thousands separated by thin spaces.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    out
}

/// Round half up to an integer (JavaScript `Math.round` for finite inputs).
pub fn round_half_up(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Shortest representation that parses back to the same value.
pub fn exact(v: f64) -> String {
    format!("{v:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(grouped(1234567), "1\u{2009}234\u{2009}567");
        assert_eq!(grouped(999), "999");
        assert_eq!(percent(0.12345), "12.35 %");
        assert_eq!(fixed(f64::NAN, 3), "NaN");
        assert_eq!(round_half_up(2.5), 3.0);
        assert_eq!(round_half_up(-0.5), 0.0);
        assert_eq!(exact(0.1), "0.1");
    }

    #[test]
    fn display_buffers_are_bounded() {
        let big = vec![7u8; 3000 * 10 * 4];
        let b = display_buffer(&big, 3000, 10);
        assert_eq!((b.width(), b.height()), (2048, 6));
        let small = display_buffer_rgb(&[1, 2, 3], 1, 1);
        assert_eq!((small.width(), small.height()), (1, 1));
    }
}
