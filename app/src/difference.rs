//! Screen 2: signed pixel difference A − B.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use image_diff::render::{render_rgba, MagnitudeScale, RenderStyle};
use image_diff::{Channel, DiffConfig, Measure, RgbPlane};
use slint::{ComponentHandle, ModelRc, VecModel};
use studio_core::loading::load_image;
use studio_core::pixel_diff::{compare_pixels, Alignment, PixelDiffError};
use studio_core::render::{axis_label, bars_path, nice_max, xy_path};
use studio_core::settings::Settings;

use crate::controller::{save_settings, with_inner, Inner};
use crate::util::{display_buffer, display_buffer_rgb, fixed, grouped, percent, to_image};
use crate::{DiffState, ImageCard, Metric};

pub fn measure_of(i: i32) -> Measure {
    match i {
        1 => Measure::MeanRgb,
        2 => Measure::Channel(Channel::Red),
        3 => Measure::Channel(Channel::Green),
        4 => Measure::Channel(Channel::Blue),
        _ => Measure::Luminance601,
    }
}

pub fn alignment_of(i: i32) -> Alignment {
    match i {
        1 => Alignment::ResizeBToA,
        2 => Alignment::ResizeAToB,
        3 => Alignment::CropToCommon,
        _ => Alignment::RequireEqual,
    }
}

fn style_of(i: i32) -> RenderStyle {
    if i == 1 {
        RenderStyle::WorkbenchOverlay
    } else {
        RenderStyle::Diverging
    }
}

fn scale_of(i: i32) -> MagnitudeScale {
    if i == 1 {
        MagnitudeScale::Auto
    } else {
        MagnitudeScale::Fixed
    }
}

pub fn apply_settings(ui: &crate::AppWindow, s: &Settings) {
    let g = ui.global::<DiffState>();
    g.set_measure(s.diff_measure);
    g.set_tolerance(s.diff_tolerance as f32);
    g.set_percent(s.diff_percent);
    g.set_bin_width(s.diff_bin_width.min(64) as i32);
    g.set_style(s.diff_style);
    g.set_scale(s.diff_scale);
    g.set_alignment(s.diff_alignment);
}

pub fn read_settings(ui: &crate::AppWindow, s: &mut Settings) {
    let g = ui.global::<DiffState>();
    s.diff_measure = g.get_measure();
    s.diff_tolerance = g.get_tolerance() as f64;
    s.diff_percent = g.get_percent();
    s.diff_bin_width = g.get_bin_width().clamp(1, 256) as u32;
    s.diff_style = g.get_style();
    s.diff_scale = g.get_scale();
    s.diff_alignment = g.get_alignment();
}

pub fn wire(ui: &crate::AppWindow) {
    let g = ui.global::<DiffState>();
    g.on_open_a(|| with_inner(|i| open(i, true)));
    g.on_open_b(|| with_inner(|i| open(i, false)));
    g.on_swap(|| with_inner(swap));
    g.on_recompute(|| with_inner(recompute));
    g.on_params_changed(|| {
        with_inner(|i| {
            save_settings(i);
            schedule(i);
        })
    });
    g.on_export_bundle(|| with_inner(export_bundle));
    g.on_save_map_png(|| with_inner(save_map_png));
    g.on_probe(|x, y| {
        let mut out = slint::SharedString::default();
        with_inner(|i| out = probe(i, x, y).into());
        out
    });
}

fn status(inner: &Inner, text: impl Into<String>, error: bool) {
    if let Some(ui) = inner.ui() {
        let g = ui.global::<DiffState>();
        g.set_status(text.into().into());
        g.set_status_error(error);
    }
}

pub fn open(inner: &Rc<Inner>, is_a: bool) {
    let title = if is_a {
        "Open image A (minuend)"
    } else {
        "Open image B (subtrahend)"
    };
    if let Some(p) = inner.dialogs.open_image(title) {
        load_path(inner, is_a, p);
    }
}

/// Thread-safe description of an image card; turned into an [`ImageCard`] on the UI thread.
pub struct CardInfo {
    pub name: String,
    pub summary: String,
    pub width: i32,
    pub height: i32,
    pub thumb: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
}

