//! Simplified mode: the CDCH Workbench (`CDCH_Workbench_Clean.html`) reproduced
//! natively. The event handling mirrors the page's JavaScript and PyScript; all
//! numbers come from `studio_core::workbench` (CDCH from Ferris).

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

use ferris_cdch::{CdchResult, OwnedRgbImage};
use slint::{ComponentHandle, ModelRc, SharedPixelBuffer, SharedString, VecModel};
use studio_core::loading::{load_image, LoadedImage};
use studio_core::workbench::{
    self as wb, chart_x_skip, chart_y_ticks, js_number, js_to_fixed, py_grouped, spline_controls,
    DiffParams, DiffResult, MapMode, PairResult,
};

use crate::controller::{save_settings, with_inner, Inner};
use crate::util::{display_buffer, display_buffer_rgb, to_image};
use crate::{WbChart, WbMetric, WbState, WbTick};

/// Simplified-mode data held by the controller.
#[derive(Default)]
pub struct WbData {
    pub s_image: Option<Arc<LoadedImage>>,
    pub s_canvas: Option<Arc<OwnedRgbImage>>,
    pub s_result: Option<Arc<CdchResult>>,
    pub s_hist: Option<Arc<Vec<u8>>>,
    pub s_gen: Arc<AtomicU64>,
    pub d_a: Option<Arc<LoadedImage>>,
    pub d_b: Option<Arc<LoadedImage>>,
    pub d_gen: Arc<AtomicU64>,
    pub c_a: Option<Arc<LoadedImage>>,
    pub c_b: Option<Arc<LoadedImage>>,
    pub c_result: Option<Arc<PairResult>>,
    pub c_gen: Arc<AtomicU64>,
}

// ---------------------------------------------------------------------------------
// JavaScript value semantics
// ---------------------------------------------------------------------------------

/// `parseInt(s, 10)`: leading whitespace, optional sign, digits; `None` for NaN.
pub fn js_parse_int(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => (-1, &t[1..]),
        Some(b'+') => (1, &t[1..]),
        _ => (1, t),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().map(|v| sign * v)
}

/// `Number(s)` for the strings an `<input type=number>` can hold: empty → 0.
pub fn js_number_of(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Python 3 `round()` (half to even).
fn py_round(x: f64) -> f64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        2.0 * (x / 2.0).round()
    } else {
        r
    }
}

fn js_round(x: f64) -> f64 {
    ferris_cdch::core::js::round(x)
}

const STEP_ALERT: &str = "Будь ласка введіть коректне значення між 1 - 360";

fn alert(inner: &Inner, text: &str) {
    if let Some(ui) = inner.ui() {
        ui.global::<WbState>().set_alert(text.into());
    }
}

/// Start a new computation generation; results of older ones are discarded.
fn next_gen(cell: &AtomicU64) -> u64 {
    cell.fetch_add(1, Relaxed) + 1
}

/// Write an export, or show the page's alert if encoding or writing fails.
fn save_bytes(inner: &Inner, path: &std::path::Path, bytes: std::io::Result<Vec<u8>>) {
    if let Err(e) = bytes.and_then(|b| std::fs::write(path, b)) {
        alert(inner, &format!("Не вдалося зберегти файл: {e}"));
    }
}

fn image_title(is_a: bool) -> &'static str {
    if is_a {
        "Зображення A"
    } else {
        "Зображення B"
    }
}

fn raster(rgba: &[u8], w: usize, h: usize) -> SharedPixelBuffer<slint::Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(rgba, w as u32, h as u32)
}

/// True in builds with the `simplified-only` feature (no advanced interface).
pub const SIMPLIFIED_ONLY: bool = cfg!(feature = "simplified-only");

pub fn apply_settings(ui: &crate::AppWindow, s: &studio_core::settings::Settings) {
    ui.global::<crate::AppState>()
        .set_simplified(s.simplified_mode || SIMPLIFIED_ONLY);
    ui.global::<WbState>().set_nav_collapsed(s.wb_nav_collapsed);
}

pub fn read_settings(ui: &crate::AppWindow, s: &mut studio_core::settings::Settings) {
    // A simplified-only build keeps the saved choice for builds that have both modes.
    if !SIMPLIFIED_ONLY {
        s.simplified_mode = ui.global::<crate::AppState>().get_simplified();
    }
    s.wb_nav_collapsed = ui.global::<WbState>().get_nav_collapsed();
}

