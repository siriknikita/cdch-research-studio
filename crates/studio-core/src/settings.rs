//! Persistent user preferences (theme, layout, last parameters). No image paths or
//! personal data are stored.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// File name inside the configuration directory.
pub const SETTINGS_FILE: &str = "settings.json";

/// Environment variable overriding the configuration directory (tests, portable use).
pub const CONFIG_DIR_ENV: &str = "CDCH_STUDIO_CONFIG_DIR";

/// Colour theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Light (default).
    #[default]
    Light,
    /// Dark.
    Dark,
}

/// Side of the window that holds the navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NavSide {
    /// Left (default).
    #[default]
    Left,
    /// Right.
    Right,
}

/// Transparency handling for all analyses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AlphaChoice {
    /// Use stored colours (default; matches the archived pipeline).
    #[default]
    Ignore,
    /// Composite over white.
    OverWhite,
    /// Composite over black.
    OverBlack,
}

impl AlphaChoice {
    /// The Ferris policy.
    pub fn policy(self) -> ferris_cdch::AlphaPolicy {
        match self {
            AlphaChoice::Ignore => ferris_cdch::AlphaPolicy::Ignore,
            AlphaChoice::OverWhite => ferris_cdch::AlphaPolicy::OVER_WHITE,
            AlphaChoice::OverBlack => ferris_cdch::AlphaPolicy::OVER_BLACK,
        }
    }
    /// Index used by the interface.
    pub fn index(self) -> i32 {
        self as i32
    }
    /// From an interface index.
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => AlphaChoice::OverWhite,
            2 => AlphaChoice::OverBlack,
            _ => AlphaChoice::Ignore,
        }
    }
}

/// Preferences, all with defaults so partial or older files load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// File format version.
    pub version: u32,
    /// Colour theme.
    pub theme: Theme,
    /// Interface scale factor (0.8 to 2.0).
    pub ui_scale: f32,
    /// Navigation collapsed to icons.
    pub sidebar_collapsed: bool,
    /// Presentation mode.
    pub presentation_mode: bool,
    /// Navigation side.
    pub nav_side: NavSide,
    /// Last screen (0 single, 1 difference, 2 comparison, 3 settings).
    pub last_screen: i32,
    /// Transparency handling.
    pub alpha: AlphaChoice,
    /// Record source file names in exports.
    pub export_file_names: bool,
    /// Optional overlap avoidance (Windows only).
    pub overlap_avoidance: bool,
    /// Simplified mode: the exact CDCH Workbench interface (default on).
    pub simplified_mode: bool,
    /// Simplified mode: navigation collapsed.
    pub wb_nav_collapsed: bool,
    /// Single-image angle step.
    pub single_angle_step: u32,
    /// Recompute automatically when parameters change.
    pub single_auto_recompute: bool,
    /// Single-image preprocessing index (0 original, 1 fit within 500).
    pub single_preprocess: i32,
    /// Difference measure index (0 luminance, 1 mean RGB, 2 R, 3 G, 4 B).
    pub diff_measure: i32,
    /// Tolerance as entered.
    pub diff_tolerance: f64,
    /// Tolerance entered in percent.
    pub diff_percent: bool,
    /// Histogram bin width.
    pub diff_bin_width: u32,
    /// Map style index (0 diverging, 1 Workbench overlay).
    pub diff_style: i32,
    /// Map scale index (0 fixed, 1 auto).
    pub diff_scale: i32,
    /// Alignment index (0 require equal, 1 resize B to A, 2 resize A to B, 3 crop).
    pub diff_alignment: i32,
    /// Comparison angle step.
    pub compare_angle_step: u32,
    /// Comparison centre index (0 archived, 1 midpoint, 2 relative to screen 1).
    pub compare_center: i32,
    /// Comparison preprocessing index (0 original, 1 256 × 256).
    pub compare_preprocess: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            theme: Theme::Light,
            ui_scale: 1.0,
            sidebar_collapsed: false,
            presentation_mode: false,
            nav_side: NavSide::Left,
            last_screen: 0,
            alpha: AlphaChoice::Ignore,
            export_file_names: true,
            overlap_avoidance: false,
            simplified_mode: true,
            wb_nav_collapsed: false,
            single_angle_step: 1,
            single_auto_recompute: true,
            single_preprocess: 0,
            diff_measure: 0,
            diff_tolerance: 10.0,
            diff_percent: false,
            diff_bin_width: 4,
            diff_style: 0,
            // Auto colour scale (normalized to the largest |D|), like the Workbench map.
            diff_scale: 1,
            diff_alignment: 0,
            compare_angle_step: 1,
            compare_center: 0,
            compare_preprocess: 0,
        }
    }
}

impl Settings {
    /// Clamp every field into its valid range.
    pub fn sanitized(mut self) -> Self {
        let d = Settings::default();
        if !(self.ui_scale.is_finite() && (0.8..=2.0).contains(&self.ui_scale)) {
            self.ui_scale = d.ui_scale;
        }
        self.last_screen = self.last_screen.clamp(0, 3);
        self.single_angle_step = self.single_angle_step.clamp(1, 360);
        self.single_preprocess = self.single_preprocess.clamp(0, 1);
        self.diff_measure = self.diff_measure.clamp(0, 4);
        let max_tol = if self.diff_percent { 100.0 } else { 255.0 };
        if !(self.diff_tolerance.is_finite() && (0.0..=max_tol).contains(&self.diff_tolerance)) {
            self.diff_tolerance = d.diff_tolerance;
            self.diff_percent = false;
        }
        self.diff_bin_width = self.diff_bin_width.clamp(1, 256);
        self.diff_style = self.diff_style.clamp(0, 1);
        self.diff_scale = self.diff_scale.clamp(0, 1);
        self.diff_alignment = self.diff_alignment.clamp(0, 3);
        self.compare_angle_step = self.compare_angle_step.clamp(1, 360);
        self.compare_center = self.compare_center.clamp(0, 2);
        self.compare_preprocess = self.compare_preprocess.clamp(0, 1);
        self
    }
}

/// The configuration directory: `$CDCH_STUDIO_CONFIG_DIR`, else the platform
/// configuration directory joined with `cdch-research-studio`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV) {
        return Some(PathBuf::from(dir));
    }
    dirs::config_dir().map(|d| d.join("cdch-research-studio"))
}

/// Load settings. Missing files give defaults; unreadable or corrupt files give
/// defaults plus a warning (the corrupt file is kept as `settings.json.corrupt`).
pub fn load(dir: &Path) -> (Settings, Option<String>) {
    let path = dir.join(SETTINGS_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => {
            return (
                Settings::default(),
                Some(format!(
                    "Saved preferences could not be read ({e}); defaults are used."
                )),
            )
        }
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(s) => (s.sanitized(), None),
        Err(e) => {
            let _ = std::fs::rename(&path, dir.join("settings.json.corrupt"));
            (
                Settings::default(),
                Some(format!(
                    "Saved preferences were damaged ({e}); defaults are used and the old file was kept as settings.json.corrupt."
                )),
            )
        }
    }
}

/// Save settings atomically (write a temporary file, then rename).
pub fn save(dir: &Path, settings: &Settings) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("settings.json.tmp");
    let text = serde_json::to_string_pretty(settings).map_err(io::Error::other)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, dir.join(SETTINGS_FILE))
}