impl CardInfo {
    pub fn into_card(self) -> ImageCard {
        ImageCard {
            loaded: true,
            name: self.name.into(),
            summary: self.summary.into(),
            preview: to_image(self.thumb),
            width: self.width,
            height: self.height,
        }
    }
}

pub fn card_for(img: &studio_core::loading::LoadedImage) -> CardInfo {
    // Thumbnails are small; analyses use full resolution.
    let thumb = image::imageops::thumbnail(
        &image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.rgba.clone())
            .expect("valid RGBA"),
        (img.width as u32).min(320),
        ((img.height as f64 * (img.width.min(320) as f64 / img.width as f64)).round() as u32)
            .max(1),
    );
    CardInfo {
        name: img.file_name.clone(),
        summary: img.summary(),
        width: img.width as i32,
        height: img.height as i32,
        thumb: slint::SharedPixelBuffer::clone_from_slice(
            thumb.as_raw(),
            thumb.width(),
            thumb.height(),
        ),
    }
}

pub fn load_path(inner: &Rc<Inner>, is_a: bool, path: PathBuf) {
    let Some(ui) = inner.ui() else { return };
    ui.global::<DiffState>().set_busy(true);
    status(
        inner,
        format!("Loading image {}…", if is_a { "A" } else { "B" }),
        false,
    );
    inner.exec.run(
        move || {
            let img = load_image(&path)?;
            let info = card_for(&img);
            Ok::<_, studio_core::loading::LoadError>((Arc::new(img), info))
        },
        move |inner, result| {
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<DiffState>();
            g.set_busy(false);
            match result {
                Ok((img, info)) => {
                    let card = info.into_card();
                    if is_a {
                        inner.state.borrow_mut().diff.a = Some(img);
                        g.set_a(card);
                    } else {
                        inner.state.borrow_mut().diff.b = Some(img);
                        g.set_b(card);
                    }
                    recompute(inner);
                }
                Err(e) => status(
                    inner,
                    format!("Could not open image {}. {e}", if is_a { "A" } else { "B" }),
                    true,
                ),
            }
        },
    );
}

fn swap(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    {
        let mut st = inner.state.borrow_mut();
        let d = &mut st.diff;
        std::mem::swap(&mut d.a, &mut d.b);
    }
    let g = ui.global::<DiffState>();
    let (a, b) = (g.get_a(), g.get_b());
    g.set_a(b);
    g.set_b(a);
    recompute(inner);
}

/// Debounced recomputation after a parameter change.
pub fn schedule(inner: &Rc<Inner>) {
    inner.diff_debounce.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(200),
        || with_inner(recompute),
    );
}