pub fn wire(ui: &crate::AppWindow) {
    let g = ui.global::<WbState>();
    g.on_s_open(|| with_inner(s_open));
    g.on_s_center(|| with_inner(s_center));
    g.on_s_intensity_center(|| with_inner(s_intensity_center));
    g.on_s_save_png(|| with_inner(s_save_png));
    g.on_s_pick(|x, y| with_inner(|i| s_pick(i, x as f64, y as f64)));
    g.on_s_x_edited(|| with_inner(|i| s_coord_edited(i, 0)));
    g.on_s_y_edited(|| with_inner(|i| s_coord_edited(i, 1)));
    g.on_s_step_edited(|| with_inner(s_step_edited));
    g.on_s_slider(|which, v| with_inner(|i| s_slider(i, which, v)));

    g.on_d_open_a(|| with_inner(|i| d_open(i, true)));
    g.on_d_open_b(|| with_inner(|i| d_open(i, false)));
    g.on_d_tol_slider(|v| with_inner(|i| d_tol_slider(i, v)));
    g.on_d_tol_edited(|| with_inner(d_tol_edited));
    g.on_d_bin_slider(|v| {
        with_inner(|i| {
            if let Some(ui) = i.ui() {
                let g = ui.global::<WbState>();
                g.set_d_bin(v.round());
                g.set_d_bin_text(js_number(v.round() as f64).into());
            }
        })
    });
    g.on_d_bin_committed(|| with_inner(d_bin_committed));
    g.on_d_percent_toggled(|c| with_inner(|i| d_percent_toggled(i, c)));
    g.on_d_option_toggled(|| with_inner(d_compute));

    g.on_c_open_a(|| with_inner(|i| c_open(i, true)));
    g.on_c_open_b(|| with_inner(|i| c_open(i, false)));
    g.on_c_reuse(|| with_inner(c_reuse));
    g.on_c_step_edited(|| with_inner(c_step_edited));
    g.on_c_step_slid(|v| {
        with_inner(|i| {
            if let Some(ui) = i.ui() {
                let g = ui.global::<WbState>();
                g.set_c_step_slider(v.round());
                g.set_c_step(js_number(v.round() as f64).into());
            }
            c_auto(i);
        })
    });
    g.on_c_center_selected(|| with_inner(c_auto));
    g.on_c_shown(|| with_inner(c_shown));
    g.on_c_save_json(|| with_inner(c_save_json));
    g.on_c_save_csv(|| with_inner(c_save_csv));
    g.on_c_save_png(|| with_inner(c_save_png));
    g.on_c_probe_at(|col, v| {
        let mut out = SharedString::from("Наведіть курсор на матрицю для значень");
        with_inner(|i| {
            if let Some(r) = i.state.borrow().wb.c_result.clone() {
                if (col as usize) < r.rays && (0..256).contains(&v) {
                    out = wb::probe_text(&r, col as usize, v as usize).into();
                }
            }
        });
        out
    });
}

// ---------------------------------------------------------------------------------
// 01 · single image
// ---------------------------------------------------------------------------------

fn s_open(inner: &Rc<Inner>) {
    let Some(path) = inner.dialogs.open_image("Виберіть зображення") else {
        return;
    };
    s_load(inner, path);
}

/// Load an image into screen 01 (also used for command-line paths).
pub fn s_load(inner: &Rc<Inner>, path: PathBuf) {
    let gen = next_gen(&inner.state.borrow().wb.s_gen);
    inner.exec.run(
        move || {
            let img = load_image(&path)?;
            let canvas = wb::single_canvas(&img);
            let buf = display_buffer_rgb(canvas.as_bytes(), canvas.width(), canvas.height());
            Ok::<_, studio_core::loading::LoadError>((Arc::new(img), Arc::new(canvas), buf))
        },
        move |inner, res| {
            if inner.state.borrow().wb.s_gen.load(Relaxed) != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<WbState>();
            match res {
                Ok((img, canvas, buf)) => {
                    g.set_s_canvas(to_image(buf));
                    g.set_s_cw(canvas.width() as i32);
                    g.set_s_ch(canvas.height() as i32);
                    g.set_s_info(
                        format!("Ширина: {}px, Висота: {}px", img.width, img.height).into(),
                    );
                    g.set_s_has_image(true);
                    g.set_s_has_result(false);
                    g.set_s_status("Готовий до генерації".into());
                    g.set_s_status_done(false);
                    {
                        let mut st = inner.state.borrow_mut();
                        st.wb.s_image = Some(img);
                        st.wb.s_canvas = Some(canvas);
                        st.wb.s_result = None;
                    }
                    // drawMarker(parseInt(x), parseInt(y))
                    s_update_marker(inner);
                    s_generate(inner);
                }
                Err(e) => alert(inner, &format!("Не вдалося відкрити зображення. {e}")),
            }
        },
    );
}

fn s_update_marker(inner: &Inner) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    if let (Some(x), Some(y)) = (js_parse_int(&g.get_s_x()), js_parse_int(&g.get_s_y())) {
        g.set_s_marker_x(x as f32);
        g.set_s_marker_y(y as f32);
    }
}

