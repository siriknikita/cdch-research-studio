//! Screen 1: single-image CDCH.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use ferris_cdch::INTENSITY_BINS;
use slint::{ComponentHandle, ModelRc, StandardListViewItem, VecModel};
use studio_core::cdch::{analyze_single, center_is_inside, CenterMode};
use studio_core::loading::load_image;
use studio_core::prepare::{prepare, Preprocess};
use studio_core::render::{axis_label, bars_path, cdf_map, line_path, nice_max};
use studio_core::settings::Settings;

use crate::controller::{save_settings, with_inner, Inner};
use crate::util::{display_buffer_rgb, exact, grouped, round_half_up, to_image};
use crate::{ImageCard, SingleState};

pub fn preprocess_of(index: i32) -> Preprocess {
    if index == 1 {
        Preprocess::WORKBENCH_CANVAS
    } else {
        Preprocess::Original
    }
}

pub fn apply_settings(ui: &crate::AppWindow, s: &Settings) {
    let g = ui.global::<SingleState>();
    g.set_angle_step(s.single_angle_step as i32);
    g.set_n_rays(n_rays(s.single_angle_step as i32));
    g.set_auto_recompute(s.single_auto_recompute);
    g.set_preprocess(s.single_preprocess);
}

pub fn read_settings(ui: &crate::AppWindow, s: &mut Settings) {
    let g = ui.global::<SingleState>();
    s.single_angle_step = g.get_angle_step().clamp(1, 360) as u32;
    s.single_auto_recompute = g.get_auto_recompute();
    s.single_preprocess = g.get_preprocess();
}

fn n_rays(step: i32) -> i32 {
    let s = step.clamp(1, 360);
    (360 + s - 1) / s
}

pub fn wire(ui: &crate::AppWindow) {
    let g = ui.global::<SingleState>();
    g.on_open_image(|| with_inner(open));
    g.on_compute(|| with_inner(compute));
    g.on_params_changed(|| with_inner(params_changed));
    g.on_pick_center(|x, y| with_inner(|i| pick_center(i, x as f64, y as f64)));
    g.on_image_center(|| with_inner(|i| preset_center(i, false)));
    g.on_archived_center(|| with_inner(|i| preset_center(i, true)));
    g.on_intensity_centroid(|| with_inner(intensity_centroid));
    g.on_reset_defaults(|| with_inner(reset_defaults));
    g.on_export_bundle(|| with_inner(export_bundle));
    g.on_save_map_png(|| with_inner(save_map_png));
    g.on_ray_changed(|r| with_inner(|i| show_ray(i, r)));
    g.on_probe(|c, r| {
        let mut out = slint::SharedString::default();
        with_inner(|i| out = probe(i, c, r).into());
        out
    });
}

fn status(inner: &Inner, text: impl Into<String>, error: bool) {
    if let Some(ui) = inner.ui() {
        let g = ui.global::<SingleState>();
        g.set_status(text.into().into());
        g.set_status_error(error);
    }
}

pub fn open(inner: &Rc<Inner>) {
    if let Some(path) = inner.dialogs.open_image("Open image for CDCH analysis") {
        load_path(inner, path);
    }
}

