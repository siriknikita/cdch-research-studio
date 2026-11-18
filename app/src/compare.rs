//! Screen 3: CDCH comparison of two images (Δ = F_B − F_A).

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use ferris_cdch::INTENSITY_BINS;
use slint::{ComponentHandle, ModelRc, SharedPixelBuffer, VecModel};
use studio_core::cdch::{analyze_single, compare_cdch, CdchComparison, CenterMode};
use studio_core::loading::load_image;
use studio_core::prepare::{prepare, Preprocess};
use studio_core::render::{
    abs_delta_map, axis_label, bars_path, cdf_map, line_path, nice_max, signed_delta_map, Raster,
};
use studio_core::settings::Settings;

use crate::controller::{save_settings, with_inner, CompareResult, Inner};
use crate::difference::card_for;
use crate::util::{exact, fixed, grouped, percent, to_image};
use crate::{CompareState, DiffState, Metric, SingleState};

fn preprocess_of(i: i32) -> Preprocess {
    if i == 1 {
        Preprocess::WORKBENCH_256
    } else {
        Preprocess::Original
    }
}

pub fn apply_settings(ui: &crate::AppWindow, s: &Settings) {
    let g = ui.global::<CompareState>();
    g.set_angle_step(s.compare_angle_step as i32);
    let step = s.compare_angle_step.clamp(1, 360) as i32;
    g.set_n_rays((360 + step - 1) / step);
    g.set_center_mode(s.compare_center);
    g.set_preprocess(s.compare_preprocess);
}

pub fn read_settings(ui: &crate::AppWindow, s: &mut Settings) {
    let g = ui.global::<CompareState>();
    s.compare_angle_step = g.get_angle_step().clamp(1, 360) as u32;
    s.compare_center = g.get_center_mode();
    s.compare_preprocess = g.get_preprocess();
}

pub fn wire(ui: &crate::AppWindow) {
    let g = ui.global::<CompareState>();
    g.on_open_a(|| with_inner(|i| open(i, true)));
    g.on_open_b(|| with_inner(|i| open(i, false)));
    g.on_use_difference_pair(|| with_inner(use_difference_pair));
    g.on_compute(|| with_inner(compute));
    g.on_params_changed(|| {
        with_inner(|i| {
            if let Some(ui) = i.ui() {
                let g = ui.global::<CompareState>();
                let step = g.get_angle_step().clamp(1, 360);
                g.set_n_rays((360 + step - 1) / step);
            }
            save_settings(i);
            mark_stale(
                i,
                "Parameters changed. Press Compute CDCH difference to update.",
            );
        })
    });
    g.on_export_bundle(|| with_inner(export_bundle));
    g.on_save_map_png(|| with_inner(save_map_png));
    g.on_ray_changed(|r| with_inner(|i| show_ray(i, r)));
    g.on_probe(|which, c, r| {
        let mut out = slint::SharedString::default();
        with_inner(|i| out = probe(i, which, c, r).into());
        out
    });
}

fn status(inner: &Inner, text: impl Into<String>, error: bool) {
    if let Some(ui) = inner.ui() {
        let g = ui.global::<CompareState>();
        g.set_status(text.into().into());
        g.set_status_error(error);
    }
}

/// Keep showing the previous result but say that it no longer matches the inputs.
pub fn mark_stale(inner: &Inner, why: &str) {
    if inner.state.borrow().compare.result.is_some() {
        status(inner, why, false);
    }
}

pub fn open(inner: &Rc<Inner>, is_a: bool) {
    let title = if is_a {
        "Open image A (reference)"
    } else {
        "Open image B (compared)"
    };
    if let Some(p) = inner.dialogs.open_image(title) {
        load_path(inner, is_a, p);
    }
}