/// bindPair(sync(false)) for the X / Y number fields: round and clamp to [0, size-1].
fn s_coord_edited(inner: &Rc<Inner>, which: i32) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let (text, hi) = if which == 0 {
        (g.get_s_x(), (g.get_s_cw() - 1).max(0))
    } else {
        (g.get_s_y(), (g.get_s_ch() - 1).max(0))
    };
    if let Some(v) = js_number_of(&text) {
        let c = js_round(v).clamp(0.0, hi as f64);
        let s: SharedString = js_number(c).into();
        if s != text {
            if which == 0 {
                g.set_s_x(s);
            } else {
                g.set_s_y(s);
            }
        }
    }
    s_update_marker(inner);
    s_generate(inner);
}

fn s_step_edited(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    if let Some(v) = js_number_of(&g.get_s_step()) {
        let c = js_round(v).clamp(1.0, 360.0);
        let s: SharedString = js_number(c).into();
        if s != g.get_s_step() {
            g.set_s_step(s);
        }
    }
    s_generate(inner);
}

fn s_slider(inner: &Rc<Inner>, which: i32, v: f32) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let s: SharedString = js_number(v.round() as f64).into();
    match which {
        0 => g.set_s_x(s),
        1 => g.set_s_y(s),
        _ => g.set_s_step(s),
    }
    s_update_marker(inner);
    s_generate(inner);
}

fn s_pick(inner: &Rc<Inner>, x: f64, y: f64) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let cx = js_round(x).clamp(0.0, (g.get_s_cw() - 1) as f64);
    let cy = js_round(y).clamp(0.0, (g.get_s_ch() - 1) as f64);
    g.set_s_x(js_number(cx).into());
    g.set_s_y(js_number(cy).into());
    s_update_marker(inner);
    s_generate(inner);
}

fn s_step(inner: &Inner) -> Option<u32> {
    let ui = inner.ui()?;
    js_parse_int(&ui.global::<WbState>().get_s_step())
        .filter(|s| (1..=360).contains(s))
        .map(|s| s as u32)
}

/// Regenerate after any change of centre or step (the simplified mode has no
/// "Згенерувати CDCH" button). Incomplete input is ignored until it becomes valid.
fn s_generate(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    if let (Some(x), Some(y), Some(step)) = (
        js_parse_int(&g.get_s_x()),
        js_parse_int(&g.get_s_y()),
        s_step(inner),
    ) {
        s_compute(inner, x as f64, y as f64, step);
    }
}

fn s_center(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let (cx, cy) = (g.get_s_cw() as f64 / 2.0, g.get_s_ch() as f64 / 2.0);
    g.set_s_x(js_number(cx).into());
    g.set_s_y(js_number(cy).into());
    g.set_s_marker_x(cx as f32);
    g.set_s_marker_y(cy as f32);
    match s_step(inner) {
        Some(step) => s_compute(inner, cx, cy, step),
        None => alert(inner, STEP_ALERT),
    }
}

fn s_intensity_center(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let (min, max) = (js_parse_int(&g.get_s_min()), js_parse_int(&g.get_s_max()));
    let (Some(min), Some(max)) = (min, max) else {
        alert(
            inner,
            "Будь ласка, введіть коректний діапазон інтенсивності.",
        );
        return;
    };
    if min > max {
        alert(
            inner,
            "Будь ласка, введіть коректний діапазон інтенсивності.",
        );
        return;
    }
    let Some(canvas) = inner.state.borrow().wb.s_canvas.clone() else {
        return;
    };
    // Luma is always 0..=255, so clamping the bounds changes no result.
    let (lo, hi) = (min.clamp(0, 255) as u8, max.clamp(0, 255) as u8);
    let found = if max < 0 || min > 255 {
        None
    } else {
        ferris_cdch::intensity_centroid(&canvas.view(), lo, hi)
            .ok()
            .flatten()
    };
    match found {
        Some(c) => {
            g.set_s_x(js_number(c.x).into());
            g.set_s_y(js_number(c.y).into());
            g.set_s_marker_x(c.x as f32);
            g.set_s_marker_y(c.y as f32);
            match s_step(inner) {
                Some(step) => s_compute(inner, c.x, c.y, step),
                None => alert(inner, STEP_ALERT),
            }
        }
        None => alert(inner, "Немає пікселів у заданому діапазоні."),
    }
}

fn s_compute(inner: &Rc<Inner>, x: f64, y: f64, step: u32) {
    let Some(canvas) = inner.state.borrow().wb.s_canvas.clone() else {
        return;
    };
    let analyzer = inner.analyzer.clone();
    let latest = inner.state.borrow().wb.s_gen.clone();
    let gen = next_gen(&latest);
    if let Some(ui) = inner.ui() {
        ui.global::<WbState>().set_s_busy(true);
    }
    inner.exec.run(
        move || {
            if latest.load(Relaxed) != gen {
                return Ok(None); // superseded while queued (e.g. a slider drag)
            }
            let r = wb::single_cdch(&analyzer, &canvas, x, y, step)?;
            let px = wb::histogram_canvas(&r);
            let buf = raster(&px, wb::HIST_W, wb::HIST_H);
            Ok::<_, ferris_cdch::FerrisError>(Some((Arc::new(r), Arc::new(px), buf)))
        },
        move |inner, res| {
            if inner.state.borrow().wb.s_gen.load(Relaxed) != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<WbState>();
            g.set_s_busy(false);
            match res {
                Ok(None) => {}
                Ok(Some((r, px, buf))) => {
                    g.set_s_hist(to_image(buf));
                    g.set_s_has_result(true);
                    g.set_s_status("CDCH згенеровано".into());
                    g.set_s_status_done(true);
                    let mut st = inner.state.borrow_mut();
                    st.wb.s_result = Some(r);
                    st.wb.s_hist = Some(px);
                }
                Err(e) => alert(inner, &e.to_string()),
            }
        },
    );
}