/// Decode and prepare in the background; newer requests supersede older ones.
pub fn load_path(inner: &Rc<Inner>, path: PathBuf) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<SingleState>();
    let pre = preprocess_of(g.get_preprocess());
    let alpha = inner.alpha();
    let gen = {
        let mut st = inner.state.borrow_mut();
        st.single.load_generation += 1;
        st.single.load_generation
    };
    g.set_busy(true);
    status(
        inner,
        format!(
            "Loading {}…",
            path.file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default()
        ),
        false,
    );
    inner.exec.run(
        move || {
            let img = load_image(&path)?;
            let prepared = prepare(&img, alpha, pre);
            let preview = display_buffer_rgb(
                prepared.rgb.as_bytes(),
                prepared.rgb.width(),
                prepared.rgb.height(),
            );
            Ok::<_, studio_core::loading::LoadError>((Arc::new(img), Arc::new(prepared), preview))
        },
        move |inner, result| {
            if inner.state.borrow().single.load_generation != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<SingleState>();
            g.set_busy(false);
            match result {
                Ok((img, prepared, preview)) => {
                    let (w, h) = (prepared.rgb.width(), prepared.rgb.height());
                    {
                        let mut st = inner.state.borrow_mut();
                        st.single.image = Some(img.clone());
                        st.single.prepared = Some(prepared.clone());
                        st.single.analysis = None;
                    }
                    g.set_image(ImageCard {
                        loaded: true,
                        name: img.file_name.clone().into(),
                        summary: img.summary().into(),
                        preview: to_image(preview),
                        width: w as i32,
                        height: h as i32,
                    });
                    g.set_has_result(false);
                    set_preprocess_note(inner, &prepared);
                    // A new image starts at the archived centre (w // 2, h // 2).
                    set_center_text(inner, (w / 2) as f64, (h / 2) as f64);
                    status(
                        inner,
                        format!("Loaded {} ({} × {} px analysed).", img.file_name, w, h),
                        false,
                    );
                    validate_and_maybe_compute(inner, true);
                }
                Err(e) => {
                    status(inner, format!("Could not open the image. {e}"), true);
                }
            }
        },
    );
}

fn set_preprocess_note(inner: &Inner, prepared: &studio_core::prepare::PreparedImage) {
    let Some(ui) = inner.ui() else { return };
    let note = if prepared.resized() {
        format!(
            "Analysed at {} × {} px (source {} × {}): {}.",
            prepared.rgb.width(),
            prepared.rgb.height(),
            prepared.source_size.0,
            prepared.source_size.1,
            prepared.preprocess.describe()
        )
    } else {
        String::new()
    };
    ui.global::<SingleState>().set_preprocess_note(note.into());
}

/// Re-apply preprocessing and transparency handling to the loaded image.
pub fn reprepare(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let Some(img) = inner.state.borrow().single.image.clone() else {
        return;
    };
    let pre = preprocess_of(ui.global::<SingleState>().get_preprocess());
    let alpha = inner.alpha();
    let gen = {
        let mut st = inner.state.borrow_mut();
        st.single.load_generation += 1;
        st.single.load_generation
    };
    ui.global::<SingleState>().set_busy(true);
    inner.exec.run(
        move || {
            let prepared = prepare(&img, alpha, pre);
            let preview = display_buffer_rgb(
                prepared.rgb.as_bytes(),
                prepared.rgb.width(),
                prepared.rgb.height(),
            );
            (Arc::new(prepared), preview)
        },
        move |inner, (prepared, preview)| {
            if inner.state.borrow().single.load_generation != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<SingleState>();
            g.set_busy(false);
            let old = inner
                .state
                .borrow()
                .single
                .prepared
                .as_ref()
                .map(|p| (p.rgb.width(), p.rgb.height()));
            let (w, h) = (prepared.rgb.width(), prepared.rgb.height());
            inner.state.borrow_mut().single.prepared = Some(prepared.clone());
            let mut card = g.get_image();
            card.preview = to_image(preview);
            card.width = w as i32;
            card.height = h as i32;
            g.set_image(card);
            set_preprocess_note(inner, &prepared);
            if old != Some((w, h)) {
                // Geometry changed: keep the centre at the same relative position.
                if let (Some((ow, oh)), Some((cx, cy))) = (old, parse_center(inner)) {
                    let nx = round_half_up(cx * w as f64 / ow as f64).clamp(0.0, (w - 1) as f64);
                    let ny = round_half_up(cy * h as f64 / oh as f64).clamp(0.0, (h - 1) as f64);
                    set_center_text(inner, nx, ny);
                }
            }
            validate_and_maybe_compute(inner, true);
        },
    );
}

fn set_center_text(inner: &Inner, x: f64, y: f64) {
    if let Some(ui) = inner.ui() {
        let g = ui.global::<SingleState>();
        g.set_center_x_text(fmt_coord(x).into());
        g.set_center_y_text(fmt_coord(y).into());
    }
}

fn fmt_coord(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        exact(v)
    }
}

