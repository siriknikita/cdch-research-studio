//! # studio-core
//!
//! The research logic of CDCH Research Studio, independent of any user interface:
//!
//! * [`loading`]: decoding image files with resource limits;
//! * [`prepare`]: explicit alpha handling and optional resizing;
//! * [`cdch`]: single-image CDCH and CDCH comparisons (all CDCH values from Ferris);
//! * [`pixel_diff`]: explicit alignment plus the separate [`image_diff`] engine;
//! * [`render`]: CDCH maps and chart geometry;
//! * [`export`]: CSV / NumPy / PNG bundles with provenance;
//! * [`settings`]: persistent preferences.
//!
//! Nothing here performs network access.

#![forbid(unsafe_code)]

pub mod canvas_digits;
pub mod cdch;
pub mod export;
pub mod loading;
pub mod npy;
pub mod pixel_diff;
pub mod prepare;
pub mod provenance;
pub mod render;
pub mod settings;
pub mod synthetic;
pub mod workbench;

pub use ferris_cdch;
pub use image_diff;