fn s_save_png(inner: &Rc<Inner>) {
    let Some(px) = inner.state.borrow().wb.s_hist.clone() else {
        return;
    };
    let Some(path) = inner.dialogs.save_png("histogram_image.png") else {
        return;
    };
    save_bytes(
        inner,
        &path,
        studio_core::export::png_bytes(wb::HIST_W, wb::HIST_H, &px),
    );
}

// ---------------------------------------------------------------------------------
// 02 · image difference
// ---------------------------------------------------------------------------------

fn d_open(inner: &Rc<Inner>, is_a: bool) {
    let Some(path) = inner.dialogs.open_image(image_title(is_a)) else {
        return;
    };
    d_load(inner, is_a, path);
}

/// Load A or B into screen 02 (also used for command-line paths).
pub fn d_load(inner: &Rc<Inner>, is_a: bool, path: PathBuf) {
    inner.exec.run(
        move || {
            let img = load_image(&path)?;
            let buf = display_buffer(&img.rgba, img.width, img.height);
            Ok::<_, studio_core::loading::LoadError>((Arc::new(img), buf))
        },
        move |inner, res| {
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<WbState>();
            match res {
                Ok((img, buf)) => {
                    let dims: SharedString = format!("{} × {} px", img.width, img.height).into();
                    if is_a {
                        g.set_d_a_preview(to_image(buf));
                        g.set_d_a_loaded(true);
                        g.set_d_dims_a(dims);
                        inner.state.borrow_mut().wb.d_a = Some(img);
                    } else {
                        g.set_d_b_preview(to_image(buf));
                        g.set_d_b_loaded(true);
                        g.set_d_dims_b(dims);
                        inner.state.borrow_mut().wb.d_b = Some(img);
                    }
                    d_compute(inner);
                }
                Err(e) => alert(inner, &format!("Не вдалося відкрити зображення. {e}")),
            }
        },
    );
}

fn d_tol_slider(inner: &Rc<Inner>, v: f32) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    g.set_d_tol(v.round());
    g.set_d_tol_text(js_number(v.round() as f64).into());
    d_compute(inner);
}

fn d_tol_edited(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let max = if g.get_d_percent() { 100.0 } else { 255.0 };
    if let Some(v) = js_number_of(&g.get_d_tol_text()) {
        // The range input rounds to its step of 1.
        g.set_d_tol(js_round(v.clamp(0.0, max)) as f32);
        d_compute(inner);
    }
}

fn d_bin_committed(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    if let Some(v) = js_number_of(&g.get_d_bin_text()) {
        let c = js_round(v).clamp(1.0, 64.0);
        g.set_d_bin_text(js_number(c).into());
        g.set_d_bin(c as f32);
    }
    d_compute(inner);
}

fn d_percent_toggled(inner: &Rc<Inner>, percent: bool) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let cur = g.get_d_tol() as f64;
    let v = if percent {
        py_round(cur * 100.0 / 255.0).clamp(0.0, 100.0)
    } else {
        py_round(cur * 255.0 / 100.0).clamp(0.0, 255.0)
    };
    g.set_d_percent(percent);
    g.set_d_tol(v as f32);
    g.set_d_tol_text(js_number(v).into());
    d_compute(inner);
}

/// `_get_step()`: int(float(value)) clamped to 1..=64, 4 on error.
fn d_step(text: &str) -> u32 {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.trunc().clamp(1.0, 64.0) as u32)
        .unwrap_or(4)
}

fn d_compute(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let (a, b) = {
        let st = inner.state.borrow();
        (st.wb.d_a.clone(), st.wb.d_b.clone())
    };
    let (Some(a), Some(b)) = (a, b) else {
        return;
    };
    let params = DiffParams {
        grayscale: g.get_d_gray(),
        percent: g.get_d_percent(),
        tolerance: g.get_d_tol().trunc() as i32,
        scale_b_to_a: g.get_d_swap(),
        step: d_step(&g.get_d_bin_text()),
    };
    let latest = inner.state.borrow().wb.d_gen.clone();
    let gen = next_gen(&latest);
    inner.exec.run(
        move || {
            if latest.load(Relaxed) != gen {
                return None;
            }
            let r = wb::pixel_difference(&a, &b, &params);
            let buf = display_buffer_rgb(&r.result_rgb, r.width, r.height);
            Some((Arc::new(r), buf))
        },
        move |inner, res| {
            let Some((r, buf)) = res else { return };
            if inner.state.borrow().wb.d_gen.load(Relaxed) != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            d_show(&ui, &r, buf);
        },
    );
}

