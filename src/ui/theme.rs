//! Chooses between the light and dark colors.

use crate::config::colors::{DARK, LIGHT, Theme};
use crate::platform::process;

/// The theme Windows uses right now.
pub fn current() -> &'static Theme {
    if is_dark() { &DARK } else { &LIGHT }
}

pub fn is_dark() -> bool {
    process::uses_dark_theme()
}
