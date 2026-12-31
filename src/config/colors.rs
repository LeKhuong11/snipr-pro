//! Every color in the app. Plain numbers are `0xRRGGBB`.

use crate::platform::d2d::Color;

pub struct Theme {
    pub surface: Color,
    pub hover: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    /// Behind the image in an editor.
    pub backdrop: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub warning: Color,
}

pub const LIGHT: Theme = Theme {
    surface: Color::new(0xFFFFFF, 1.0),
    hover: Color::new(0xECEEF1, 1.0),
    border: Color::new(0xD9DCE1, 1.0),
    text: Color::new(0x1B1F24, 1.0),
    muted: Color::new(0x6A717C, 1.0),
    backdrop: Color::new(0xECEEF1, 1.0),
    accent: Color::new(0x2F6FED, 1.0),
    accent_soft: Color::new(0xE3ECFF, 1.0),
    warning: Color::new(0x805C00, 1.0),
};

pub const DARK: Theme = Theme {
    surface: Color::new(0x24272D, 1.0),
    hover: Color::new(0x3A3E46, 1.0),
    border: Color::new(0x3A3E46, 1.0),
    text: Color::new(0xECEEF1, 1.0),
    muted: Color::new(0x9AA1AC, 1.0),
    backdrop: Color::new(0x1B1D21, 1.0),
    accent: Color::new(0x5B8FF5, 1.0),
    accent_soft: Color::new(0x2A3A5C, 1.0),
    warning: Color::new(0xFFD166, 1.0),
};

pub const WHITE: Color = Color::new(0xFFFFFF, 1.0);

/// The app's icon and the main button of a card.
pub const BRAND: u32 = 0x2F6FED;
pub const BRAND_HOVER: u32 = 0x245FD3;

/// What the user can draw with.
pub const COLORS: [u32; 7] = [
    0xE53935, 0xFB8C00, 0xFDD835, 0x43A047, 0x1E88E5, 0x212121, 0xFFFFFF,
];
pub const COLOR_NAMES: [&str; 7] = ["Đỏ", "Cam", "Vàng", "Xanh lá", "Xanh dương", "Đen", "Trắng"];
pub const HIGHLIGHT_ALPHA: f32 = 0.4;
/// The number in a counter, on light and on dark colors.
pub const COUNTER_DARK: u32 = 0x212121;
pub const COUNTER_LIGHT: u32 = 0xFFFFFF;
/// Light and dark blocks.
pub const MOSAIC_COLORS: [u32; 2] = [0xE4E7EC, 0xC5CAD3];

pub const POPUP_SHADOW: Color = Color::new(0x000000, 0.05);
pub const THUMBNAIL_BACK: Color = Color::new(0x808080, 0.15);

/// Over the part of the image that cropping removes.
pub const CROP_DIM: Color = Color::new(0x000000, 0.5);
/// Over the part of the image that is not read. Light, as all of it is kept.
pub const READ_DIM: Color = Color::new(0x000000, 0.25);
pub const TEXT_SELECTION_ALPHA: f32 = 0.35;
/// Over the parts of the image whose text was read.
pub const FOUND_TEXT_ALPHA: f32 = 0.17;
/// Keeps the white swatch visible on a white bar and the black one on a dark bar.
pub const SWATCH_EDGE: Color = Color::new(0x808080, 0.6);

pub const OVERLAY_DIM: Color = Color::new(0x000000, 0.45);
pub const OVERLAY_ACCENT: Color = Color::new(0x5B8FF5, 1.0);
pub const OVERLAY_LABEL: Color = Color::new(0x111827, 0.9);

pub const PIN_EDGE: Color = Color::new(0x808080, 0.6);
pub const PIN_CLOSE_BACK: Color = Color::new(0x111827, 0.8);