fn d_show(ui: &crate::AppWindow, r: &DiffResult, buf: SharedPixelBuffer<slint::Rgba8Pixel>) {
    let g = ui.global::<WbState>();
    g.set_d_result(to_image(buf));
    g.set_d_has_result(true);
    g.set_d_dims_a(format!("{} × {} px", r.dims_a.0, r.dims_a.1).into());
    g.set_d_dims_b(format!("{} × {} px", r.dims_b.0, r.dims_b.1).into());
    g.set_d_dims_r(format!("{} × {} px", r.width, r.height).into());
    g.set_d_tol_disp(r.tolerance_display.clone().into());
    g.set_d_total(py_grouped(r.total).into());
    g.set_d_red_line(
        format!(
            "Червоних (A > B): {} ({}%)",
            py_grouped(r.positive),
            r.percent_of(r.positive)
        )
        .into(),
    );
    g.set_d_blue_line(
        format!(
            "Синіх (A < B): {} ({}%)",
            py_grouped(r.negative),
            r.percent_of(r.negative)
        )
        .into(),
    );
    g.set_d_same_line(
        format!(
            "Без змін (у межах допуску): {} ({}%)",
            py_grouped(r.same),
            r.percent_of(r.same)
        )
        .into(),
    );
    g.set_d_size_note(r.size_note.clone().unwrap_or_default().into());
    let labels: Vec<String> = r.centers.iter().map(|c| js_number(*c)).collect();
    g.set_d_chart_red(bar_chart(&labels, &r.rel_pos));
    g.set_d_chart_blue(bar_chart(&labels, &r.rel_neg));
    g.set_d_chart_cdf(cdf_chart(&labels, &r.cdf_pos, &r.cdf_neg));
}

const PLOT_H: f64 = 151.2;

fn axis_left(ticks: &[(f64, String)]) -> f64 {
    let chars = ticks.iter().map(|t| t.1.chars().count()).max().unwrap_or(1) as f64;
    10.7 + 6.68 * chars
}

fn ticks_model(t: Vec<WbTick>) -> ModelRc<WbTick> {
    ModelRc::new(VecModel::from(t))
}

fn bar_chart(labels: &[String], values: &[f64]) -> WbChart {
    let n = values.len().max(1);
    let (ymax, yt) = chart_y_ticks(values.iter().copied().fold(0.0, f64::max), PLOT_H);
    let left = axis_left(&yt);
    let skip = chart_x_skip(n, 475.0 - left);
    let cat = 1000.0 / n as f64;
    let bw = cat * 0.25 * 0.225;
    let mut bars = String::new();
    for (i, &v) in values.iter().enumerate() {
        if v <= 0.0 {
            continue;
        }
        let xc = (i as f64 + 0.5) * cat;
        let y = 1000.0 * (1.0 - v / ymax);
        bars.push_str(&format!(
            "M {:.3} 1000 L {:.3} {:.3} L {:.3} {:.3} L {:.3} 1000 Z ",
            xc - bw / 2.0,
            xc - bw / 2.0,
            y,
            xc + bw / 2.0,
            y,
            xc + bw / 2.0
        ));
    }
    let shown: Vec<usize> = (0..n).step_by(skip).collect();
    WbChart {
        left: left as f32,
        y_ticks: ticks_model(
            yt.iter()
                .map(|(v, l)| WbTick {
                    frac: (v / ymax) as f32,
                    label: l.clone().into(),
                })
                .collect(),
        ),
        x_ticks: ticks_model(
            shown
                .iter()
                .map(|&i| WbTick {
                    frac: ((i as f64 + 0.5) / n as f64) as f32,
                    label: labels.get(i).cloned().unwrap_or_default().into(),
                })
                .collect(),
        ),
        x_grid: ModelRc::new(VecModel::from(
            shown
                .iter()
                .map(|&i| (i as f64 / n as f64) as f32)
                .chain(std::iter::once(1.0))
                .collect::<Vec<_>>(),
        )),
        bars: bars.trim_end().into(),
        line_a: "".into(),
        fill_a: "".into(),
        line_b: "".into(),
        fill_b: "".into(),
    }
}

