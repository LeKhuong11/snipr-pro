//! The look shared by the cards in the bottom-right corner.

use super::scaled;
use crate::config::colors::{BRAND, BRAND_HOVER, POPUP_SHADOW, Theme, WHITE};
use crate::config::layout::popup::*;
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color};
use crate::platform::desktop::Monitor;

/// Where a window of this size goes on the screen.
pub fn corner(window: Rect, monitor: &Monitor) -> Rect {
    window.offset(
        monitor.work_area.right - window.right,
        monitor.work_area.bottom - window.bottom,
    )
}

pub fn draw_back(canvas: &Canvas, card: Rect, scale: f32, theme: &Theme) -> Result<()> {
    let px = |size| scaled(size, scale);
    // Stacked faint layers look like one soft shadow.
    for spread in 1..px(MARGIN) {
        let layer = card.expand(spread).offset(0, px(2));
        canvas.fill_rounded(
            layer,
            CARD_RADIUS * scale + spread as f32,
            fade(spread, px(MARGIN)),
        )?;
    }
    canvas.fill_rounded(card.expand(1), CARD_RADIUS * scale + 1.0, theme.border)?;
    canvas.fill_rounded(card, CARD_RADIUS * scale, theme.surface)
}

/// The main button of a card is filled with the app's color.
pub fn draw_button(
    canvas: &Canvas,
    area: Rect,
    text: &str,
    (is_main, is_hovered): (bool, bool),
    scale: f32,
    theme: &Theme,
) -> Result<()> {
    let radius = BUTTON_RADIUS * scale;
    let (edge, back, front) = match (is_main, is_hovered) {
        (true, false) => (BRAND, Color::new(BRAND, 1.0), WHITE),
        (true, true) => (BRAND_HOVER, Color::new(BRAND_HOVER, 1.0), WHITE),
        (false, false) => (theme.border.rgb, theme.surface, theme.text),
        (false, true) => (theme.border.rgb, theme.hover, theme.text),
    };
    canvas.fill_rounded(area, radius, Color::new(edge, 1.0))?;
    canvas.fill_rounded(area.expand(-1), radius - 1.0, back)?;
    let text = canvas.text(text, SMALL_FONT * scale)?;
    let at = Point {
        x: (area.left + area.right - text.width) / 2,
        y: (area.top + area.bottom - text.height) / 2,
    };
    canvas.draw_text(&text, at, front)
}

pub fn draw_close(
    canvas: &Canvas,
    area: Rect,
    is_hovered: bool,
    scale: f32,
    theme: &Theme,
) -> Result<()> {
    if is_hovered {
        canvas.fill_rounded(area, BUTTON_RADIUS * scale, theme.hover)?;
    }
    let Point { x, y } = area.center();
    let r = scaled(CLOSE_CROSS, scale);
    let at = |dx: i32, dy: i32| Point {
        x: x + dx,
        y: y + dy,
    };
    canvas.line(at(-r, -r), at(r, r), 1.5 * scale, theme.muted)?;
    canvas.line(at(-r, r), at(r, -r), 1.5 * scale, theme.muted)
}

/// Shadow layers get fainter towards the outside.
fn fade(spread: i32, reach: i32) -> Color {
    let strength = 1.0 - spread as f32 / reach as f32;
    Color::new(POPUP_SHADOW.rgb, POPUP_SHADOW.alpha * strength)
}
