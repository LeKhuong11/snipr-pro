//! What the user sees. Talks to Windows only through `platform`.

pub mod editor;
mod icons;
pub mod overlay;
pub mod popup;
mod render;
mod theme;
mod toolbar;

/// A size designed for 100% scaling, in pixels of the actual monitor.
fn scaled(size: i32, scale: f32) -> i32 {
    (size as f32 * scale).round() as i32
}
