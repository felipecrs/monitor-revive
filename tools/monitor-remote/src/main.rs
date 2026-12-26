//! `monitor-remote <remote.conf>`: a window that works a monitor's on-screen menu over DDC/CI and
//! logs every press, on screen and in `remote.log` next to the conf file.

mod config;
#[cfg(any(target_os = "linux", test))]
mod ddcci;
#[cfg(target_os = "linux")]
mod linux;
mod remote;
mod ui;
#[cfg(windows)]
mod windows;

use crate::config::Config;
use crate::remote::{Remote, Timing, Worker};
use eframe::egui;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::{env, fs, process::ExitCode, thread};

#[cfg(target_os = "linux")]
use linux as ddc;
#[cfg(windows)]
use windows as ddc;

fn run(conf: &Path) -> Result<(), String> {
    let text = fs::read_to_string(conf).map_err(|e| format!("{}: {e}", conf.display()))?;
    let config = Config::parse(&text)?;
    let log_path = conf.with_file_name("remote.log");
    let log = fs::File::options()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| format!("{}: {e}", log_path.display()))?;

    let (queue, waiting) = channel();
    let remote = Arc::new(Remote::new(config, Box::new(log), queue));
    let shared = remote.clone();
    let shown = log_path.display().to_string();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Monitor remote",
        options,
        Box::new(move |cc| {
            let app = ui::App::new(&cc.egui_ctx, shared.clone(), shown);
            let ctx = cc.egui_ctx.clone();
            let model = shared.config.model.clone();
            let remote = shared.clone();
            // the monitor handle stays on the worker's thread
            thread::spawn(move || {
                Worker::new(
                    remote,
                    Box::new(move || ddc::open(&model)),
                    Timing::default(),
                    Box::new(move || ctx.request_repaint()),
                )
                .run(waiting);
            });
            // once per monitor start, before anything else
            shared.press("Unlock", shared.config.unlock);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())?;
    remote.close();
    Ok(())
}

fn main() -> ExitCode {
    let Some(conf) = env::args_os().nth(1) else {
        eprintln!("usage: monitor-remote <remote.conf>");
        return ExitCode::FAILURE;
    };
    match run(Path::new(&conf)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
