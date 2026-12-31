//! What the user sees. Talks to Windows only through `platform`.

mod card;
pub mod editor;
mod icons;
pub mod overlay;
pub mod pin;
pub mod popup;
mod render;
pub mod scroll_capture;
pub mod shared;
pub mod text_card;
mod theme;
mod toolbar;
pub mod update_card;

/// A size designed for 100% scaling, in pixels of the actual monitor.
fn scaled(size: i32, scale: f32) -> i32 {
    (size as f32 * scale).round() as i32
}