/// Monotone-free Chart.js line (tension 0.15) in the 1000 x 1000 view box, plus its
/// fill to the x axis.
fn line_paths(values: &[f64], ymax: f64, plot_w: f64) -> (String, String) {
    let n = values.len();
    if n == 0 {
        return (String::new(), String::new());
    }
    let px: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            (
                if n > 1 {
                    i as f64 / (n - 1) as f64 * plot_w
                } else {
                    0.0
                },
                PLOT_H * (1.0 - v / ymax),
            )
        })
        .collect();
    let ctrl = spline_controls(&px, 0.15);
    let to_vb = |(x, y): (f64, f64)| {
        (
            x / plot_w * 1000.0,
            (y / PLOT_H * 1000.0).clamp(0.0, 1000.0),
        )
    };
    let mut d = String::new();
    let (x0, y0) = to_vb(px[0]);
    d.push_str(&format!("M {x0:.3} {y0:.3}"));
    for i in 1..n {
        let (c1x, c1y) = to_vb(ctrl[i - 1].1);
        let (c2x, c2y) = to_vb(ctrl[i].0);
        let (x, y) = to_vb(px[i]);
        d.push_str(&format!(
            " C {c1x:.3} {c1y:.3} {c2x:.3} {c2y:.3} {x:.3} {y:.3}"
        ));
    }
    let (xl, _) = to_vb(px[n - 1]);
    let fill = format!("{d} L {xl:.3} 1000 L {x0:.3} 1000 Z");
    (d, fill)
}

fn cdf_chart(labels: &[String], pos: &[f64], neg: &[f64]) -> WbChart {
    let n = pos.len().max(1);
    let (ymax, yt) = chart_y_ticks(1.0, PLOT_H);
    let left = axis_left(&yt);
    let plot_w = 966.0 - left;
    let skip = chart_x_skip(n, plot_w);
    let (la, fa) = line_paths(pos, ymax, plot_w);
    let (lb, fb) = line_paths(neg, ymax, plot_w);
    let frac = |i: usize| {
        if n > 1 {
            (i as f64 / (n - 1) as f64) as f32
        } else {
            0.0
        }
    };
    let shown: Vec<usize> = (0..n).step_by(skip).collect();
    WbChart {
        left: left as f32,
        y_ticks: ticks_model(
            yt.iter()
                .map(|(v, l)| WbTick {
                    frac: (v / ymax) as f32,
                    label: l.clone().into(),
                })
                .collect(),
        ),
        x_ticks: ticks_model(
            shown
                .iter()
                .map(|&i| WbTick {
                    frac: frac(i),
                    label: labels.get(i).cloned().unwrap_or_default().into(),
                })
                .collect(),
        ),
        x_grid: ModelRc::new(VecModel::from(
            shown.iter().map(|&i| frac(i)).collect::<Vec<_>>(),
        )),
        bars: "".into(),
        line_a: la.into(),
        fill_a: fa.into(),
        line_b: lb.into(),
        fill_b: fb.into(),
    }
}

// ---------------------------------------------------------------------------------
// 03 · CDCH difference
// ---------------------------------------------------------------------------------

fn c_status(inner: &Inner, text: &str) {
    if let Some(ui) = inner.ui() {
        ui.global::<WbState>().set_c_status(text.into());
    }
}

/// choose(): a new file invalidates the analysis and hides the results.
fn c_invalidate(inner: &Inner) {
    inner.state.borrow_mut().wb.c_result = None;
    if let Some(ui) = inner.ui() {
        ui.global::<WbState>().set_c_has_result(false);
    }
}

fn c_open(inner: &Rc<Inner>, is_a: bool) {
    let Some(path) = inner.dialogs.open_image(image_title(is_a)) else {
        return;
    };
    c_load(inner, is_a, path);
}

/// Load A or B into screen 03 (also used for command-line paths).
pub fn c_load(inner: &Rc<Inner>, is_a: bool, path: PathBuf) {
    inner.exec.run(
        move || {
            let img = load_image(&path)?;
            let buf = display_buffer(&img.rgba, img.width, img.height);
            Ok::<_, studio_core::loading::LoadError>((Arc::new(img), buf))
        },
        move |inner, res| {
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<WbState>();
            match res {
                Ok((img, buf)) => {
                    c_set_slot(inner, &g, is_a, img, to_image(buf));
                    c_invalidate(inner);
                    // The status line shows "A: … · B: …" in a hidden element; the
                    // visible status becomes empty.
                    c_status(inner, "");
                    c_auto(inner);
                }
                Err(e) => c_status(inner, &format!("Помилка: {e}")),
            }
        },
    );
}

fn c_set_slot(
    inner: &Inner,
    g: &WbState,
    is_a: bool,
    img: Arc<LoadedImage>,
    preview: slint::Image,
) {
    let dims: SharedString = format!("{} × {} px", img.width, img.height).into();
    if is_a {
        g.set_c_a_preview(preview);
        g.set_c_a_loaded(true);
        g.set_c_dims_a(dims);
        inner.state.borrow_mut().wb.c_a = Some(img);
    } else {
        g.set_c_b_preview(preview);
        g.set_c_b_loaded(true);
        g.set_c_dims_b(dims);
        inner.state.borrow_mut().wb.c_b = Some(img);
    }
}

