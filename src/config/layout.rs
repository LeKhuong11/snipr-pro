//! Sizes at 100% scaling, one module per part of the interface.

pub mod popup {
    pub const CARD_WIDTH: i32 = 320;
    pub const CARD_HEIGHT: i32 = 104;
    pub const CARD_RADIUS: f32 = 4.0;
    /// Room around the card for its shadow; also its distance from the screen edge.
    pub const MARGIN: i32 = 12;
    pub const PADDING: i32 = 10;
    pub const THUMBNAIL_WIDTH: i32 = 128;
    pub const BUTTON_WIDTH: i32 = 64;
    pub const BUTTON_HEIGHT: i32 = 28;
    pub const BUTTON_GAP: i32 = 6;
    pub const BUTTON_RADIUS: f32 = 3.0;
    pub const CLOSE_SIZE: i32 = 20;
    pub const CLOSE_CROSS: i32 = 4;
    pub const CROSS_STROKE: f32 = 1.5;
    pub const TICK_STROKE: f32 = 2.0;
    /// How far the shadow is below the card.
    pub const SHADOW_DROP: i32 = 2;
    /// Swiping at least this far to the right dismisses the card.
    pub const DISMISS_DISTANCE: i32 = 80;
    pub const TITLE_FONT: f32 = 14.0;
    pub const SMALL_FONT: f32 = 12.0;
}

/// The card about a new version; the rest is as in `popup`.
pub mod update_card {
    pub const CARD_WIDTH: i32 = 320;
    pub const PADDING: i32 = 14;
    pub const LOGO_SIZE: i32 = 32;
    pub const LOGO_GAP: i32 = 10;
    /// Distance of the cross from the corner of the card.
    pub const CLOSE_INSET: i32 = 10;
    pub const SECTION_GAP: i32 = 12;
    pub const LINE_GAP: i32 = 3;
    pub const BULLET_INDENT: i32 = 14;
    pub const BUTTON_PADDING: i32 = 12;
    pub const BAR_HEIGHT: i32 = 4;
}

/// The text beside the image in an editor; the rest is as in `update_card`.
pub mod text_panel {
    pub const WIDTH: i32 = 360;
    /// Just enough for the buttons.
    pub const NARROWEST: i32 = 290;
    pub const WIDEST: i32 = 1200;
    /// How far off a click on the edge that resizes it may be.
    pub const EDGE_REACH: i32 = 5;
    pub const GRIP_WIDTH: i32 = 4;
    pub const GRIP_HEIGHT: i32 = 36;
    pub const ROW_HEIGHT: i32 = 26;
    pub const TICK_SIZE: i32 = 16;
    pub const TICK_GAP: i32 = 8;
    pub const TEXT_PADDING: i32 = 8;
}

pub mod editor {
    /// Room for everything in the panel with the text.
    pub const MIN_HEIGHT: i32 = 400;
    /// Around the image when it is shown whole.
    pub const MARGIN: i32 = 20;
    /// Roughly the title bar and borders, for choosing the first window size.
    pub const FRAME_WIDTH: i32 = 16;
    pub const FRAME_HEIGHT: i32 = 39;
    pub const HANDLE_SIZE: i32 = 8;
    /// How far off a click on a line or handle may be.
    pub const REACH: i32 = 6;
    pub const HANDLE_STROKE: f32 = 1.5;
    pub const FONT_SIZE: f32 = 13.0;
    pub const TITLE_FONT: f32 = 16.0;
}

/// The bars above and below the image in an editor.
pub mod toolbar {
    pub const TOP_HEIGHT: i32 = 44;
    pub const BOTTOM_HEIGHT: i32 = 40;
    /// Room for every button on the top bar.
    pub const MIN_WIDTH: i32 = 1046;
    pub const PADDING: i32 = 10;
    pub const TOOL: i32 = 34;
    pub const SWATCH: i32 = 26;
    pub const SWATCH_DOT: i32 = 18;
    pub const WIDTH_BUTTON: i32 = 30;
    pub const REDACTION_BUTTON: i32 = 72;
    pub const ACTION_BUTTON: i32 = 72;
    pub const GROUP_GAP: i32 = 16;
    pub const BUTTON_HEIGHT: i32 = 32;
    pub const ACTION_HEIGHT: i32 = 26;
    pub const ICON_SIZE: i32 = 18;
    pub const RADIUS: f32 = 4.0;
    pub const FONT_SIZE: f32 = 12.0;
    pub const LABEL_GAP: i32 = 14;
    /// Between the buttons of a group, and between those at the bottom.
    pub const BUTTON_GAP: i32 = 2;
    pub const ACTION_GAP: i32 = 6;
    /// Around the color that is chosen.
    pub const RING_GAP: i32 = 3;
    pub const RING_STROKE: f32 = 2.0;
    pub const TIP_PADDING: i32 = 6;
}

/// The bar for the background, below the top bar of an editor.
pub mod background_bar {
    pub const HEIGHT: i32 = 46;
    pub const PALETTE_LABEL: i32 = 68;
    pub const PADDING_LABEL: i32 = 42;
    pub const PALETTE_SIZE: i32 = 24;
    pub const PALETTE_BUTTON: i32 = 29;
    pub const PALETTE_RADIUS: f32 = 6.0;
    pub const PALETTE_RING_GAP: i32 = 2;
    pub const PALETTE_RING_STROKE: f32 = 1.5;
    pub const PADDING_BUTTON: i32 = 44;
    /// The box around the buttons for the padding, and the mark on the chosen one.
    pub const SEGMENT_INSET: i32 = 2;
    pub const SEGMENT_RADIUS: f32 = 7.0;
    pub const MARK_INSET: i32 = 3;
    pub const LINE_INSET: i32 = 12;
    pub const CHECK_SIZE: i32 = 13;
    pub const CHECK_INSET: i32 = 5;
    pub const CHECK_RADIUS: f32 = 3.0;
    pub const CHECK_STROKE: f32 = 1.5;
    pub const CHECK_GAP: i32 = 3;
}

