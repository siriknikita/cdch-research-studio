//! Image loading with explicit resource limits. Files are only decoded, never executed.

use std::fmt;
use std::io::Cursor;
use std::path::Path;

use image::{ImageDecoder, ImageReader, Limits};
use sha2::{Digest, Sha256};

/// Largest accepted file size (bytes).
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// Largest accepted width or height (pixels).
pub const MAX_DIMENSION: u32 = 16_384;
/// Largest accepted pixel count.
pub const MAX_PIXELS: u64 = 100_000_000;
/// Largest decoder allocation (bytes).
pub const MAX_DECODER_ALLOC: u64 = 2 * 1024 * 1024 * 1024;

/// File extensions offered in open dialogs.
pub const SUPPORTED_EXTENSIONS: &[&str] =
    &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif"];

/// Why an image could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The file could not be read.
    Io(String),
    /// The file is larger than [`MAX_FILE_BYTES`].
    FileTooLarge { bytes: u64 },
    /// The image exceeds [`MAX_DIMENSION`] or [`MAX_PIXELS`].
    ImageTooLarge { width: u32, height: u32 },
    /// The format is not recognized or not supported.
    Unsupported(String),
    /// The data is corrupt or truncated.
    Decode(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "The file could not be read: {e}"),
            LoadError::FileTooLarge { bytes } => write!(
                f,
                "The file is {:.0} MB; the limit is {} MB.",
                *bytes as f64 / 1e6,
                MAX_FILE_BYTES / 1_000_000
            ),
            LoadError::ImageTooLarge { width, height } => write!(
                f,
                "The image is {width} × {height} pixels; the limit is {MAX_DIMENSION} pixels per side and {} megapixels.",
                MAX_PIXELS / 1_000_000
            ),
            LoadError::Unsupported(e) => write!(
                f,
                "This file is not a supported image (PNG, JPEG, WebP, BMP, TIFF, GIF): {e}"
            ),
            LoadError::Decode(e) => write!(f, "The image data is damaged or incomplete: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// A decoded image, converted to 8-bit straight-alpha RGBA, with its metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedImage {
    /// File name without directories (absolute paths are never stored).
    pub file_name: String,
    /// SHA-256 of the file bytes, hex.
    pub file_sha256: String,
    /// Detected container format, e.g. `"Png"`.
    pub format: String,
    /// Colour type as stored in the file, e.g. `"Rgb8"`, `"Rgba16"`, `"L8"`.
    pub source_color: String,
    /// Bits per channel in the file.
    pub source_bits_per_channel: u16,
    /// Whether the file has an alpha channel.
    pub has_alpha: bool,
    /// Whether every pixel is fully opaque.
    pub fully_opaque: bool,
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// `width * height * 4` bytes of 8-bit straight RGBA.
    pub rgba: Vec<u8>,
}

impl LoadedImage {
    /// Short description, e.g. `"640 × 480 px · Png · Rgba8 (alpha)"`.
    pub fn summary(&self) -> String {
        format!(
            "{} × {} px · {} · {}{}",
            self.width,
            self.height,
            self.format.to_uppercase(),
            self.source_color,
            if !self.has_alpha {
                ""
            } else if self.fully_opaque {
                " (alpha, fully opaque)"
            } else {
                " (alpha, has transparency)"
            }
        )
    }

    /// Build an image from RGBA bytes already in memory (tests, generated data).
    pub fn from_rgba(
        name: &str,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    ) -> Result<Self, LoadError> {
        if width == 0 || height == 0 || rgba.len() != width * height * 4 {
            return Err(LoadError::Decode(format!(
                "{width}x{height} RGBA needs {} bytes, got {}",
                width * height * 4,
                rgba.len()
            )));
        }
        let fully_opaque = rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        Ok(Self {
            file_name: name.to_string(),
            file_sha256: hex(&Sha256::digest(&rgba)),
            format: "memory".into(),
            source_color: "Rgba8".into(),
            source_bits_per_channel: 8,
            has_alpha: true,
            fully_opaque,
            width,
            height,
            rgba,
        })
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Read and decode an image file.
pub fn load_image(path: &Path) -> Result<LoadedImage, LoadError> {
    let meta = std::fs::metadata(path).map_err(|e| LoadError::Io(e.to_string()))?;
    if !meta.is_file() {
        return Err(LoadError::Io("not a regular file".into()));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(LoadError::FileTooLarge { bytes: meta.len() });
    }
    let bytes = std::fs::read(path).map_err(|e| LoadError::Io(e.to_string()))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".into());
    load_image_bytes(&name, &bytes)
}

/// Decode an image held in memory. `name` is recorded as the file name.
pub fn load_image_bytes(name: &str, bytes: &[u8]) -> Result<LoadedImage, LoadError> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(LoadError::FileTooLarge {
            bytes: bytes.len() as u64,
        });
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODER_ALLOC);

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| LoadError::Io(e.to_string()))?;
    let format = reader
        .format()
        .ok_or_else(|| LoadError::Unsupported("unknown file signature".into()))?;

    // Check the declared size before allocating any pixel memory.
    let mut decoder = reader.into_decoder().map_err(|e| classify(e, format))?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 {
        return Err(LoadError::Decode("image has no pixels".into()));
    }
    if w > MAX_DIMENSION || h > MAX_DIMENSION || w as u64 * h as u64 > MAX_PIXELS {
        return Err(LoadError::ImageTooLarge {
            width: w,
            height: h,
        });
    }
    decoder
        .set_limits(limits)
        .map_err(|e| classify(e, format))?;
    let image = image::DynamicImage::from_decoder(decoder).map_err(|e| classify(e, format))?;

    let color = image.color();
    let rgba = image.to_rgba8().into_raw();
    let fully_opaque = !color.has_alpha() || rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    Ok(LoadedImage {
        file_name: name.to_string(),
        file_sha256: hex(&Sha256::digest(bytes)),
        format: format!("{format:?}"),
        source_color: format!("{color:?}"),
        source_bits_per_channel: color.bits_per_pixel() / color.channel_count() as u16,
        has_alpha: color.has_alpha(),
        fully_opaque,
        width: w as usize,
        height: h as usize,
        rgba,
    })
}

fn classify(e: image::ImageError, format: image::ImageFormat) -> LoadError {
    use image::ImageError as E;
    match e {
        E::Unsupported(u) => LoadError::Unsupported(format!("{format:?}: {u}")),
        E::Limits(l) => LoadError::Decode(format!("decoder limit exceeded: {l}")),
        E::IoError(io) => LoadError::Decode(io.to_string()),
        other => LoadError::Decode(other.to_string()),
    }
}