pub fn recompute(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<DiffState>();
    let (a, b) = {
        let st = inner.state.borrow();
        (st.diff.a.clone(), st.diff.b.clone())
    };
    let (Some(a), Some(b)) = (a, b) else {
        status(
            inner,
            if g.get_a().loaded || g.get_b().loaded {
                "Open the second image to compare."
            } else {
                "Open images A and B."
            },
            false,
        );
        return;
    };
    let tol = g.get_tolerance() as f64;
    let config = DiffConfig {
        measure: measure_of(g.get_measure()),
        tolerance: if g.get_percent() {
            DiffConfig::tolerance_from_percent(tol)
        } else {
            tol
        },
        bin_width: g.get_bin_width().clamp(1, 256) as u32,
    };
    let alignment = alignment_of(g.get_alignment());
    let (style, scale) = (style_of(g.get_style()), scale_of(g.get_scale()));
    let alpha = inner.alpha();
    g.set_size_mismatch((a.width, a.height) != (b.width, b.height));
    // Cancel a running comparison; the newest request wins.
    let cancel = Arc::new(AtomicBool::new(false));
    let gen = {
        let mut st = inner.state.borrow_mut();
        if let Some(c) = st.diff.cancel.replace(cancel.clone()) {
            c.store(true, Ordering::Relaxed);
        }
        st.diff.generation += 1;
        st.diff.generation
    };
    g.set_busy(true);
    status(inner, "Comparing pixels…", false);
    inner.exec.run(
        move || {
            let cmp = compare_pixels(&a, &b, alpha, alignment, &config, Some(&cancel))?;
            let r = &cmp.result;
            let plane = RgbPlane::new(
                cmp.aligned_a.width(),
                cmp.aligned_a.height(),
                cmp.aligned_a.as_bytes(),
            )
            .ok();
            let map = display_buffer(
                &render_rgba(r, style, scale, plane.as_ref()),
                r.width,
                r.height,
            );
            let shown_a = display_buffer_rgb(cmp.aligned_a.as_bytes(), r.width, r.height);
            let shown_b = display_buffer_rgb(cmp.aligned_b.as_bytes(), r.width, r.height);
            Ok::<_, PixelDiffError>((Arc::new(cmp), map, shown_a, shown_b))
        },
        move |inner, result| {
            if inner.state.borrow().diff.generation != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<DiffState>();
            g.set_busy(false);
            match result {
                Ok((cmp, map, shown_a, shown_b)) => {
                    show_result(inner, &cmp);
                    g.set_map(to_image(map));
                    g.set_aligned_a(to_image(shown_a));
                    g.set_aligned_b(to_image(shown_b));
                    inner.state.borrow_mut().diff.result = Some(cmp);
                }
                Err(PixelDiffError::Engine(image_diff::DiffError::Cancelled)) => {}
                Err(e) => {
                    g.set_has_result(false);
                    inner.state.borrow_mut().diff.result = None;
                    status(inner, e.to_string(), true);
                }
            }
        },
    );
}

fn show_result(inner: &Inner, cmp: &studio_core::pixel_diff::PixelComparison) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<DiffState>();
    let r = &cmp.result;
    let s = &r.stats;
    g.set_map_width(r.width as i32);
    g.set_map_height(r.height as i32);
    g.set_has_result(true);
    g.set_alignment_note(cmp.alignment_note.clone().unwrap_or_default().into());
    let tol_text = if g.get_percent() {
        format!(
            "{} % = {} levels",
            g.get_tolerance(),
            fixed(r.config.tolerance, 2)
        )
    } else {
        format!("{} levels", fixed(r.config.tolerance, 2))
    };
    let m = |label: &str, value: String, hint: &str| Metric {
        label: label.into(),
        value: value.into(),
        hint: hint.into(),
    };
    let metrics = vec![
        m(
            "A brighter (red)",
            grouped(s.positive),
            &percent(s.positive_fraction()),
        ),
        m(
            "B brighter (blue)",
            grouped(s.negative),
            &percent(s.negative_fraction()),
        ),
        m(
            "Unchanged (|D| ≤ t)",
            grouped(s.unchanged),
            &percent(s.unchanged_fraction()),
        ),
        m(
            "Pixels compared",
            grouped(s.total),
            &format!("{} × {}", r.width, r.height),
        ),
        m("Tolerance t", tol_text, r.config.measure.id()),
        m("Mean D", fixed(s.mean_signed, 4), "signed, all pixels"),
        m("Mean |D|", fixed(s.mean_abs, 4), "all pixels"),
        m("RMS of D", fixed(s.rms, 4), ""),
        m("Largest D", fixed(s.max_positive, 3), "A brighter"),
        m("Smallest D", fixed(s.min_negative, 3), "B brighter"),
    ];
    g.set_stats(ModelRc::new(VecModel::from(metrics)));
    let h = &r.histograms;
    let edges: Vec<f64> = h.edges.iter().map(|&e| e as f64).collect();
    let (fp, fneg) = (h.positive_fraction(s.total), h.negative_fraction(s.total));
    let y_max = nice_max(fp.iter().chain(fneg.iter()).copied().fold(0.0, f64::max));
    g.set_hist_y_max(axis_label(y_max).into());
    g.set_pos_bars(bars_path(&edges, &fp, 0.0, 256.0, y_max).into());
    g.set_neg_bars(bars_path(&edges, &fneg, 0.0, 256.0, y_max).into());
    // Cumulative curves: a step at each bin's upper edge, starting at (0, 0).
    let step_points = |cum: Vec<f64>| -> Vec<(f64, f64)> {
        let mut pts = vec![(0.0, 0.0)];
        for (k, c) in cum.iter().enumerate() {
            pts.push((edges[k + 1], *c));
        }
        pts
    };
    g.set_cdf_pos_path(
        if s.positive > 0 {
            xy_path(&step_points(h.cumulative_positive()), 0.0, 256.0, 0.0, 1.0)
        } else {
            String::new()
        }
        .into(),
    );
    g.set_cdf_neg_path(
        if s.negative > 0 {
            xy_path(&step_points(h.cumulative_negative()), 0.0, 256.0, 0.0, 1.0)
        } else {
            String::new()
        }
        .into(),
    );
    status(
        inner,
        format!(
            "Compared {} × {} px: {} red ({}), {} blue ({}), {} unchanged.",
            r.width,
            r.height,
            grouped(s.positive),
            percent(s.positive_fraction()),
            grouped(s.negative),
            percent(s.negative_fraction()),
            grouped(s.unchanged)
        ),
        false,
    );
}

