//! Application state and workflow coordination. The controller owns the research
//! state, wires interface callbacks to `studio-core`, and keeps heavy work off the
//! event loop through the [`Executor`].

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak as RcWeak};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ferris_cdch::Analyzer;
use slint::{ComponentHandle, Timer, Weak};
use studio_core::cdch::CdchComparison;
use studio_core::loading::LoadedImage;
use studio_core::pixel_diff::PixelComparison;
use studio_core::prepare::PreparedImage;
use studio_core::settings::{self, AlphaChoice, NavSide, Settings, Theme as ThemeChoice};

use crate::dialogs::Dialogs;
use crate::executor::{ExecMode, Executor};
use crate::{compare, difference, single, AppState, AppWindow, Theme};

/// Single-image screen state.
#[derive(Default)]
pub struct SingleData {
    pub image: Option<Arc<LoadedImage>>,
    pub prepared: Option<Arc<PreparedImage>>,
    pub analysis: Option<Arc<studio_core::cdch::SingleAnalysis>>,
    /// Generation counter: results of superseded jobs are discarded.
    pub generation: u64,
    pub load_generation: u64,
}

/// Image-difference screen state.
#[derive(Default)]
pub struct DiffData {
    pub a: Option<Arc<LoadedImage>>,
    pub b: Option<Arc<LoadedImage>>,
    pub result: Option<Arc<PixelComparison>>,
    pub generation: u64,
    pub cancel: Option<Arc<AtomicBool>>,
}

/// CDCH-comparison screen state.
pub struct CompareResult {
    pub prep_a: Arc<PreparedImage>,
    pub prep_b: Arc<PreparedImage>,
    pub cmp: CdchComparison,
}

#[derive(Default)]
pub struct CompareData {
    pub a: Option<Arc<LoadedImage>>,
    pub b: Option<Arc<LoadedImage>>,
    pub result: Option<Arc<CompareResult>>,
    pub generation: u64,
}

pub struct State {
    pub settings: Settings,
    pub single: SingleData,
    pub diff: DiffData,
    pub compare: CompareData,
    /// Simplified (Workbench) mode.
    pub wb: crate::simple::WbData,
}

pub struct Inner {
    pub window: Weak<AppWindow>,
    pub state: RefCell<State>,
    pub dialogs: Box<dyn Dialogs>,
    pub exec: Executor,
    pub analyzer: Analyzer,
    pub config_dir: Option<PathBuf>,
    pub single_debounce: Timer,
    pub diff_debounce: Timer,
    base_scale: Cell<Option<f32>>,
    overlap_timer: Timer,
}

thread_local! {
    static INNER: RefCell<RcWeak<Inner>> = const { RefCell::new(RcWeak::new()) };
}

/// Run `f` with the live controller of this (UI) thread, if any.
pub fn with_inner(f: impl FnOnce(&Rc<Inner>)) {
    let inner = INNER.with(|i| i.borrow().upgrade());
    if let Some(inner) = inner {
        f(&inner);
    }
}

impl Inner {
    pub fn ui(&self) -> Option<AppWindow> {
        self.window.upgrade()
    }

    pub fn alpha(&self) -> ferris_cdch::AlphaPolicy {
        self.state.borrow().settings.alpha.policy()
    }

    pub fn export_options(&self) -> studio_core::export::ExportOptions {
        studio_core::export::ExportOptions {
            include_file_names: self.state.borrow().settings.export_file_names,
        }
    }

    /// Show a dismissible message at the top of the window.
    pub fn notice(&self, text: impl Into<String>, error: bool) {
        if let Some(ui) = self.ui() {
            let g = ui.global::<AppState>();
            g.set_notice(text.into().into());
            g.set_notice_error(error);
        }
    }
}

/// Handle to a running controller. Dropping it detaches the callbacks' target.
pub struct Controller {
    inner: Rc<Inner>,
}

/// Options for [`Controller::new`].
pub struct ControllerOptions {
    pub exec: ExecMode,
    pub dialogs: Box<dyn Dialogs>,
    /// Where preferences are stored; `None` disables persistence.
    pub config_dir: Option<PathBuf>,
}

