#![windows_subsystem = "windows"]

mod annotation;
mod app;
mod config;
mod document;
mod export;
mod geometry;
mod image;
mod platform;
mod recent;
mod redact;
mod selection;
mod settings;
mod temp_files;
mod text_edit;
mod ui;
mod update;
mod view;

use platform::process;

fn main() {
    if let Err(e) = start() {
        process::show_error(
            None,
            &format!("Snipr Pro không chạy được.\n{}", e.message()),
        );
    }
}

fn start() -> platform::Result<()> {
    process::init()?;
    if !process::claim_single_instance()? {
        return platform::window::tell_running_instance();
    }
    // Files left behind by a crash or by apps that still had them open.
    temp_files::clear();
    update::start();
    let result = app::run();
    temp_files::clear();
    result
}
