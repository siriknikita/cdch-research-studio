//! CDCH Research Studio executable.
//!
//! ```text
//! cdch-research-studio [IMAGE_A] [IMAGE_B]
//! cdch-research-studio --self-test [DIR]          headless end-to-end check, no window
//! cdch-research-studio --screenshot DIR [--size WxH] [--scale F] [--dark] [IMAGE_A IMAGE_B]
//! cdch-research-studio --version
//! ```

#![forbid(unsafe_code)]
// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use cdch_research_studio::dialogs::NativeDialogs;
use cdch_research_studio::{AppState, AppWindow, Controller, ControllerOptions, ExecMode};
use slint::ComponentHandle;

mod screenshot;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!(
                "cdch-research-studio {} (Ferris {}, {})",
                studio_core::provenance::APP_VERSION,
                ferris_cdch::VERSION,
                studio_core::provenance::FERRIS_SOURCE
            );
            ExitCode::SUCCESS
        }
        Some("--self-test") => {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("cdch-studio-selftest"));
            match cdch_research_studio::selftest::run(&dir) {
                Ok(report) => {
                    println!("{report}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("self-test failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("--screenshot") => match screenshot::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("screenshot run failed: {e}");
                ExitCode::FAILURE
            }
        },
        Some("--help") | Some("-h") => {
            println!(
                "Usage: cdch-research-studio [IMAGE_A] [IMAGE_B] | --self-test [DIR] | --version"
            );
            ExitCode::SUCCESS
        }
        _ => run_gui(args.into_iter().map(PathBuf::from).collect()),
    }
}

fn run_gui(paths: Vec<PathBuf>) -> ExitCode {
    let ui = match AppWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            eprintln!("could not create the window: {e}");
            return ExitCode::FAILURE;
        }
    };
    let controller = Controller::new(
        &ui,
        ControllerOptions {
            exec: ExecMode::Threaded,
            dialogs: Box::new(NativeDialogs),
            config_dir: studio_core::settings::config_dir(),
        },
    );
    controller.open_paths(&paths);
    // Apply the saved interface scale once the window exists.
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(0), move || {
        if let Some(ui) = weak.upgrade() {
            ui.global::<AppState>().invoke_apply_scale();
        }
    });
    let result = ui.run();
    drop(controller);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("event loop error: {e}");
            ExitCode::FAILURE
        }
    }
}
