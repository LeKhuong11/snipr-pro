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
}

/// The frozen screen on which the user picks an area.
pub mod overlay {
    pub const FONT_SIZE: f32 = 12.0;
    pub const LABEL_PADDING: i32 = 6;
    pub const LABEL_RADIUS: f32 = 4.0;
    pub const OUTLINE_WIDTH: f32 = 2.0;
    pub const HINT_MARGIN: i32 = 60;
}

pub mod pin {
    pub const CLOSE_SIZE: i32 = 20;
    pub const CLOSE_GAP: i32 = 6;
    pub const CLOSE_CROSS: i32 = 4;
}