fn probe(inner: &Inner, x: i32, y: i32) -> String {
    let st = inner.state.borrow();
    let Some(cmp) = &st.diff.result else {
        return String::new();
    };
    let (r, b) = (&cmp.result, &cmp.aligned_b);
    if x < 0 || y < 0 || x as usize >= r.width || y as usize >= r.height {
        return String::new();
    }
    let i = y as usize * r.width + x as usize;
    let pa = &cmp.aligned_a.as_bytes()[3 * i..3 * i + 3];
    let pb = &b.as_bytes()[3 * i..3 * i + 3];
    let d = r.signed[i];
    let class = match r.class(i) {
        1 => "A brighter",
        -1 => "B brighter",
        _ => "unchanged",
    };
    format!(
        "x {x}, y {y} · A ({}, {}, {}) · B ({}, {}, {}) · D = {} · {class}",
        pa[0],
        pa[1],
        pa[2],
        pb[0],
        pb[1],
        pb[2],
        fixed(d, 3)
    )
}

pub fn export_bundle(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<DiffState>();
    let (a, b, cmp) = {
        let st = inner.state.borrow();
        match (&st.diff.a, &st.diff.b, &st.diff.result) {
            (Some(a), Some(b), Some(c)) => (a.clone(), b.clone(), c.clone()),
            _ => {
                status(inner, "Compare two images before exporting.", true);
                return;
            }
        }
    };
    let Some(dir) = inner.dialogs.export_folder() else {
        return;
    };
    let view = studio_core::export::DiffPresentation {
        style: style_of(g.get_style()),
        scale: scale_of(g.get_scale()),
        tolerance_as_entered: if g.get_percent() {
            format!("{} percent", g.get_tolerance())
        } else {
            format!("{} levels", g.get_tolerance())
        },
    };
    let opts = inner.export_options();
    status(inner, "Exporting…", false);
    inner.exec.run(
        move || studio_core::export::export_pixel_diff(&dir, &a, &b, &cmp, &view, &opts),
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
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<DiffState>();
    let Some(cmp) = inner.state.borrow().diff.result.clone() else {
        return;
    };
    let Some(path) = inner.dialogs.save_png("difference_map.png") else {
        return;
    };
    let r = &cmp.result;
    let plane = RgbPlane::new(
        cmp.aligned_a.width(),
        cmp.aligned_a.height(),
        cmp.aligned_a.as_bytes(),
    )
    .ok();
    let rgba = render_rgba(
        r,
        style_of(g.get_style()),
        scale_of(g.get_scale()),
        plane.as_ref(),
    );
    match studio_core::export::png_bytes(r.width, r.height, &rgba)
        .and_then(|b| std::fs::write(&path, b))
    {
        Ok(()) => status(inner, format!("Saved {}", path.display()), false),
        Err(e) => status(inner, format!("Could not save the PNG: {e}"), true),
    }
}