impl Controller {
    pub fn new(ui: &AppWindow, opts: ControllerOptions) -> Self {
        let (settings, warning) = match &opts.config_dir {
            Some(dir) => settings::load(dir),
            None => (Settings::default(), None),
        };
        let inner = Rc::new(Inner {
            window: ui.as_weak(),
            state: RefCell::new(State {
                settings,
                single: SingleData::default(),
                diff: DiffData::default(),
                compare: CompareData::default(),
                wb: crate::simple::WbData::default(),
            }),
            dialogs: opts.dialogs,
            exec: Executor::new(opts.exec),
            analyzer: Analyzer::new(),
            config_dir: opts.config_dir,
            single_debounce: Timer::default(),
            diff_debounce: Timer::default(),
            base_scale: Cell::new(None),
            overlap_timer: Timer::default(),
        });
        INNER.with(|i| *i.borrow_mut() = Rc::downgrade(&inner));

        set_about(ui);
        apply_settings_to_ui(ui, &inner.state.borrow().settings);
        wire_app(ui);
        single::wire(ui);
        difference::wire(ui);
        compare::wire(ui);
        crate::simple::wire(ui);
        if let Some(w) = warning {
            inner.notice(w, true);
        }
        Self { inner }
    }

    pub fn inner(&self) -> &Rc<Inner> {
        &self.inner
    }

    /// Apply the saved interface scale (call once the window is shown).
    pub fn apply_saved_scale(&self) {
        apply_scale(&self.inner);
    }

    /// Open images given on the command line: the first in the single-image screen
    /// and as A, the second as B.
    pub fn open_paths(&self, paths: &[PathBuf]) {
        if let Some(p) = paths.first() {
            single::load_path(&self.inner, p.clone());
            difference::load_path(&self.inner, true, p.clone());
            compare::load_path(&self.inner, true, p.clone());
        }
        if let Some(p) = paths.get(1) {
            difference::load_path(&self.inner, false, p.clone());
            compare::load_path(&self.inner, false, p.clone());
        }
        crate::simple::open_paths(&self.inner, paths);
    }
}

fn set_about(ui: &AppWindow) {
    let g = ui.global::<AppState>();
    let info = ferris_cdch::build_info();
    g.set_app_version(studio_core::provenance::APP_VERSION.into());
    g.set_ferris_version(info.version.into());
    g.set_ferris_source(studio_core::provenance::FERRIS_SOURCE.into());
    g.set_canonical_sha(info.canonical_sha256.into());
    g.set_platform(format!("{} {}", std::env::consts::OS, std::env::consts::ARCH).into());
    g.set_overlap_available(window_awareness::system_provider().is_some());
    g.set_advanced_available(!crate::simple::SIMPLIFIED_ONLY);
}

fn apply_settings_to_ui(ui: &AppWindow, s: &Settings) {
    let app = ui.global::<AppState>();
    ui.global::<Theme>().set_dark(s.theme == ThemeChoice::Dark);
    app.set_ui_scale(s.ui_scale);
    app.set_sidebar_collapsed(s.sidebar_collapsed);
    app.set_presentation(s.presentation_mode);
    app.set_nav_right(s.nav_side == NavSide::Right);
    app.set_screen(s.last_screen);
    app.set_alpha_choice(s.alpha.index());
    app.set_export_file_names(s.export_file_names);
    app.set_overlap_avoidance(s.overlap_avoidance);
    single::apply_settings(ui, s);
    difference::apply_settings(ui, s);
    compare::apply_settings(ui, s);
    crate::simple::apply_settings(ui, s);
}

/// Read every persisted field back from the interface.
fn settings_from_ui(ui: &AppWindow, previous: &Settings) -> Settings {
    let app = ui.global::<AppState>();
    let mut s = previous.clone();
    s.theme = if ui.global::<Theme>().get_dark() {
        ThemeChoice::Dark
    } else {
        ThemeChoice::Light
    };
    s.ui_scale = app.get_ui_scale();
    s.sidebar_collapsed = app.get_sidebar_collapsed();
    s.presentation_mode = app.get_presentation();
    s.nav_side = if app.get_nav_right() {
        NavSide::Right
    } else {
        NavSide::Left
    };
    s.last_screen = app.get_screen();
    s.alpha = AlphaChoice::from_index(app.get_alpha_choice());
    s.export_file_names = app.get_export_file_names();
    s.overlap_avoidance = app.get_overlap_avoidance();
    single::read_settings(ui, &mut s);
    difference::read_settings(ui, &mut s);
    compare::read_settings(ui, &mut s);
    crate::simple::read_settings(ui, &mut s);
    s.sanitized()
}

/// Persist the current interface state.
pub fn save_settings(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let new = settings_from_ui(&ui, &inner.state.borrow().settings);
    let alpha_changed = new.alpha != inner.state.borrow().settings.alpha;
    inner.state.borrow_mut().settings = new.clone();
    if let Some(dir) = &inner.config_dir {
        if let Err(e) = settings::save(dir, &new) {
            inner.notice(format!("Preferences could not be saved: {e}"), true);
        }
    }
    if alpha_changed {
        // Transparency handling changes the analysed pixels: refresh every screen.
        single::reprepare(inner);
        difference::schedule(inner);
        compare::mark_stale(
            inner,
            "Transparency handling changed — compute again to update.",
        );
    }
}

