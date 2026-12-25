//! Colors for light and dark mode, matching the approved mockup.

use crate::platform::d2d::Color;
use crate::platform::process;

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
}

const LIGHT: Theme = Theme {
    surface: Color::new(0xFFFFFF, 1.0),
    hover: Color::new(0xECEEF1, 1.0),
    border: Color::new(0xD9DCE1, 1.0),
    text: Color::new(0x1B1F24, 1.0),
    muted: Color::new(0x6A717C, 1.0),
    backdrop: Color::new(0xECEEF1, 1.0),
    accent: Color::new(0x2F6FED, 1.0),
    accent_soft: Color::new(0xE3ECFF, 1.0),
};

const DARK: Theme = Theme {
    surface: Color::new(0x24272D, 1.0),
    hover: Color::new(0x3A3E46, 1.0),
    border: Color::new(0x3A3E46, 1.0),
    text: Color::new(0xECEEF1, 1.0),
    muted: Color::new(0x9AA1AC, 1.0),
    backdrop: Color::new(0x1B1D21, 1.0),
    accent: Color::new(0x5B8FF5, 1.0),
    accent_soft: Color::new(0x2A3A5C, 1.0),
};

/// The theme Windows uses right now.
pub fn current() -> &'static Theme {
    if is_dark() { &DARK } else { &LIGHT }
}

pub fn is_dark() -> bool {
    process::uses_dark_theme()
}
