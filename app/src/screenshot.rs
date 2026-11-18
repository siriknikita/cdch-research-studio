//! `--screenshot DIR`: start the real interface, load the given images, run every
//! analysis, and save a PNG of each screen. Used for visual verification and for the
//! documentation; requires a display.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use cdch_research_studio::dialogs::ScriptedDialogs;
use cdch_research_studio::{
    AppState, AppWindow, CompareState, Controller, ControllerOptions, DiffState, ExecMode,
    SingleState, Theme,
};
use slint::ComponentHandle;

struct Opts {
    dir: PathBuf,
    size: Option<(f32, f32)>,
    scale: f32,
    dark: bool,
    presentation: bool,
    images: Vec<PathBuf>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut it = args.iter();
    let dir = PathBuf::from(it.next().ok_or("--screenshot needs an output directory")?);
    let mut o = Opts {
        dir,
        size: None,
        scale: 1.0,
        dark: false,
        presentation: false,
        images: vec![],
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--size" => {
                let v = it.next().ok_or("--size needs WxH")?;
                let (w, h) = v.split_once('x').ok_or("--size needs WxH")?;
                o.size = Some((
                    w.parse().map_err(|_| "bad width")?,
                    h.parse().map_err(|_| "bad height")?,
                ));
            }
            "--scale" => {
                o.scale = it
                    .next()
                    .ok_or("--scale needs a factor")?
                    .parse()
                    .map_err(|_| "bad scale")?
            }
            "--dark" => o.dark = true,
            "--presentation" => o.presentation = true,
            other => o.images.push(PathBuf::from(other)),
        }
    }
    Ok(o)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = parse(args)?;
    std::fs::create_dir_all(&o.dir).map_err(|e| e.to_string())?;
    let ui = AppWindow::new().map_err(|e| e.to_string())?;
    let controller = Controller::new(
        &ui,
        ControllerOptions {
            exec: ExecMode::Threaded,
            dialogs: Box::new(Rc::new(ScriptedDialogs::default())),
            config_dir: None,
        },
    );
    if let Some((w, h)) = o.size {
        ui.window().set_size(slint::LogicalSize::new(w, h));
    }
    ui.global::<Theme>().set_dark(o.dark);
    ui.global::<AppState>().set_ui_scale(o.scale);
    ui.global::<AppState>().set_presentation(o.presentation);
    controller.open_paths(&o.images);

    let step = Rc::new(Cell::new(0usize));
    let started = Instant::now();
    let result: Rc<Cell<Option<String>>> = Rc::new(Cell::new(None));
    let timer = slint::Timer::default();
    let (weak, dir, n_images) = (ui.as_weak(), o.dir.clone(), o.images.len());
    let result2 = result.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(400),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let busy = ui.global::<SingleState>().get_busy()
                || ui.global::<DiffState>().get_busy()
                || ui.global::<CompareState>().get_busy();
            if busy && started.elapsed() < Duration::from_secs(60) {
                return;
            }
            let names = ["single", "difference", "comparison", "settings"];
            let s = step.get();
            // Tick 0 starts the analyses; tick 1 shows screen 0; tick k (2..=5) captures
            // screen k-2, which was selected one tick earlier and is therefore drawn, and
            // then selects the next screen.
            if s == 0 {
                ui.global::<AppState>().invoke_apply_scale();
                if n_images >= 2 {
                    ui.global::<CompareState>().invoke_compute();
                }
            } else if s == 1 {
                ui.global::<AppState>().set_screen(0);
            }
            if (2..=5).contains(&s) {
                let index = s - 2;
                match ui.window().take_snapshot() {
                    Ok(buf) => {
                        let path = dir.join(format!("{}_{}.png", index + 1, names[index]));
                        if let Err(e) = image::save_buffer(
                            &path,
                            buf.as_bytes(),
                            buf.width(),
                            buf.height(),
                            image::ExtendedColorType::Rgba8,
                        ) {
                            result2.set(Some(format!("save {}: {e}", path.display())));
                        } else {
                            println!("saved {}", path.display());
                        }
                    }
                    Err(e) => result2.set(Some(format!("snapshot failed: {e}"))),
                }
                if index < 3 {
                    ui.global::<AppState>().set_screen(index as i32 + 1);
                }
            }
            if s >= 5 {
                let _ = slint::quit_event_loop();
            }
            step.set(s + 1);
        },
    );
    ui.run().map_err(|e| e.to_string())?;
    drop(timer);
    drop(controller);
    match result.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