/// The background around an image, in image pixels.
pub mod background {
    /// What the user can choose from.
    pub const PADDING: [i32; 3] = [16, 28, 44];
    pub const IMAGE_RADIUS: f32 = 10.0;
    /// Only in an editor: exported images have square corners.
    pub const FRAME_RADIUS: f32 = 12.0;
    pub const SHADOW_SPREAD: i32 = 3;
    pub const SHADOW_DROP: i32 = 5;
}

pub mod annotation {
    /// Stroke widths the user can choose from.
    pub const WIDTHS: [i32; 3] = [2, 4, 7];
    pub const WIDTH_NAMES: [&str; 3] = ["Nét mảnh", "Nét vừa", "Nét dày"];
    pub const FRAME_RADIUS: f32 = 2.0;
    /// Arrow head size, in stroke widths.
    pub const HEAD_LENGTH: f32 = 4.5;
    pub const HEAD_HALF_WIDTH: f32 = 2.2;
    /// Thin arrows still need a visible head.
    pub const HEAD_BASE: f32 = 6.0;
    /// Font size in a counter, in radiuses of its circle.
    pub const COUNTER_FONT: f32 = 1.2;
}

/// The frozen screen on which the user picks an area.
pub mod overlay {
    pub const FONT_SIZE: f32 = 12.0;
    pub const LABEL_PADDING: i32 = 6;
    pub const LABEL_RADIUS: f32 = 4.0;
    pub const OUTLINE_WIDTH: f32 = 2.0;
    pub const HINT_MARGIN: i32 = 60;
}

/// The bar on the frozen screen for choosing what to capture.
pub mod overlay_bar {
    pub const CAPTURE_WIDTH: i32 = 86;
    pub const SCROLL_WIDTH: i32 = 116;
    pub const TEXT_WIDTH: i32 = 100;
    pub const COLOR_WIDTH: i32 = 104;
    pub const CLOSE_WIDTH: i32 = 32;
    pub const BUTTON_HEIGHT: i32 = 34;
    pub const BUTTON_RADIUS: f32 = 7.0;
    pub const BUTTON_STROKE: f32 = 1.5;
    pub const PADDING: i32 = 5;
    pub const RADIUS: f32 = 11.0;
    /// Distance from the top of the screen.
    pub const TOP: i32 = 12;
    pub const FONT_SIZE: f32 = 13.0;
    pub const ICON_SIZE: i32 = 18;
    pub const ICON_GAP: i32 = 6;
}

/// The color under the mouse, next to it.
pub mod color_card {
    /// How far the eyedropper reaches beyond the pixel it points at, and back.
    pub const ICON_BEYOND: i32 = 3;
    pub const ICON_REACH: i32 = 17;
    /// Between the mouse and the card.
    pub const DISTANCE: i32 = 16;
    pub const PADDING: i32 = 8;
    pub const RADIUS: f32 = 8.0;
    pub const SWATCH: i32 = 26;
    pub const SWATCH_RADIUS: f32 = 4.0;
    pub const HEX_FONT: f32 = 14.0;
    pub const RGB_FONT: f32 = 11.0;
}

/// The small window with the buttons during a scroll capture.
pub mod scroll_card {
    pub const WIDTH: i32 = 326;
    pub const HEIGHT: i32 = 77;
    pub const RADIUS: f32 = 9.0;
    pub const EDGE_INSET: i32 = 1;
    pub const EDGE_RADIUS: f32 = 8.0;
    pub const WARNING_STROKE: f32 = 2.0;
    /// Distance from the screen edge and from the captured area.
    pub const DISTANCE: i32 = 8;
    pub const TEXT_LEFT: i32 = 12;
    pub const HINT_TOP: i32 = 10;
    pub const LENGTH_TOP: i32 = 45;
    pub const FONT_SIZE: f32 = 13.0;
    pub const LENGTH_FONT: f32 = 12.0;
    pub const FINISH_WIDTH: i32 = 94;
    pub const CANCEL_WIDTH: i32 = 54;
    pub const BUTTON_HEIGHT: i32 = 28;
    pub const BUTTON_RADIUS: f32 = 5.0;
    pub const BUTTON_GAP: i32 = 7;
    pub const BUTTONS_RIGHT: i32 = 10;
    pub const BUTTONS_BOTTOM: i32 = 9;
    /// Around the captured area.
    pub const OUTLINE_WIDTH: f32 = 3.0;
    /// How far outside the area the mouse wheel still counts.
    pub const WHEEL_REACH: i32 = 32;
}

pub mod pin {
    /// How far off a corner a drag still resizes.
    pub const CORNER_REACH: i32 = 12;
    pub const CROSS_STROKE: f32 = 1.5;
    pub const CLOSE_SIZE: i32 = 20;
    pub const CLOSE_GAP: i32 = 6;
    pub const CLOSE_CROSS: i32 = 4;
}
