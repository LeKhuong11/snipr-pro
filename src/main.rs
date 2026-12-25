#![windows_subsystem = "windows"]

mod app;
mod export;
mod geometry;
mod image;
mod platform;
mod selection;
mod temp_files;
mod ui;

use platform::process;

fn main() {
    if let Err(e) = start() {
        process::show_error(&format!("Snipr Pro không chạy được.\n{}", e.message()));
    }
}

fn start() -> platform::Result<()> {
    process::init()?;
    if !process::claim_single_instance()? {
        return platform::window::tell_running_instance();
    }
    // Files left behind by a crash or by apps that still had them open.
    temp_files::clear();
    let result = app::run();
    temp_files::clear();
    result
}
