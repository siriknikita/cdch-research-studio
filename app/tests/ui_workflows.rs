//! Interface and end-to-end workflow tests on Slint's testing backend.
//!
//! The real `AppWindow` and controller are used; buttons are found through their
//! accessibility labels and activated through the accessibility default action, so
//! the tests also check that controls are exposed to assistive technology. Work runs
//! inline (no worker thread) and dialogs are scripted, which makes runs deterministic.
//! Native file dialogs, OS drag-and-drop and GPU rendering are not exercised here;
//! see docs/TESTING.md for the manual checks.
//!
//! The scenario switches to the advanced interface, so it does not apply to builds
//! with the `simplified-only` feature.
//!
//! The Slint platform can be initialised once per process, so all scenarios run in
//! one test function, in order.
#![cfg(not(feature = "simplified-only"))]

use std::path::{Path, PathBuf};
use std::rc::Rc;

use cdch_research_studio::dialogs::ScriptedDialogs;
use cdch_research_studio::{
    AppState, AppWindow, CompareState, Controller, ControllerOptions, DiffState, ExecMode,
    SingleState, Theme, WbState,
};
use i_slint_backend_testing::ElementHandle;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};
use studio_core::synthetic::test_card_png;
use studio_core::workbench as wb;

struct App {
    ui: AppWindow,
    dialogs: Rc<ScriptedDialogs>,
    _controller: Controller,
}

fn start(config_dir: &Path) -> App {
    let ui = AppWindow::new().expect("window");
    let dialogs = Rc::new(ScriptedDialogs::default());
    let controller = Controller::new(
        &ui,
        ControllerOptions {
            exec: ExecMode::Inline,
            dialogs: Box::new(dialogs.clone()),
            config_dir: Some(config_dir.to_path_buf()),
        },
    );
    ui.show().expect("show");
    // Tall enough that no panel is scrolled out of view (hidden elements are not matched).
    ui.window()
        .set_size(slint::LogicalSize::new(1500.0, 3200.0));
    App {
        ui,
        dialogs,
        _controller: controller,
    }
}

/// Activate the unique visible element with this accessible label.
fn click(app: &App, label: &str) {
    let found: Vec<_> = ElementHandle::find_by_accessible_label(&app.ui, label).collect();
    assert!(!found.is_empty(), "no element labelled {label:?}");
    found[0].invoke_accessible_default_action();
}

fn exists(app: &App, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(&app.ui, label)
        .next()
        .is_some()
}

fn press(app: &App, ctrl: bool, shift: bool, text: &str) {
    let w = app.ui.window();
    if ctrl {
        w.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
    }
    if shift {
        w.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Shift.into(),
        });
    }
    w.dispatch_event(WindowEvent::KeyPressed { text: text.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: text.into() });
    if shift {
        w.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Shift.into(),
        });
    }
    if ctrl {
        w.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
    }
}

fn write_png(dir: &Path, name: &str, w: usize, h: usize, variant: u32) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, test_card_png(w, h, variant)).unwrap();
    p
}

fn export_folders(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.file_name().unwrap().to_string_lossy().starts_with(prefix))
        .collect();
    v.sort();
    v
}