fn parse_center(inner: &Inner) -> Option<(f64, f64)> {
    let ui = inner.ui()?;
    let g = ui.global::<SingleState>();
    let parse = |s: slint::SharedString| {
        s.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    Some((parse(g.get_center_x_text())?, parse(g.get_center_y_text())?))
}

/// Validate parameters, update the marker and ray count; returns the parsed centre.
fn validate(inner: &Inner) -> Option<(f64, f64)> {
    let ui = inner.ui()?;
    let g = ui.global::<SingleState>();
    let step = g.get_angle_step();
    g.set_n_rays(n_rays(step));
    let card = g.get_image();
    let result = match parse_center(inner) {
        None => Err("Enter the centre as numbers, for example 128 or 64.5.".to_string()),
        Some((x, y))
            if card.loaded
                && !center_is_inside(x, y, card.width as usize, card.height as usize) =>
        {
            Err(format!(
            "The centre must lie inside the image: 0 ≤ x ≤ {} and 0 ≤ y ≤ {} (pixel coordinates).",
            card.width - 1,
            card.height - 1
        ))
        }
        Some(c) => Ok(c),
    };
    match result {
        Ok((x, y)) => {
            g.set_center_error("".into());
            g.set_center_x(x as f32);
            g.set_center_y(y as f32);
            Some((x, y))
        }
        Err(msg) => {
            g.set_center_error(msg.into());
            None
        }
    }
}

fn validate_and_maybe_compute(inner: &Rc<Inner>, immediate: bool) {
    let Some(ui) = inner.ui() else { return };
    let ok = validate(inner).is_some();
    let g = ui.global::<SingleState>();
    if !g.get_image().loaded || !ok {
        return;
    }
    if g.get_auto_recompute() {
        if immediate {
            compute(inner);
        } else {
            inner.single_debounce.start(
                slint::TimerMode::SingleShot,
                Duration::from_millis(150),
                || with_inner(compute),
            );
        }
    } else if g.get_has_result() {
        status(
            inner,
            "Parameters changed. Press Compute CDCH to update the result.",
            false,
        );
    }
}

fn params_changed(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let wanted = preprocess_of(ui.global::<SingleState>().get_preprocess());
    let current = inner
        .state
        .borrow()
        .single
        .prepared
        .as_ref()
        .map(|p| p.preprocess);
    save_settings(inner);
    if current.is_some() && current != Some(wanted) {
        reprepare(inner);
    } else {
        validate_and_maybe_compute(inner, false);
    }
}

fn pick_center(inner: &Rc<Inner>, x: f64, y: f64) {
    let Some(ui) = inner.ui() else { return };
    let card = ui.global::<SingleState>().get_image();
    if !card.loaded {
        return;
    }
    let x = round_half_up(x).clamp(0.0, (card.width - 1) as f64);
    let y = round_half_up(y).clamp(0.0, (card.height - 1) as f64);
    set_center_text(inner, x, y);
    validate_and_maybe_compute(inner, false);
}

fn preset_center(inner: &Rc<Inner>, archived: bool) {
    let Some(ui) = inner.ui() else { return };
    let card = ui.global::<SingleState>().get_image();
    if !card.loaded {
        return;
    }
    let (w, h) = (card.width as usize, card.height as usize);
    if archived {
        set_center_text(inner, (w / 2) as f64, (h / 2) as f64);
    } else {
        set_center_text(inner, w as f64 / 2.0, h as f64 / 2.0);
    }
    // These buttons compute immediately, as in the original tool.
    if validate(inner).is_some() {
        compute(inner);
    }
}

fn intensity_centroid(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<SingleState>();
    let Some(prepared) = inner.state.borrow().single.prepared.clone() else {
        return;
    };
    let (min, max) = (g.get_centroid_min(), g.get_centroid_max());
    if min > max {
        status(
            inner,
            format!("The intensity range is empty: min {min} is greater than max {max}."),
            true,
        );
        return;
    }
    match ferris_cdch::intensity_centroid(&prepared.rgb.view(), min as u8, max as u8) {
        Ok(Some(c)) => {
            set_center_text(inner, c.x, c.y);
            status(
                inner,
                format!(
                    "Centre set to the centroid ({}, {}) of {} pixels with luma in [{min}, {max}].",
                    c.x,
                    c.y,
                    grouped(c.count)
                ),
                false,
            );
            if validate(inner).is_some() {
                compute(inner);
            }
        }
        Ok(None) => status(
            inner,
            format!("No pixels have luma in [{min}, {max}]. Widen the range."),
            true,
        ),
        Err(e) => status(inner, e.to_string(), true),
    }
}

fn reset_defaults(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<SingleState>();
    g.set_angle_step(1);
    g.set_auto_recompute(true);
    g.set_centroid_min(0);
    g.set_centroid_max(255);
    let card = g.get_image();
    if card.loaded {
        set_center_text(inner, (card.width / 2) as f64, (card.height / 2) as f64);
    }
    let needs_prepare = g.get_preprocess() != 0;
    g.set_preprocess(0);
    status(
        inner,
        "Parameters reset to defaults (archived centre, 1° step, original pixels).",
        false,
    );
    save_settings(inner);
    if needs_prepare {
        reprepare(inner);
    } else {
        validate_and_maybe_compute(inner, true);
    }
}

pub fn compute(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<SingleState>();
    let Some(prepared) = inner.state.borrow().single.prepared.clone() else {
        status(inner, "Open an image first.", true);
        return;
    };
    let Some((x, y)) = validate(inner) else {
        status(inner, "Fix the highlighted parameter first.", true);
        return;
    };
    let step = g.get_angle_step().clamp(1, 360) as u32;
    let gen = {
        let mut st = inner.state.borrow_mut();
        st.single.generation += 1;
        st.single.generation
    };
    let analyzer = inner.analyzer.clone();
    g.set_busy(true);
    status(inner, "Computing CDCH…", false);
    inner.exec.run(
        move || {
            let a = analyze_single(&analyzer, &prepared, CenterMode::Explicit { x, y }, step)?;
            let map = cdf_map(&a.result);
            let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&map.rgba, map.width as u32, map.height as u32);
            Ok::<_, ferris_cdch::FerrisError>((Arc::new(a), buf))
        },
        move |inner, result| {
            if inner.state.borrow().single.generation != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<SingleState>();
            g.set_busy(false);
            match result {
                Ok((a, buf)) => {
                    let r = &a.result;
                    g.set_map(to_image(buf));
                    g.set_n_rays(r.n_rays() as i32);
                    g.set_has_result(true);
                    let lens = r.ray_lengths();
                    g.set_summary(
                        format!(
                            "{} rays · {} samples (ray length {}–{}) · centre ({}, {}) · step {}° · {} · Ferris {} in {:.2} ms",
                            r.n_rays(),
                            grouped(r.total_samples()),
                            lens.iter().min().unwrap_or(&0),
                            lens.iter().max().unwrap_or(&0),
                            fmt_coord(r.params().center.x),
                            fmt_coord(r.params().center.y),
                            a.config.angle_step,
                            studio_core::prepare::alpha_policy_text(inner.alpha()),
                            ferris_cdch::VERSION,
                            a.compute_micros as f64 / 1000.0
                        )
                        .into(),
                    );
                    inner.state.borrow_mut().single.analysis = Some(a.clone());
                    let sel = g.get_selected_ray().clamp(0, r.n_rays() as i32 - 1);
                    g.set_selected_ray(sel);
                    show_ray(inner, sel);
                    status(inner, format!("CDCH computed: {} rays × 256 intensities.", r.n_rays()), false);
                }
                Err(e) => status(inner, format!("CDCH could not be computed: {e}"), true),
            }
        },
    );
}

