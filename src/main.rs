#![windows_subsystem = "windows"]

mod app;
mod geometry;
mod image;
mod platform;
mod selection;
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
    app::run()
}