fn c_reuse(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let (a, b) = {
        let st = inner.state.borrow();
        (st.wb.d_a.clone(), st.wb.d_b.clone())
    };
    let (Some(a), Some(b)) = (a, b) else {
        c_status(inner, "Спершу виберіть обидва файли на екрані 02.");
        return;
    };
    c_set_slot(inner, &g, true, a, g.get_d_a_preview());
    c_set_slot(inner, &g, false, b, g.get_d_b_preview());
    c_invalidate(inner);
    c_status(inner, "");
    c_auto(inner);
}

fn c_step_edited(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    if let Some(v) = js_number_of(&g.get_c_step()) {
        let c = js_round(v).clamp(1.0, 360.0);
        let s: SharedString = js_number(c).into();
        if s != g.get_c_step() {
            g.set_c_step(s);
        }
        g.set_c_step_slider(c.clamp(1.0, 30.0) as f32);
    }
    c_auto(inner);
}

/// Recompute after any change (the simplified mode has no "Обчислити" button), once
/// both images are chosen.
fn c_auto(inner: &Rc<Inner>) {
    let ready = {
        let st = inner.state.borrow();
        st.wb.c_a.is_some() && st.wb.c_b.is_some()
    };
    if ready {
        c_run(inner);
    }
}

/// Screen 03 became visible: with "same relative centre as screen 01", follow a
/// centre that was moved on screen 01 in the meantime.
fn c_shown(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    if g.get_c_center() != CENTER_SAME_AS_SCREEN_01 {
        return;
    }
    let used = inner.state.borrow().wb.c_result.as_ref().map(|r| r.center);
    if used != Some(c_center_point(&g)) {
        c_auto(inner);
    }
}

/// Index of "Такий самий відносний центр, як на екрані 01" in the centre select.
const CENTER_SAME_AS_SCREEN_01: i32 = 1;

fn c_center_point(g: &WbState) -> (f64, f64) {
    if g.get_c_center() == CENTER_SAME_AS_SCREEN_01 {
        let x = js_number_of(&g.get_s_x()).unwrap_or(f64::NAN);
        let y = js_number_of(&g.get_s_y()).unwrap_or(f64::NAN);
        wb::source_center(
            x,
            y,
            g.get_s_cw().max(0) as usize,
            g.get_s_ch().max(0) as usize,
        )
    } else {
        (128.0, 128.0)
    }
}

fn c_run(inner: &Rc<Inner>) {
    let Some(ui) = inner.ui() else { return };
    let g = ui.global::<WbState>();
    let (a, b) = {
        let st = inner.state.borrow();
        (st.wb.c_a.clone(), st.wb.c_b.clone())
    };
    let (Some(a), Some(b)) = (a, b) else {
        c_status(inner, "Для порівняння потрібні два зображення.");
        return;
    };
    let step =
        js_number_of(&g.get_c_step()).filter(|s| s.fract() == 0.0 && (1.0..=360.0).contains(s));
    let Some(step) = step else {
        c_status(inner, "Крок кута має бути цілим числом від 1 до 360.");
        return;
    };
    let center = c_center_point(&g);
    let analyzer = inner.analyzer.clone();
    let latest = inner.state.borrow().wb.c_gen.clone();
    let gen = next_gen(&latest);
    g.set_c_running(true);
    inner.exec.run(
        move || {
            if latest.load(Relaxed) != gen {
                return Ok(None);
            }
            let r = wb::cdch_pair(&analyzer, &a, &b, step as u32, center)?;
            let maps = [
                raster(
                    &wb::draw_map(&r.a, r.rays, MapMode::Gray, r.max_abs),
                    r.rays,
                    256,
                ),
                raster(
                    &wb::draw_map(&r.b, r.rays, MapMode::Gray, r.max_abs),
                    r.rays,
                    256,
                ),
                raster(
                    &wb::draw_map(&r.signed, r.rays, MapMode::Signed, r.max_abs),
                    r.rays,
                    256,
                ),
                raster(
                    &wb::draw_map(&r.absolute, r.rays, MapMode::Absolute, r.max_abs),
                    r.rays,
                    256,
                ),
            ];
            Ok::<_, ferris_cdch::FerrisError>(Some((Arc::new(r), maps)))
        },
        move |inner, res| {
            if inner.state.borrow().wb.c_gen.load(Relaxed) != gen {
                return;
            }
            let Some(ui) = inner.ui() else { return };
            let g = ui.global::<WbState>();
            g.set_c_running(false);
            match res {
                Ok(None) => {}
                Ok(Some((r, [ma, mb, ms, mabs]))) => {
                    g.set_c_map_a(to_image(ma));
                    g.set_c_map_b(to_image(mb));
                    g.set_c_map_signed(to_image(ms));
                    g.set_c_map_abs(to_image(mabs));
                    g.set_c_rays(r.rays as i32);
                    let metrics: Vec<WbMetric> = wb::metric_tiles(&r)
                        .into_iter()
                        .map(|(l, v)| WbMetric {
                            label: l.into(),
                            value: v.into(),
                        })
                        .collect();
                    g.set_c_metrics(ModelRc::new(VecModel::from(metrics)));
                    let (pa, ma_label) = draw_line(&r.by_angle);
                    let (pi, mi_label) = draw_line(&r.by_intensity);
                    g.set_c_angle_path(pa.into());
                    g.set_c_angle_max(ma_label.into());
                    g.set_c_int_path(pi.into());
                    g.set_c_int_max(mi_label.into());
                    g.set_c_has_result(true);
                    c_status(
                        inner,
                        &format!("Готово. {} напрямів × 256 рівнів інтенсивності.", r.rays),
                    );
                    inner.state.borrow_mut().wb.c_result = Some(r);
                }
                Err(e) => c_status(inner, &format!("Помилка: {e}")),
            }
        },
    );
}

