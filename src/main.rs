#![windows_subsystem = "windows"]

mod annotation;
mod app;
mod config;
mod document;
mod export;
mod geometry;
mod image;
// Nothing in the app reads text yet.
#[allow(dead_code)]
mod ocr;
mod platform;
mod recent;
mod redact;
mod selection;
mod settings;
mod stitch;
mod temp_files;
mod text_edit;
mod ui;
mod update;
mod view;

use platform::process;

/// Tells the new version that it was just installed from within the app.
const UPDATED_ARGUMENT: &str = "--updated";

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
    let Some(instance) = process::SingleInstance::claim()? else {
        return platform::window::tell_running_instance();
    };
    // Files left behind by a crash or by apps that still had them open.
    temp_files::clear();
    let is_updated = std::env::args_os().any(|argument| argument == UPDATED_ARGUMENT);
    let result = app::run(is_updated);
    temp_files::clear();
    if result? == app::End::Restart {
        // Otherwise the new process would find this one still running.
        drop(instance);
        std::process::Command::new(std::env::current_exe()?)
            .arg(UPDATED_ARGUMENT)
            .spawn()?;
    }
    Ok(())
}