/// Apply interface scale: user scale × 1.25 in presentation mode, on top of the
/// system scale factor captured the first time.
pub fn apply_scale(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let app = ui.global::<AppState>();
    let base = match inner.base_scale.get() {
        Some(b) => b,
        None => {
            let b = ui.window().scale_factor();
            inner.base_scale.set(Some(b));
            b
        }
    };
    let factor = app.get_ui_scale() * if app.get_presentation() { 1.25 } else { 1.0 };
    let target = base * factor;
    if (ui.window().scale_factor() - target).abs() > 1e-4 {
        let window = ui.window();
        let physical = window.size();
        window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
            scale_factor: target,
        });
        // A scale change alone keeps the old logical size; re-layout for the size the
        // window now has in logical pixels, or content would be drawn larger than it fits.
        window.dispatch_event(slint::platform::WindowEvent::Resized {
            size: slint::LogicalSize::new(
                physical.width as f32 / target,
                physical.height as f32 / target,
            ),
        });
    }
    save_settings(inner);
}

fn wire_app(ui: &AppWindow) {
    let app = ui.global::<AppState>();
    app.on_settings_changed(|| with_inner(save_settings));
    app.on_apply_scale(|| with_inner(apply_scale));
    app.on_dismiss_notice(|| {
        with_inner(|i| {
            if let Some(ui) = i.ui() {
                ui.global::<AppState>().set_notice("".into());
            }
        })
    });
    app.on_restore_standard_layout(|| {
        with_inner(|i| {
            if let Some(ui) = i.ui() {
                let g = ui.global::<AppState>();
                g.set_ui_scale(1.0);
                g.set_presentation(false);
                g.set_sidebar_collapsed(false);
                g.set_nav_right(false);
                g.set_overlap_avoidance(false);
            }
            apply_scale(i);
            update_overlap_timer(i);
        })
    });
    app.on_open_for_current_screen(|| {
        with_inner(
            |i| match i.ui().map(|u| u.global::<AppState>().get_screen()) {
                Some(0) => single::open(i),
                Some(1) => difference::open(i, true),
                Some(2) => compare::open(i, true),
                _ => {}
            },
        )
    });
    app.on_run_current_screen(|| {
        with_inner(
            |i| match i.ui().map(|u| u.global::<AppState>().get_screen()) {
                Some(0) => single::compute(i),
                Some(1) => difference::recompute(i),
                Some(2) => compare::compute(i),
                _ => {}
            },
        )
    });
    app.on_export_current_screen(|| {
        with_inner(
            |i| match i.ui().map(|u| u.global::<AppState>().get_screen()) {
                Some(0) => single::export_bundle(i),
                Some(1) => difference::export_bundle(i),
                Some(2) => compare::export_bundle(i),
                _ => {}
            },
        )
    });
    app.on_overlap_toggled(|| {
        with_inner(|i| {
            save_settings(i);
            update_overlap_timer(i);
        })
    });
}

/// Start or stop the optional overlap check (Windows only; a no-op elsewhere).
pub fn update_overlap_timer(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let enabled = ui.global::<AppState>().get_overlap_avoidance();
    let Some(provider) = window_awareness::system_provider().filter(|_| enabled) else {
        inner.overlap_timer.stop();
        return;
    };
    let provider: Rc<dyn window_awareness::WindowGeometryProvider> = Rc::from(provider);
    inner.overlap_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(2),
        move || {
            with_inner(|i| {
                let Some(ui) = i.ui() else { return };
                let w = ui.window();
                let (pos, size) = (w.position(), w.size());
                let own = window_awareness::Rect::new(
                    pos.x,
                    pos.y,
                    pos.x + size.width as i32,
                    pos.y + size.height as i32,
                );
                let Ok(windows) = provider.external_windows() else {
                    return;
                };
                let obstructions: Vec<_> = windows.iter().map(|w| w.bounds).collect();
                let g = ui.global::<AppState>();
                let current = if g.get_nav_right() {
                    window_awareness::Side::Right
                } else {
                    window_awareness::Side::Left
                };
                let nav_width = (90.0 * w.scale_factor()) as i32;
                let side =
                    window_awareness::recommend_side(&own, nav_width, &obstructions, current, 0.3);
                if side != current {
                    g.set_nav_right(side == window_awareness::Side::Right);
                    save_settings(i);
                }
            })
        },
    );
}
