//! Timings, limits and step sizes.

use std::time::Duration;

/// When to look for a new version. The delay leaves the network alone while
/// Windows is still starting up.
pub const UPDATE_FIRST_CHECK: Duration = Duration::from_secs(60);
pub const UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub const POPUP_VISIBLE_MS: u32 = 6000;
pub const POPUP_SLIDE_FRAMES: i32 = 8;

/// How many images the tray menu offers to reopen.
pub const RECENT_LIMIT: usize = 5;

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
