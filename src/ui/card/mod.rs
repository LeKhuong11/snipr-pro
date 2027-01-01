//! What the cards in the bottom-right corner have in common.

pub mod layout;
pub mod window;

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
        let layer = card.expand(spread).offset(0, px(SHADOW_DROP));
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
    canvas.line(at(-r, -r), at(r, r), CROSS_STROKE * scale, theme.muted)?;
    canvas.line(at(-r, r), at(r, -r), CROSS_STROKE * scale, theme.muted)
}

pub fn draw_tick(
    canvas: &Canvas,
    area: Rect,
    is_ticked: bool,
    scale: f32,
    theme: &Theme,
) -> Result<()> {
    let radius = BUTTON_RADIUS * scale;
    if !is_ticked {
        canvas.fill_rounded(area, radius, theme.muted)?;
        return canvas.fill_rounded(area.expand(-1), radius - 1.0, theme.surface);
    }
    canvas.fill_rounded(area, radius, Color::new(BRAND, 1.0))?;
    let at = |x: f32, y: f32| {
        let size = area.width() as f32;
        (area.left as f32 + x * size, area.top as f32 + y * size)
    };
    let mark = [at(0.22, 0.52), at(0.42, 0.72), at(0.78, 0.3)];
    canvas.stroke_path(&mark, TICK_STROKE * scale, WHITE)
}

/// The same picture as `assets/icon.ico`, on a grid of 32 units.
pub fn draw_logo(canvas: &Canvas, area: Rect) -> Result<()> {
    const GRID: f32 = 32.0;
    let unit = area.width() as f32 / GRID;
    canvas.fill_rounded(area, 7.0 * unit, Color::new(BRAND, 1.0))?;
    let at = |v: i32| (v as f32 * unit).round() as i32;
    let far = |v: i32| area.width() - at(v);
    let fill = |x0, y0, x1, y1| {
        let part = Rect::new(x0, y0, x1, y1).offset(area.left, area.top);
        canvas.fill(part, WHITE)
    };
    let (outer, inner, end) = (7, 10, 14);
    for (top, bottom) in [(at(outer), at(inner)), (far(inner), far(outer))] {
        fill(at(outer), top, at(end), bottom)?;
        fill(far(end), top, far(outer), bottom)?;
    }
    for (left, right) in [(at(outer), at(inner)), (far(inner), far(outer))] {
        fill(left, at(outer), right, at(end))?;
        fill(left, far(end), right, far(outer))?;
    }
    Ok(())
}

/// Shadow layers get fainter towards the outside.
fn fade(spread: i32, reach: i32) -> Color {
    let strength = 1.0 - spread as f32 / reach as f32;
    Color::new(POPUP_SHADOW.rgb, POPUP_SHADOW.alpha * strength)
}