fn show_ray(inner: &Inner, ray: i32) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<SingleState>();
    let Some(a) = inner.state.borrow().single.analysis.clone() else {
        return;
    };
    let r = &a.result;
    if r.n_rays() == 0 {
        return;
    }
    let i = (ray.max(0) as usize).min(r.n_rays() - 1);
    let (cdf, counts, len) = (r.cdf(i), r.counts(i), r.ray_length(i));
    let median = cdf
        .iter()
        .position(|&f| f >= 0.5)
        .map(|b| b.to_string())
        .unwrap_or_else(|| "—".into());
    g.set_ray_title(
        format!(
            "Ray {} of {} · {}° · {} samples · median luma {}",
            i + 1,
            r.n_rays(),
            r.angle(i),
            len,
            median
        )
        .into(),
    );
    g.set_ray_cdf_path(line_path(cdf, 0.0, 1.0).into());
    let max_count = counts.iter().copied().max().unwrap_or(0) as f64;
    let y_max = nice_max(max_count);
    let edges: Vec<f64> = (0..=INTENSITY_BINS).map(|b| b as f64).collect();
    let values: Vec<f64> = counts.iter().map(|&c| c as f64).collect();
    g.set_ray_count_bars(bars_path(&edges, &values, 0.0, 256.0, y_max).into());
    g.set_ray_count_max(axis_label(y_max).into());
    // End point of the ray: its last sample (same arithmetic as Ferris).
    let p = r.params();
    let (cos, sin) = ferris_cdch::core::js::direction(r.angle(i));
    let (ex, ey) = if len > 0 {
        ferris_cdch::core::js::ray_point(p.center.x, p.center.y, len - 1, cos, sin)
    } else {
        (p.center.x, p.center.y)
    };
    g.set_ray_end_x(ex as f32);
    g.set_ray_end_y(ey as f32);
    let mut cum = 0u32;
    let rows: Vec<ModelRc<StandardListViewItem>> = (0..INTENSITY_BINS)
        .map(|b| {
            cum += counts[b];
            let cells: Vec<StandardListViewItem> = vec![
                b.to_string().as_str().into(),
                counts[b].to_string().as_str().into(),
                cum.to_string().as_str().into(),
                exact(cdf[b]).as_str().into(),
            ];
            ModelRc::new(VecModel::from(cells))
        })
        .collect();
    g.set_ray_table(ModelRc::new(VecModel::from(rows)));
}

