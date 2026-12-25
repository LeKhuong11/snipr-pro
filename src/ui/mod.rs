//! What the user sees. Talks to Windows only through `platform`.

pub mod overlay;
pub mod popup;
mod theme;

/// A size designed for 100% scaling, in pixels of the actual monitor.
fn scaled(size: i32, scale: f32) -> i32 {
    (size as f32 * scale).round() as i32
}