/// `drawLine`: polyline in the 644 x 144 plot box and the `max.toFixed(4)` label.
fn draw_line(values: &[f64]) -> (String, String) {
    let max = values.iter().copied().fold(0.000001, f64::max);
    let n = values.len();
    let mut d = String::new();
    for (i, v) in values.iter().enumerate() {
        let x = i as f64 / (n.saturating_sub(1).max(1)) as f64 * 644.0;
        let y = 144.0 - v / max * 144.0;
        d.push_str(&format!(
            "{}{x:.3} {y:.3}",
            if i == 0 { "M " } else { " L " }
        ));
    }
    (d, js_to_fixed(max, 4))
}

fn c_save_json(inner: &Rc<Inner>) {
    let Some(r) = inner.state.borrow().wb.c_result.clone() else {
        return;
    };
    let Some(path) = inner
        .dialogs
        .save_as("cdch_difference_stats.json", "JSON", "json")
    else {
        return;
    };
    save_bytes(inner, &path, Ok(wb::stats_json(&r).into_bytes()));
}

fn c_save_csv(inner: &Rc<Inner>) {
    let Some(r) = inner.state.borrow().wb.c_result.clone() else {
        return;
    };
    let Some(path) = inner
        .dialogs
        .save_as("cdch_difference_signed.csv", "CSV", "csv")
    else {
        return;
    };
    save_bytes(inner, &path, Ok(wb::signed_csv(&r).into_bytes()));
}

fn c_save_png(inner: &Rc<Inner>) {
    let Some(r) = inner.state.borrow().wb.c_result.clone() else {
        return;
    };
    let Some(path) = inner.dialogs.save_png("cdch_difference_signed.png") else {
        return;
    };
    let px = wb::draw_map(&r.signed, r.rays, MapMode::Signed, r.max_abs);
    save_bytes(
        inner,
        &path,
        studio_core::export::png_bytes(r.rays, wb::PAIR_N, &px),
    );
}

/// Command-line images: the first opens on screen 01 and as A, the second as B.
pub fn open_paths(inner: &Rc<Inner>, paths: &[PathBuf]) {
    if let Some(p) = paths.first() {
        s_load(inner, p.clone());
        d_load(inner, true, p.clone());
        c_load(inner, true, p.clone());
    }
    if let Some(p) = paths.get(1) {
        d_load(inner, false, p.clone());
        c_load(inner, false, p.clone());
    }
}

/// Persist the mode when it changes.
pub fn mode_changed(inner: &Rc<Inner>) {
    save_settings(inner);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_parsing() {
        assert_eq!(js_parse_int("128"), Some(128));
        assert_eq!(js_parse_int(" 127.5"), Some(127));
        assert_eq!(js_parse_int("-3px"), Some(-3));
        assert_eq!(js_parse_int("abc"), None);
        assert_eq!(js_parse_int(""), None);
        assert_eq!(js_number_of(""), Some(0.0));
        assert_eq!(js_number_of("12.5"), Some(12.5));
        assert_eq!(js_number_of("12a"), None);
        assert_eq!(py_round(2.5), 2.0);
        assert_eq!(py_round(3.5), 4.0);
        assert_eq!(py_round(3.4), 3.0);
        assert_eq!(d_step("4"), 4);
        assert_eq!(d_step("7.9"), 7);
        assert_eq!(d_step("100"), 64);
        assert_eq!(d_step("x"), 4);
    }

    #[test]
    fn line_path_shape() {
        let (d, label) = draw_line(&[0.0, 0.5, 1.0]);
        assert!(d.starts_with("M 0.000 144.000 L 322.000 72.000 L 644.000 0.000"));
        assert_eq!(label, "1.0000");
        let (line, fill) = line_paths(&[0.0, 1.0], 1.0, 900.0);
        assert!(line.starts_with("M 0.000 1000.000 C"));
        assert!(fill.ends_with("L 0.000 1000 Z"));
    }
}