pub fn load_path(inner: &Rc<Inner>, is_a: bool, path: PathBuf) {
    let Some(ui) = inner.ui() else { return };
    ui.global::<CompareState>().set_busy(true);
    inner.exec.run(
        move || {
            let img = load_image(&path)?;
            let info = card_for(&img);
            Ok::<_, studio_core::loading::LoadError>((Arc::new(img), info))
        },
        move |inner, result| {
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<CompareState>();
            g.set_busy(false);
            match result {
                Ok((img, info)) => {
                    let card = info.into_card();
                    if is_a {
                        inner.state.borrow_mut().compare.a = Some(img);
                        g.set_a(card);
                    } else {
                        inner.state.borrow_mut().compare.b = Some(img);
                        g.set_b(card);
                    }
                    let both = {
                        let st = inner.state.borrow();
                        st.compare.a.is_some() && st.compare.b.is_some()
                    };
                    if both {
                        status(
                            inner,
                            "Both images are ready. Press Compute CDCH difference.",
                            false,
                        );
                    }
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

fn use_difference_pair(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let (a, b) = {
        let st = inner.state.borrow();
        (st.diff.a.clone(), st.diff.b.clone())
    };
    let (Some(a), Some(b)) = (a, b) else {
        status(
            inner,
            "Open both images on the Image difference screen first.",
            true,
        );
        return;
    };
    let d = ui.global::<DiffState>();
    let g = ui.global::<CompareState>();
    g.set_a(d.get_a());
    g.set_b(d.get_b());
    {
        let mut st = inner.state.borrow_mut();
        st.compare.a = Some(a.clone());
        st.compare.b = Some(b.clone());
    }
    status(
        inner,
        format!(
            "Using the pair from Image difference: {} and {}.",
            a.file_name, b.file_name
        ),
        false,
    );
}

fn buffer(r: &Raster) -> SharedPixelBuffer<slint::Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(&r.rgba, r.width as u32, r.height as u32)
}

pub fn compute(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<CompareState>();
    let (a, b) = {
        let st = inner.state.borrow();
        (st.compare.a.clone(), st.compare.b.clone())
    };
    let (Some(a), Some(b)) = (a, b) else {
        status(inner, "The comparison needs two images.", true);
        return;
    };
    let step = g.get_angle_step().clamp(1, 360) as u32;
    let pre = preprocess_of(g.get_preprocess());
    let center = match g.get_center_mode() {
        1 => CenterMode::Midpoint,
        2 => {
            // The centre currently set on the Single-image screen, relative to its image.
            let s = ui.global::<SingleState>();
            let card = s.get_image();
            if !card.loaded || s.get_center_error() != "" {
                status(inner, "Set a valid centre on the Single-image screen first, or choose another centre option.", true);
                return;
            }
            CenterMode::Relative {
                x: s.get_center_x() as f64,
                y: s.get_center_y() as f64,
                ref_w: card.width as usize,
                ref_h: card.height as usize,
            }
        }
        _ => CenterMode::Archived,
    };
    let alpha = inner.alpha();
    let analyzer = inner.analyzer.clone();
    let gen = {
        let mut st = inner.state.borrow_mut();
        st.compare.generation += 1;
        st.compare.generation
    };
    g.set_busy(true);
    status(
        inner,
        "Computing CDCH A, CDCH B and their difference…",
        false,
    );
    inner.exec.run(
        move || -> Result<_, String> {
            let pa = Arc::new(prepare(&a, alpha, pre));
            let pb = Arc::new(prepare(&b, alpha, pre));
            let sa = analyze_single(&analyzer, &pa, center, step).map_err(|e| format!("A: {e}"))?;
            let sb = analyze_single(&analyzer, &pb, center, step).map_err(|e| format!("B: {e}"))?;
            let cmp = compare_cdch(sa, sb).map_err(|e| e.to_string())?;
            let rays = cmp.metrics.rays;
            let scale = cmp.metrics.max_abs;
            let maps = [
                buffer(&cdf_map(&cmp.a.result)),
                buffer(&cdf_map(&cmp.b.result)),
                buffer(&signed_delta_map(&cmp.delta, rays, scale)),
                buffer(&abs_delta_map(&cmp.delta, rays, scale)),
            ];
            Ok((
                Arc::new(CompareResult {
                    prep_a: pa,
                    prep_b: pb,
                    cmp,
                }),
                maps,
            ))
        },
        move |inner, result| {
            if inner.state.borrow().compare.generation != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<CompareState>();
            g.set_busy(false);
            match result {
                Ok((res, [ma, mb, ms, mabs])) => {
                    g.set_map_a(to_image(ma));
                    g.set_map_b(to_image(mb));
                    g.set_map_signed(to_image(ms));
                    g.set_map_abs(to_image(mabs));
                    show_result(inner, &res.cmp);
                    inner.state.borrow_mut().compare.result = Some(res.clone());
                    let sel = g
                        .get_selected_ray()
                        .clamp(0, res.cmp.metrics.rays as i32 - 1);
                    g.set_selected_ray(sel);
                    show_ray(inner, sel);
                }
                Err(e) => status(inner, format!("The comparison failed: {e}"), true),
            }
        },
    );
}

fn show_result(inner: &Inner, cmp: &CdchComparison) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<CompareState>();
    let m = &cmp.metrics;
    g.set_n_rays(m.rays as i32);
    g.set_has_result(true);
    g.set_max_abs_label(format!("colour scale ±{}", fixed(m.max_abs, 4)).into());
    let t = |label: &str, value: String, hint: &str| Metric {
        label: label.into(),
        value: value.into(),
        hint: hint.into(),
    };
    let (ca, cb) = (cmp.a.result.params().center, cmp.b.result.params().center);
    let metrics = vec![
        t("MAE", fixed(m.mae, 6), "mean |Δ|"),
        t("RMSE", fixed(m.rmse, 6), ""),
        t("Max |Δ|", fixed(m.max_abs, 6), ""),
        t("Mean Δ", fixed(m.mean_signed, 6), "signed (B − A)"),
        t("Cells |Δ| > 10⁻⁷", percent(m.nonzero_fraction), ""),
        t("Cells Δ > 0", percent(m.positive_fraction), "B above A"),
        t("Cells Δ < 0", percent(m.negative_fraction), "B below A"),
        t(
            "Matrix",
            format!("{} × 256", m.rays),
            &format!("{} cells", grouped(m.samples)),
        ),
        t(
            "Centre A",
            format!("({}, {})", ca.x, ca.y),
            &format!("{} × {} px", cmp.a.result.width(), cmp.a.result.height()),
        ),
        t(
            "Centre B",
            format!("({}, {})", cb.x, cb.y),
            &format!("{} × {} px", cmp.b.result.width(), cmp.b.result.height()),
        ),
    ];
    let mut metrics = metrics;
    if m.nan_cells > 0 {
        metrics.push(t("Excluded NaN cells", grouped(m.nan_cells), "empty rays"));
    }
    g.set_metrics(ModelRc::new(VecModel::from(metrics)));
    let ya = nice_max(cmp.mean_abs_by_angle.iter().copied().fold(0.0, f64::max));
    g.set_by_angle_path(line_path(&cmp.mean_abs_by_angle, 0.0, ya).into());
    g.set_by_angle_max(axis_label(ya).into());
    let yi = nice_max(
        cmp.mean_abs_by_intensity
            .iter()
            .copied()
            .fold(0.0, f64::max),
    );
    g.set_by_intensity_path(line_path(&cmp.mean_abs_by_intensity, 0.0, yi).into());
    g.set_by_intensity_max(axis_label(yi).into());
    let total = m.samples.max(1) as f64;
    let shares: Vec<f64> = cmp
        .delta_histogram
        .iter()
        .map(|&c| c as f64 / total)
        .collect();
    let yd = nice_max(shares.iter().copied().fold(0.0, f64::max));
    let edges = CdchComparison::delta_edges();
    g.set_dist_bars(bars_path(&edges, &shares, -1.0, 1.0, yd).into());
    g.set_dist_y_max(axis_label(yd).into());
    let cum = image_diff::cumulative_normalized(&cmp.delta_histogram);
    // The cumulative curve is drawn on the same axis, scaled to its maximum (1 → top).
    let pts: Vec<(f64, f64)> = std::iter::once((-1.0, 0.0))
        .chain(cum.iter().enumerate().map(|(k, &c)| (edges[k + 1], c * yd)))
        .collect();
    g.set_dist_cdf_path(studio_core::render::xy_path(&pts, -1.0, 1.0, 0.0, yd).into());
    status(
        inner,
        format!("Done: {} rays × 256 intensities. Both CDCHs computed with the same protocol by Ferris {}.", m.rays, ferris_cdch::VERSION),
        false,
    );
}

fn show_ray(inner: &Inner, ray: i32) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<CompareState>();
    let Some(res) = inner.state.borrow().compare.result.clone() else {
        return;
    };
    let cmp = &res.cmp;
    let rays = cmp.metrics.rays;
    if rays == 0 {
        return;
    }
    let i = (ray.max(0) as usize).min(rays - 1);
    g.set_ray_title(format!("Ray {} of {} · {}°", i + 1, rays, cmp.a.result.angle(i)).into());
    g.set_ray_a_path(line_path(cmp.a.result.cdf(i), 0.0, 1.0).into());
    g.set_ray_b_path(line_path(cmp.b.result.cdf(i), 0.0, 1.0).into());
    let delta = &cmp.delta[i * INTENSITY_BINS..(i + 1) * INTENSITY_BINS];
    let ymax = nice_max(delta.iter().map(|d| d.abs()).fold(0.0, f64::max));
    g.set_ray_delta_path(line_path(delta, -ymax, ymax).into());
    g.set_ray_delta_max(axis_label(ymax).into());
}

fn probe(inner: &Inner, which: i32, col: i32, intensity: i32) -> String {
    let Some(res) = inner.state.borrow().compare.result.clone() else {
        return String::new();
    };
    let cmp = &res.cmp;
    if col < 0 || col as usize >= cmp.metrics.rays || !(0..256).contains(&intensity) {
        return String::new();
    }
    let (i, b) = (col as usize, intensity as usize);
    let (fa, fb) = (cmp.a.result.cdf(i)[b], cmp.b.result.cdf(i)[b]);
    let d = cmp.delta[i * INTENSITY_BINS + b];
    let name = ["A", "B", "Δ", "|Δ|"]
        .get(which as usize)
        .copied()
        .unwrap_or("");
    format!(
        "[{name}] θ = {}° · intensity {} · F_A = {} · F_B = {} · Δ = {}",
        cmp.a.result.angle(i),
        b,
        exact(fa),
        exact(fb),
        exact(d)
    )
}

pub fn export_bundle(inner: &Rc<Inner>) {
    let (a, b, res) = {
        let st = inner.state.borrow();
        match (&st.compare.a, &st.compare.b, &st.compare.result) {
            (Some(a), Some(b), Some(r)) => (a.clone(), b.clone(), r.clone()),
            _ => {
                status(inner, "Compute the comparison before exporting.", true);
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
        move || {
            studio_core::export::export_cdch_comparison(
                &dir,
                &a,
                &b,
                &res.prep_a,
                &res.prep_b,
                &res.cmp,
                &opts,
            )
        },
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
    let Some(res) = inner.state.borrow().compare.result.clone() else {
        return;
    };
    let Some(path) = inner.dialogs.save_png("cdch_delta_map.png") else {
        return;
    };
    let cmp = &res.cmp;
    match studio_core::export::save_png(
        &path,
        &signed_delta_map(&cmp.delta, cmp.metrics.rays, cmp.metrics.max_abs),
    ) {
        Ok(()) => status(inner, format!("Saved {}", path.display()), false),
        Err(e) => status(inner, format!("Could not save the PNG: {e}"), true),
    }
}