#[test]
fn interface_workflows() {
    i_slint_backend_testing::init_no_event_loop();
    let root = std::env::temp_dir().join(format!("studio-ui-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (config, data, exports) = (root.join("config"), root.join("data"), root.join("exports"));
    for d in [&config, &data, &exports] {
        std::fs::create_dir_all(d).unwrap();
    }
    let a_png = write_png(&data, "a.png", 120, 90, 0);
    let b_png = write_png(&data, "b.png", 120, 90, 1);
    let small_png = write_png(&data, "small.png", 60, 45, 1);

    let app = start(&config);
    // The simplified (Workbench) mode is the default; its scenario ends by switching to
    // the advanced mode, which the remaining scenarios use.
    simplified_workflow(&app, &a_png, &b_png, &small_png, &exports);
    startup_and_navigation(&app);
    single_image_workflow(&app, &a_png, &exports);
    difference_workflow(&app, &a_png, &b_png, &small_png, &exports);
    comparison_workflow(&app, &exports);
    appearance_and_presentation(&app);
    let saved_step = app.ui.global::<SingleState>().get_angle_step();
    drop(app);

    // Close and reopen: preferences come back, the interface is usable again.
    let app = start(&config);
    assert!(
        !app.ui.global::<AppState>().get_simplified(),
        "the chosen mode is remembered"
    );
    reopen_recovers(&app, saved_step, &a_png);
    drop(app);

    // A damaged preferences file does not prevent startup.
    std::fs::write(config.join("settings.json"), "{ damaged").unwrap();
    let app = start(&config);
    let notice = app.ui.global::<AppState>().get_notice();
    assert!(notice.contains("damaged"), "{notice}");
    assert!(app.ui.global::<AppState>().get_notice_error());
    click(&app, "Dismiss message");
    assert_eq!(app.ui.global::<AppState>().get_notice(), "");
    assert!(
        !app.ui.global::<Theme>().get_dark(),
        "defaults after recovery"
    );
    drop(app);

    let _ = std::fs::remove_dir_all(&root);
}

/// The simplified mode reproduces CDCH_Workbench_Clean.html; every number is checked
/// against `studio_core::workbench`, which is itself checked against the HTML.
fn simplified_workflow(app: &App, a: &Path, b: &Path, small: &Path, exports: &Path) {
    let g = app.ui.global::<WbState>();
    assert!(
        app.ui.global::<AppState>().get_simplified(),
        "simplified mode by default"
    );
    assert_eq!(g.get_screen(), 0);
    assert_eq!(g.get_s_status(), "Очікує зображення");
    // ---- 01 · single image ----
    app.dialogs.push_open(a);
    click(app, "Виберіть зображення");
    assert!(g.get_s_has_image());
    assert_eq!((g.get_s_cw(), g.get_s_ch()), (120, 90));
    assert_eq!(g.get_s_info(), "Ширина: 120px, Висота: 90px");
    // No "Згенерувати CDCH" button: loading generates immediately.
    assert!(g.get_s_has_result());
    assert_eq!(g.get_s_status(), "CDCH згенеровано");
    click(app, "Центр зображення");
    assert_eq!((g.get_s_x().as_str(), g.get_s_y().as_str()), ("60", "45"));
    assert!(g.get_s_has_result() && g.get_s_status_done());
    assert_eq!(g.get_s_status(), "CDCH згенеровано");
    let img = studio_core::loading::load_image(a).unwrap();
    let canvas = wb::single_canvas(&img);
    let expected = wb::histogram_canvas(
        &wb::single_cdch(&ferris_cdch::Analyzer::new(), &canvas, 60.0, 45.0, 1).unwrap(),
    );
    assert_eq!(
        app._controller.inner().state.borrow().wb.s_hist.as_deref(),
        Some(&expected)
    );
    // Every change regenerates; an out-of-range step is clamped, not alerted.
    g.set_s_step("0".into());
    g.invoke_s_step_edited();
    assert_eq!(g.get_s_step(), "1");
    assert_eq!(g.get_alert(), "");
    g.set_s_step("10".into());
    g.invoke_s_step_edited();
    assert_eq!(
        app._controller
            .inner()
            .state
            .borrow()
            .wb
            .s_result
            .as_ref()
            .unwrap()
            .n_rays(),
        36
    );
    // Number fields round and clamp like the page; clicks pick canvas pixels.
    g.set_s_x("500".into());
    g.invoke_s_x_edited();
    assert_eq!(g.get_s_x(), "119");
    g.invoke_s_pick(10.4, 20.6);
    assert_eq!((g.get_s_x().as_str(), g.get_s_y().as_str()), ("10", "21"));
    let expected = wb::histogram_canvas(
        &wb::single_cdch(&ferris_cdch::Analyzer::new(), &canvas, 10.0, 21.0, 10).unwrap(),
    );
    assert_eq!(
        app._controller.inner().state.borrow().wb.s_hist.as_deref(),
        Some(&expected),
        "a click regenerates"
    );
    // Centre by intensity.
    g.set_s_min("200".into());
    g.set_s_max("100".into());
    click(app, "Знайти центр");
    assert_eq!(
        g.get_alert(),
        "Будь ласка, введіть коректний діапазон інтенсивності."
    );
    click(app, "OK");
    g.set_s_min("0".into());
    g.set_s_max("255".into());
    click(app, "Знайти центр");
    assert_eq!((g.get_s_x().as_str(), g.get_s_y().as_str()), ("60", "45"));
    *app.dialogs.png_path.borrow_mut() = Some(exports.join("histogram_image.png"));
    click(app, "Зберегти PNG");
    assert!(exports.join("histogram_image.png").is_file());

    // ---- 02 · image difference ----
    click(app, "Різниця зображень");
    assert_eq!(g.get_screen(), 1);
    app.dialogs.push_open(a);
    click(app, "Зображення A");
    assert!(!g.get_d_has_result(), "needs both images");
    app.dialogs.push_open(small);
    click(app, "Зображення B");
    assert!(g.get_d_has_result());
    assert_eq!(
        g.get_d_dims_r(),
        "60 × 45 px",
        "A scaled to B, as in the Workbench"
    );
    assert_eq!(
        g.get_d_size_note(),
        "Розміри були різні — вирівняли до 60×45."
    );
    app.dialogs.push_open(b);
    click(app, "Зображення B");
    assert_eq!(g.get_d_size_note(), "");
    let (ia, ib) = (
        studio_core::loading::load_image(a).unwrap(),
        studio_core::loading::load_image(b).unwrap(),
    );
    let p = wb::DiffParams {
        grayscale: true,
        percent: false,
        tolerance: 10,
        scale_b_to_a: false,
        step: 4,
    };
    let r = wb::pixel_difference(&ia, &ib, &p);
    assert_eq!(
        g.get_d_red_line().as_str(),
        format!(
            "Червоних (A > B): {} ({}%)",
            wb::py_grouped(r.positive),
            r.percent_of(r.positive)
        )
    );
    assert_eq!(g.get_d_total(), wb::py_grouped(10_800));
    g.invoke_d_tol_slider(30.0);
    assert_eq!(g.get_d_tol_text(), "30");
    g.invoke_d_percent_toggled(true);
    assert_eq!(
        (g.get_d_tol(), g.get_d_tol_text().as_str()),
        (12.0, "12"),
        "Python round(30*100/255)"
    );
    let r = wb::pixel_difference(
        &ia,
        &ib,
        &wb::DiffParams {
            percent: true,
            tolerance: 12,
            ..p
        },
    );
    assert_eq!(g.get_d_tol_disp(), "12%");
    assert_eq!(
        g.get_d_blue_line().as_str(),
        format!(
            "Синіх (A < B): {} ({}%)",
            wb::py_grouped(r.negative),
            r.percent_of(r.negative)
        )
    );
    assert!(g.get_d_chart_red().y_ticks.row_count() >= 2);

    // ---- 03 · CDCH difference ----
    click(app, "Різниця CDCH");
    assert_eq!(
        g.get_c_status(),
        "Оберіть два зображення або візьміть пару з екрана 02."
    );
    assert!(!g.get_c_has_result());
    // No "Обчислити різницю CDCH" button: a complete pair is computed at once.
    click(app, "Взяти пару з екрана 02");
    assert!(g.get_c_a_loaded() && g.get_c_b_loaded());
    assert_eq!(
        g.get_c_status(),
        "Готово. 360 напрямів × 256 рівнів інтенсивності."
    );
    g.set_c_step("7".into());
    g.invoke_c_step_edited();
    assert_eq!(g.get_c_step_slider(), 7.0);
    assert!(g.get_c_has_result());
    assert_eq!(
        g.get_c_status(),
        "Готово. 52 напрямів × 256 рівнів інтенсивності."
    );
    let reference =
        wb::cdch_pair(&ferris_cdch::Analyzer::new(), &ia, &ib, 7, (128.0, 128.0)).unwrap();
    assert_eq!(
        g.get_c_metrics().row_data(0).unwrap().value.as_str(),
        wb::js_to_fixed(reference.mae, 6)
    );
    assert_eq!(
        g.invoke_c_probe_at(1, 200).as_str(),
        wb::probe_text(&reference, 1, 200)
    );
    *app.dialogs.png_path.borrow_mut() = Some(exports.join("cdch_difference_signed.png"));
    click(app, "Статистика JSON");
    click(app, "Δ-матриця CSV");
    click(app, "Карта різниці PNG");
    assert_eq!(
        std::fs::read_to_string(exports.join("cdch_difference_stats.json")).unwrap(),
        wb::stats_json(&reference)
    );
    assert_eq!(
        std::fs::read_to_string(exports.join("cdch_difference_signed.csv")).unwrap(),
        wb::signed_csv(&reference)
    );
    assert!(exports.join("cdch_difference_signed.png").is_file());
    // Same relative centre as screen 01: (60, 45) in 120 x 90 → (128, 128).
    g.set_c_center(1);
    g.invoke_c_center_selected();
    assert_eq!(
        app._controller
            .inner()
            .state
            .borrow()
            .wb
            .c_result
            .as_ref()
            .unwrap()
            .center,
        (128.0, 128.0)
    );
    // Moving the centre on screen 01 is followed when screen 03 is shown again.
    g.invoke_s_pick(30.0, 45.0);
    g.invoke_c_shown();
    assert_eq!(
        app._controller
            .inner()
            .state
            .borrow()
            .wb
            .c_result
            .as_ref()
            .unwrap()
            .center,
        wb::source_center(30.0, 45.0, 120, 90)
    );
    // A newly chosen file is compared at once (here B = A, so Δ = 0).
    app.dialogs.push_open(a);
    click(app, "Зображення B");
    assert!(g.get_c_has_result());
    assert_eq!(
        g.get_c_metrics().row_data(0).unwrap().value.as_str(),
        wb::js_to_fixed(0.0, 6)
    );

    // Navigation collapses; the mode switch leads to the advanced interface.
    click(app, "« Згорнути");
    assert!(g.get_nav_collapsed());
    click(app, "»");
    click(app, "Розширений режим");
    assert!(!app.ui.global::<AppState>().get_simplified());
}

fn startup_and_navigation(app: &App) {
    let g = app.ui.global::<AppState>();
    assert_eq!(g.get_screen(), 0, "starts on the single-image screen");
    assert_eq!(g.get_ferris_version(), ferris_cdch::VERSION);
    assert!(
        g.get_ferris_source().contains("ferris"),
        "provenance of Ferris is shown"
    );
    assert!(
        !app.ui.global::<Theme>().get_dark(),
        "light theme by default"
    );
    // Navigation entries are accessible tabs.
    click(app, "Image difference");
    assert_eq!(g.get_screen(), 1);
    click(app, "CDCH comparison");
    assert_eq!(g.get_screen(), 2);
    click(app, "Settings & about");
    assert_eq!(g.get_screen(), 3);
    // Keyboard shortcuts.
    press(app, true, false, "1");
    assert_eq!(g.get_screen(), 0, "Ctrl+1");
    press(app, true, false, "2");
    assert_eq!(g.get_screen(), 1, "Ctrl+2");
    press(app, true, false, ",");
    assert_eq!(g.get_screen(), 3, "Ctrl+,");
    press(app, true, false, "1");
    // Actions that need data are disabled, with an explanation, before images load.
    assert!(!app.ui.global::<SingleState>().get_has_result());
    assert_eq!(
        app.ui.global::<SingleState>().get_status(),
        "Open an image to begin."
    );
}

fn single_image_workflow(app: &App, png: &Path, exports: &Path) {
    let g = app.ui.global::<SingleState>();
    // Cancelling the dialog changes nothing.
    click(app, "Open image");
    assert!(!g.get_image().loaded);
    // Open a real PNG: it is decoded, centred and (automatic recomputation) analysed.
    app.dialogs.push_open(png);
    click(app, "Open image");
    let card = g.get_image();
    assert!(card.loaded);
    assert_eq!((card.width, card.height), (120, 90));
    assert_eq!(card.name, "a.png");
    assert_eq!(
        (
            g.get_center_x_text().as_str(),
            g.get_center_y_text().as_str()
        ),
        ("60", "45")
    );
    assert!(g.get_has_result(), "status: {}", g.get_status());
    assert_eq!(g.get_n_rays(), 360);
    assert!(!g.get_status_error());
    // Numeric inspection: hover probe and per-ray table.
    let probe = g.invoke_probe(0, 255);
    assert!(
        probe.contains("θ = 0°") && probe.contains("F = 1.0"),
        "{probe}"
    );
    assert_eq!(g.get_ray_table().row_count(), 256);
    assert!(g.get_ray_title().contains("Ray 1 of 360"));

    // Invalid parameters are reported, not computed.
    g.set_auto_recompute(false);
    g.set_center_x_text("abc".into());
    g.invoke_params_changed();
    assert!(g.get_center_error().contains("numbers"));
    click(app, "Compute CDCH");
    assert!(g.get_status_error(), "compute refuses invalid input");
    g.set_center_x_text("500".into());
    g.invoke_params_changed();
    assert!(g.get_center_error().contains("inside the image"));
    // Recovery: a preset centre fixes it and recomputes.
    click(
        app,
        "Set centre to the image midpoint, width over 2 and height over 2",
    );
    assert_eq!(g.get_center_error(), "");
    assert!(!g.get_status_error());

    // Different angle step: explicit computation (automatic recomputation is off).
    g.set_angle_step(10);
    g.invoke_params_changed();
    assert_eq!(g.get_n_rays(), 36);
    click(app, "Compute CDCH");
    assert_eq!(g.get_n_rays(), 36);
    g.invoke_ray_changed(5);
    assert!(
        g.get_ray_title().contains("Ray 6 of 36 · 50°"),
        "{}",
        g.get_ray_title()
    );

    // Click on the image to move the centre (image coordinates, rounded).
    g.invoke_pick_center(10.4, 20.6);
    assert_eq!(
        (
            g.get_center_x_text().as_str(),
            g.get_center_y_text().as_str()
        ),
        ("10", "21")
    );

    // Centre by intensity (original tool feature).
    g.set_centroid_min(0);
    g.set_centroid_max(255);
    click(app, "Find centre by intensity");
    // Full range: the centroid of all 120 x 90 pixels, JS-rounded: (59.5, 44.5) -> (60, 45).
    assert_eq!(
        (
            g.get_center_x_text().as_str(),
            g.get_center_y_text().as_str()
        ),
        ("60", "45")
    );
    assert!(!g.get_status_error(), "{}", g.get_status());
    g.set_centroid_min(200);
    g.set_centroid_max(100);
    click(app, "Find centre by intensity");
    assert!(g.get_status_error());

    // Export: cancelled dialog writes nothing; chosen folder receives a bundle.
    click(app, "Export single-image results");
    assert!(export_folders(exports, "cdch_single").is_empty());
    *app.dialogs.export_dir.borrow_mut() = Some(exports.to_path_buf());
    click(app, "Export single-image results");
    let folders = export_folders(exports, "cdch_single");
    assert_eq!(folders.len(), 1, "status: {}", g.get_status());
    for f in [
        "manifest.json",
        "cdch_matrix.csv",
        "cdch_matrix.npy",
        "cdch_map.png",
    ] {
        assert!(folders[0].join(f).is_file(), "missing {f}");
    }
    let manifest = std::fs::read_to_string(folders[0].join("manifest.json")).unwrap();
    assert!(manifest.contains("\"angle_step_deg\": 10"));
    assert!(
        !manifest.contains(&*exports.to_string_lossy()),
        "no absolute paths"
    );
    // PNG of the map.
    *app.dialogs.png_path.borrow_mut() = Some(exports.join("map.png"));
    click(app, "Save CDCH map as PNG");
    assert!(exports.join("map.png").is_file());

    // Reset to defaults.
    click(app, "Reset parameters to defaults");
    assert_eq!(g.get_angle_step(), 1);
    assert!(g.get_auto_recompute());
    assert_eq!(g.get_n_rays(), 360);
}

fn difference_workflow(app: &App, a: &Path, b: &Path, small: &Path, exports: &Path) {
    press(app, true, false, "2");
    let g = app.ui.global::<DiffState>();
    app.dialogs.push_open(a);
    click(app, "Open A…");
    assert!(g.get_a().loaded && !g.get_b().loaded);
    assert!(g.get_status().contains("second image"));
    // Different sizes: refused with an actionable message, nothing resized silently.
    app.dialogs.push_open(small);
    click(app, "Open B…");
    assert!(g.get_size_mismatch());
    assert!(g.get_status_error());
    assert!(
        g.get_status().contains("choose an alignment"),
        "{}",
        g.get_status()
    );
    assert!(!g.get_has_result());
    // Explicit alignment choice.
    g.set_alignment(1);
    click(app, "Recompute difference");
    assert!(g.get_has_result(), "{}", g.get_status());
    assert_eq!((g.get_map_width(), g.get_map_height()), (120, 90));
    assert!(g
        .get_alignment_note()
        .contains("B was resized from 60 × 45 to 120 × 90"));
    // Equal sizes.
    g.set_alignment(0);
    app.dialogs.push_open(b);
    click(app, "Open B…");
    assert!(!g.get_size_mismatch() && g.get_has_result());
    assert_eq!(g.get_alignment_note(), "");
    let stats = g.get_stats();
    assert_eq!(stats.row_count(), 10);
    assert_eq!(
        stats.row_data(3).unwrap().value.as_str(),
        "10\u{2009}800",
        "120 × 90 pixels compared"
    );
    // Positive and negative histograms are both drawn for this pair.
    assert!(!g.get_pos_bars().is_empty() && !g.get_neg_bars().is_empty());
    assert!(!g.get_cdf_pos_path().is_empty() && !g.get_cdf_neg_path().is_empty());
    let probe = g.invoke_probe(5, 5);
    assert!(probe.contains("D = "), "{probe}");
    // Percent tolerance: 100 % makes every pixel unchanged.
    g.set_percent(true);
    g.set_tolerance(100.0);
    click(app, "Recompute difference");
    assert_eq!(g.get_stats().row_data(2).unwrap().hint.as_str(), "100.00 %");
    g.set_percent(false);
    g.set_tolerance(10.0);
    click(app, "Recompute difference");
    // Swap negates the difference: red and blue counts exchange.
    let (red, blue) = (
        stats.row_data(0).unwrap().value,
        stats.row_data(1).unwrap().value,
    );
    click(app, "Swap images A and B");
    let s2 = g.get_stats();
    assert_eq!(
        (s2.row_data(0).unwrap().value, s2.row_data(1).unwrap().value),
        (blue, red)
    );
    click(app, "Swap images A and B");
    // Export.
    click(app, "Export difference results");
    let folders = export_folders(exports, "cdch_difference");
    assert_eq!(folders.len(), 1, "{}", g.get_status());
    assert!(folders[0].join("signed_difference.npy").is_file());
    assert!(folders[0].join("difference_histograms.csv").is_file());
}

fn comparison_workflow(app: &App, exports: &Path) {
    press(app, true, false, "3");
    let g = app.ui.global::<CompareState>();
    // Without two images the action is disabled, and the status line says why.
    let button = ElementHandle::find_by_accessible_label(&app.ui, "Compute CDCH difference")
        .next()
        .unwrap();
    assert_eq!(button.accessible_enabled(), Some(false));
    assert!(
        g.get_status().contains("Open images A and B"),
        "{}",
        g.get_status()
    );
    click(app, "Use the image pair from the Image difference screen");
    assert!(g.get_a().loaded && g.get_b().loaded);
    g.set_angle_step(2);
    g.invoke_params_changed();
    assert_eq!(g.get_n_rays(), 180);
    click(app, "Compute CDCH difference");
    assert!(g.get_has_result(), "{}", g.get_status());
    assert_eq!(g.get_metrics().row_data(0).unwrap().label.as_str(), "MAE");
    let probe = g.invoke_probe(2, 10, 128);
    assert!(
        probe.contains("θ = 20°") && probe.contains("Δ = "),
        "{probe}"
    );
    g.invoke_ray_changed(1);
    assert!(g.get_ray_title().contains("2°"));
    assert!(!g.get_ray_a_path().is_empty() && !g.get_ray_b_path().is_empty());
    // Relative centre from the single-image screen.
    g.set_center_mode(2);
    click(app, "Compute CDCH difference");
    assert!(
        g.get_has_result() && !g.get_status_error(),
        "{}",
        g.get_status()
    );
    // Workbench protocol: both images resized to 256 x 256.
    g.set_preprocess(1);
    click(app, "Compute CDCH difference");
    let centre = g
        .get_metrics()
        .iter()
        .find(|m| m.label == "Centre A")
        .unwrap();
    assert_eq!(centre.hint.as_str(), "256 × 256 px");
    click(app, "Export comparison results");
    let folders = export_folders(exports, "cdch_comparison");
    assert_eq!(folders.len(), 1);
    assert!(folders[0].join("cdch_delta_signed.csv").is_file());
    let manifest = std::fs::read_to_string(folders[0].join("manifest.json")).unwrap();
    assert!(manifest.contains("resized to 256 × 256"));
}

fn appearance_and_presentation(app: &App) {
    let g = app.ui.global::<AppState>();
    // Theme toggle from the sidebar, and with Ctrl+T.
    click(app, "Switch to dark theme");
    assert!(app.ui.global::<Theme>().get_dark());
    press(app, true, false, "t");
    assert!(!app.ui.global::<Theme>().get_dark());
    click(app, "Switch to dark theme");
    // Interface scale: Ctrl+= enlarges, the window scale factor follows.
    let base = app.ui.window().scale_factor();
    press(app, true, false, "=");
    assert!((g.get_ui_scale() - 1.1).abs() < 1e-6);
    assert!((app.ui.window().scale_factor() - base * 1.1).abs() < 1e-4);
    press(app, true, false, "0");
    assert!((app.ui.window().scale_factor() - base).abs() < 1e-4);
    // Presentation mode: Ctrl+Shift+P on, Esc off; it enlarges by 25 %.
    press(app, true, true, "P");
    assert!(g.get_presentation());
    assert!((app.ui.window().scale_factor() - base * 1.25).abs() < 1e-4);
    assert!(
        exists(app, "Exit presentation mode"),
        "an exit control is always visible"
    );
    let escape: slint::SharedString = Key::Escape.into();
    press(app, false, false, &escape);
    assert!(!g.get_presentation());
    // Sidebar collapse and navigation side, then restore the standard layout.
    press(app, true, false, "b");
    assert!(g.get_sidebar_collapsed());
    g.set_nav_right(true);
    g.set_ui_scale(1.6);
    g.invoke_apply_scale();
    press(app, true, false, ",");
    click(app, "Restore standard layout");
    assert!(!g.get_sidebar_collapsed() && !g.get_nav_right() && !g.get_presentation());
    assert!((g.get_ui_scale() - 1.0).abs() < 1e-6);
    // Leave a recognisable state for the reopen check.
    g.set_screen(2);
    g.invoke_settings_changed();
    // Overlap avoidance is only offered where the platform supports it.
    assert_eq!(g.get_overlap_available(), cfg!(windows));
}

fn reopen_recovers(app: &App, saved_step: i32, png: &Path) {
    let g = app.ui.global::<AppState>();
    assert!(app.ui.global::<Theme>().get_dark(), "theme restored");
    assert_eq!(g.get_screen(), 2, "last screen restored");
    assert_eq!(app.ui.global::<SingleState>().get_angle_step(), saved_step);
    assert_eq!(app.ui.global::<CompareState>().get_angle_step(), 2);
    assert_eq!(g.get_notice(), "", "no warnings on a clean reopen");
    // Images are deliberately not remembered (privacy); the app works normally.
    assert!(!app.ui.global::<SingleState>().get_image().loaded);
    press(app, true, false, "1");
    app.dialogs.push_open(png);
    press(app, true, false, "o");
    assert!(app.ui.global::<SingleState>().get_has_result());
}
