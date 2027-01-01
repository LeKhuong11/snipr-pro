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
/// Brightness, up to 255, of the colors that get the light number.
pub const COUNTER_LIGHT_UP_TO: u32 = 160;
/// Light and dark blocks.
pub const MOSAIC_COLORS: [u32; 2] = [0xE4E7EC, 0xC5CAD3];

/// Behind the image, with where each color sits between the corners.
pub const BACKGROUNDS: [(&str, &[(f32, u32)]); 7] = [
    (
        "Sương xanh",
        &[(0.0, 0xDCE8FC), (0.5, 0xC4D7F7), (1.0, 0xE0ECFF)],
    ),
    ("Oải hương", &[(0.0, 0xE9DEFA), (1.0, 0xD5E4FB)]),
    ("Bạc hà", &[(0.0, 0xD8F3DC), (1.0, 0xCDEAE8)]),
    (
        "Hồng phấn",
        &[(0.0, 0xFDE2E4), (0.55, 0xFAD2E1), (1.0, 0xEBE4F5)],
    ),
    ("Hoàng hôn nhẹ", &[(0.0, 0xFFECD2), (1.0, 0xFCB69F)]),
    ("Cát ấm", &[(0.0, 0xF5F0EA), (1.0, 0xE3D5CA)]),
    ("Xám tối giản", &[(0.0, 0x334155), (1.0, 0x1E293B)]),
];
/// Around a background in an editor.
pub const FRAME_SHADOW: Color = Color::new(0x000000, 0.12);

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

pub const OVERLAY_MUTED: Color = Color::new(0xC4D0E2, 1.0);
pub const OVERLAY_BORDER: Color = Color::new(0x94A8C5, 0.6);
pub const OVERLAY_CHOSEN: Color = Color::new(0x254575, 1.0);
pub const OVERLAY_HOVER: Color = Color::new(0x354153, 1.0);
/// Keeps the eyedropper visible on a light screen.
pub const EYEDROPPER_SHADOW: Color = Color::new(0x000000, 1.0);
pub const PICKED_COLOR_EDGE: Color = Color::new(0xFFFFFF, 0.35);

pub const PIN_EDGE: Color = Color::new(0x808080, 0.6);
pub const PIN_CLOSE_BACK: Color = Color::new(0x111827, 0.8);