fn probe(inner: &Inner, col: i32, intensity: i32) -> String {
    let Some(a) = inner.state.borrow().single.analysis.clone() else {
        return String::new();
    };
    let r = &a.result;
    if col < 0 || col as usize >= r.n_rays() || !(0..256).contains(&intensity) {
        return String::new();
    }
    let (i, b) = (col as usize, intensity as usize);
    let cum: u32 = r.counts(i)[..=b].iter().sum();
    format!(
        "θ = {}° · intensity {} · F = {} · count {} · cumulative {}/{}",
        r.angle(i),
        b,
        exact(r.cdf(i)[b]),
        r.counts(i)[b],
        cum,
        r.ray_length(i)
    )
}

pub fn export_bundle(inner: &Rc<Inner>) {
    let (img, prepared, analysis) = {
        let st = inner.state.borrow();
        match (&st.single.image, &st.single.prepared, &st.single.analysis) {
            (Some(i), Some(p), Some(a)) => (i.clone(), p.clone(), a.clone()),
            _ => {
                status(inner, "Compute a CDCH before exporting.", true);
                return;
            }
        }
    };
    let Some(dir) = inner.dialogs.export_folder() else {
        return;
    };
    let opts = inner.export_options();
    status(inner, "Exporting…", false);
    inner.exec.run(
        move || studio_core::export::export_single(&dir, &img, &prepared, &analysis, &opts),
        |inner, result| match result {
            Ok(report) => status(
                inner,
                format!(
                    "Exported {} files to {}",
                    report.files.len(),
                    report.directory.display()
                ),
                false,
            ),
            Err(e) => status(inner, format!("Export failed: {e}"), true),
        },
    );
}

fn save_map_png(inner: &Rc<Inner>) {
    let Some(a) = inner.state.borrow().single.analysis.clone() else {
        return;
    };
    let Some(path) = inner.dialogs.save_png("cdch_map.png") else {
        return;
    };
    match studio_core::export::save_png(&path, &cdf_map(&a.result)) {
        Ok(()) => status(inner, format!("Saved {}", path.display()), false),
        Err(e) => status(inner, format!("Could not save the PNG: {e}"), true),
    }
}
