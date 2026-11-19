//! File dialogs behind a trait, so tests and automated runs can script them.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

use studio_core::loading::SUPPORTED_EXTENSIONS;

pub trait Dialogs {
    /// Ask for an image file to open.
    fn open_image(&self, title: &str) -> Option<PathBuf>;
    /// Ask for a folder in which an export folder will be created.
    fn export_folder(&self) -> Option<PathBuf>;
    /// Ask for a PNG file name.
    fn save_png(&self, default_name: &str) -> Option<PathBuf> {
        self.save_as(default_name, "PNG image", "png")
    }
    /// Ask for a file name to save, with one file type.
    fn save_as(&self, default_name: &str, kind: &str, ext: &str) -> Option<PathBuf>;
}

/// Native dialogs (rfd). On Linux these use the XDG desktop portal or GTK.
pub struct NativeDialogs;

impl Dialogs for NativeDialogs {
    fn open_image(&self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter("Images", SUPPORTED_EXTENSIONS)
            .pick_file()
    }
    fn export_folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Choose where to create the export folder")
            .pick_folder()
    }
    fn save_as(&self, default_name: &str, kind: &str, ext: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_file_name(default_name)
            .add_filter(kind, &[ext])
            .save_file()
    }
}

/// Pre-recorded answers (tests, screenshot mode). An empty queue means "cancelled".
#[derive(Default)]
pub struct ScriptedDialogs {
    pub opens: RefCell<VecDeque<PathBuf>>,
    pub export_dir: RefCell<Option<PathBuf>>,
    pub png_path: RefCell<Option<PathBuf>>,
}

impl ScriptedDialogs {
    pub fn push_open(&self, p: impl Into<PathBuf>) {
        self.opens.borrow_mut().push_back(p.into());
    }
}

impl Dialogs for std::rc::Rc<ScriptedDialogs> {
    fn open_image(&self, _title: &str) -> Option<PathBuf> {
        self.opens.borrow_mut().pop_front()
    }
    fn export_folder(&self) -> Option<PathBuf> {
        self.export_dir.borrow().clone()
    }
    fn save_as(&self, default_name: &str, _kind: &str, _ext: &str) -> Option<PathBuf> {
        // `png_path` is used for PNGs; other files go next to it under their default name.
        let png = self.png_path.borrow().clone()?;
        if default_name.ends_with(".png") {
            Some(png)
        } else {
            Some(png.with_file_name(default_name))
        }
    }
}
