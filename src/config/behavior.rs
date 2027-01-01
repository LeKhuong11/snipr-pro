//! Timings, limits and step sizes.

use std::time::Duration;

/// Time between checks after the initial startup check.
pub const UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

pub const POPUP_VISIBLE_MS: u32 = 6000;
/// Time between looks at how much of a download is done.
pub const PROGRESS_REDRAW_MS: u32 = 100;
/// Frames to finish a swipe.
pub const POPUP_SLIDE_FRAMES: i32 = 8;
/// Frames to leave when the time is up. Slower, as no hand set the card in motion.
pub const POPUP_LEAVE_FRAMES: i32 = 15;

/// How many images the tray menu offers to reopen.
pub const RECENT_LIMIT: usize = 5;
/// How many parts of an image keep the text that was read in them.
pub const READ_TEXTS_LIMIT: usize = 10;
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

/// How long the padding around an image takes to change.
pub const PADDING_TRANSITION: Duration = Duration::from_millis(180);
pub const ANIMATION_FRAME_MS: u32 = 16;
/// How many steps can be undone while typing.
pub const TYPING_UNDO_LIMIT: usize = 100;

/// Time between looks at the area that is being scrolled.
pub const SCROLL_SAMPLE_MS: u32 = 80;
/// How long the views may not fit together before the user is warned.
pub const SCROLL_GAP_GRACE: Duration = Duration::from_millis(240);
pub const WARNING_HALF_PERIOD_MS: u128 = 240;
pub const WARNING_FLASHES: u128 = 3;
pub const STITCH_MAX_HEIGHT: i32 = 8192;
pub const STITCH_MAX_BYTES: usize = 96 * 1024 * 1024;

/// For one run of the text recognition.
pub const READING_TIMEOUT: Duration = Duration::from_secs(30);
/// Large pictures take several. Each may run Tesseract twice at the same time.
pub const SHEETS_AT_ONCE: usize = 3;
/// Of a picture enlarged for reading.
pub const READING_MAX_PIXELS: i64 = 40_000_000;
/// Far more than the text of any picture.
pub const SANDBOX_MAX_OUTPUT: u64 = 32 * 1024 * 1024;
pub const SANDBOX_MAX_MEMORY: usize = 2 * 1024 * 1024 * 1024;

pub const NETWORK_TIMEOUT_MS: i32 = 30_000;
pub const UPDATE_MAX_MANIFEST: usize = 4 * 1024;
pub const UPDATE_MAX_EXE: usize = 32 * 1024 * 1024;

/// Another app may hold the clipboard for a moment.
pub const CLIPBOARD_ATTEMPTS: u32 = 10;
pub const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(20);
