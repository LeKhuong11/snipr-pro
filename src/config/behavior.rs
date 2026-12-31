//! Timings, limits and step sizes.

use std::time::Duration;

/// Time between checks after the initial startup check.
pub const UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub const POPUP_VISIBLE_MS: u32 = 6000;
/// Longer than the popup of a picture, as there is text to check.
pub const TEXT_CARD_VISIBLE_MS: u32 = 12_000;
/// Time between looks at how much of a download is done.
pub const PROGRESS_REDRAW_MS: u32 = 100;
/// Frames to finish a swipe.
pub const POPUP_SLIDE_FRAMES: i32 = 8;
/// Frames to leave when the time is up. Slower, as no hand set the card in motion.
pub const POPUP_LEAVE_FRAMES: i32 = 15;

/// How many images the tray menu offers to reopen.
pub const RECENT_LIMIT: usize = 5;
/// Long scroll captures would otherwise use hundreds of megabytes.
pub const RECENT_MAX_BYTES: usize = 96 * 1024 * 1024;

/// Movement below this many pixels counts as a click, not a drag.
pub const DRAG_THRESHOLD: i32 = 4;
pub const SCROLL_MIN_HEIGHT_PERCENT: i64 = 50;
pub const SCROLL_RECOMMENDED_HEIGHT_PERCENT: i64 = 70;
/// Shapes smaller than this were a click, not a drag.
pub const MIN_SHAPE_SIZE: i32 = 3;

/// In image pixels.
pub const MOSAIC_BLOCK_SIZE: i32 = 10;

pub const EDITOR_MIN_ZOOM: f32 = 0.1;
pub const EDITOR_MAX_ZOOM: f32 = 8.0;
/// Zoom change for one notch of the mouse wheel.
pub const EDITOR_ZOOM_STEP: f32 = 1.2;
pub const EDITOR_SCROLL_STEP: f32 = 60.0;

/// Size change for one notch of the mouse wheel.
pub const PIN_ZOOM_STEP: f32 = 1.1;
pub const PIN_MAX_ZOOM: f32 = 4.0;
/// The longer side never gets shorter than this many pixels.
pub const PIN_MIN_SIDE: i32 = 64;
pub const PIN_OPACITY_STEP: f32 = 0.1;
/// Any lower and a pin could get lost on the screen.
pub const PIN_MIN_OPACITY: f32 = 0.2;
