//! Where the parts of a card sit, and how they are drawn.

use super::{draw_back, draw_button, draw_close, draw_logo, draw_tick};
use crate::config::colors::{BRAND, Theme};
use crate::config::layout::popup::{
    BUTTON_GAP, BUTTON_HEIGHT, BUTTON_RADIUS, CLOSE_SIZE, MARGIN, SMALL_FONT, TITLE_FONT,
};
use crate::config::layout::update_card::{
    BAR_HEIGHT, BUTTON_PADDING, CLOSE_INSET, PADDING, SECTION_GAP,
};
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Graphics, Text};
use crate::ui::scaled;

pub struct Button {
    pub text: String,
    pub area: Rect,
    is_main: bool,
    is_enabled: bool,
}

/// A button that has no place yet. `C` is what a click on the card can mean.
pub struct NewButton<C> {
    text: String,
    choice: Option<C>,
    is_main: bool,
}

impl<C> NewButton<C> {
    pub fn main(text: impl Into<String>, choice: C) -> Self {
        Self {
            text: text.into(),
            choice: Some(choice),
            is_main: true,
        }
    }

    pub fn plain(text: impl Into<String>, choice: C) -> Self {
        Self {
            is_main: false,
            ..Self::main(text, choice)
        }
    }

    pub fn disabled(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            choice: None,
            is_main: false,
        }
    }
}

/// Everything on a card, in window pixels.
pub struct Layout<C> {
    pub scale: f32,
    pub window: Rect,
    pub card: Rect,
    pub close: Rect,
    pub logo: Option<Rect>,
    pub texts: Vec<(Text, Point, Color)>,
    /// The percentage and the bar below it.
    pub progress: Option<(Point, Rect)>,
    /// Boxes with or without a tick.
    pub ticks: Vec<(Rect, bool)>,
    pub buttons: Vec<Button>,
    /// Everything that can be clicked. The cross comes last.
    pub actions: Vec<(Rect, C)>,
}

impl<C> Layout<C> {
    pub fn hit(&self, p: Point) -> Option<&(Rect, C)> {
        self.actions.iter().find(|(area, _)| area.contains(p))
    }

    pub fn draw(
        &self,
        canvas: &Canvas,
        percent: u32,
        hovered: Option<Rect>,
        theme: &Theme,
    ) -> Result<()> {
        draw_back(canvas, self.card, self.scale, theme)?;
        self.draw_parts(canvas, percent, hovered, theme)
    }

    /// Everything but the back.
    pub fn draw_parts(
        &self,
        canvas: &Canvas,
        percent: u32,
        hovered: Option<Rect>,
        theme: &Theme,
    ) -> Result<()> {
        let scale = self.scale;
        if let Some(area) = self.logo {
            draw_logo(canvas, area)?;
        }
        for (area, is_ticked) in &self.ticks {
            draw_tick(canvas, *area, *is_ticked, scale, theme)?;
        }
        for (text, at, color) in &self.texts {
            canvas.draw_text(text, *at, *color)?;
        }
        if let Some((at, bar)) = self.progress {
            let text = canvas.text(&format!("{percent}%"), SMALL_FONT * scale)?;
            canvas.draw_text(&text, at, theme.muted)?;
            canvas.fill(bar, theme.hover)?;
            let done = bar.left + bar.width() * percent as i32 / 100;
            canvas.fill(
                Rect::new(bar.left, bar.top, done, bar.bottom),
                Color::new(BRAND, 1.0),
            )?;
        }
        for button in &self.buttons {
            self.draw_button(canvas, button, hovered == Some(button.area), theme)?;
        }
        draw_close(
            canvas,
            self.close,
            hovered == Some(self.close),
            scale,
            theme,
        )
    }

    fn draw_button(
        &self,
        canvas: &Canvas,
        button: &Button,
        is_hovered: bool,
        theme: &Theme,
    ) -> Result<()> {
        let (area, scale) = (button.area, self.scale);
        if button.is_enabled {
            let look = (button.is_main, is_hovered);
            return draw_button(canvas, area, &button.text, look, scale, theme);
        }
        canvas.fill_rounded(area, BUTTON_RADIUS * scale, theme.hover)?;
        let text = canvas.text(&button.text, SMALL_FONT * scale)?;
        let at = Point {
            x: (area.left + area.right - text.width) / 2,
            y: (area.top + area.bottom - text.height) / 2,
        };
        canvas.draw_text(&text, at, theme.muted)
    }
}

/// Fills a card from top to bottom.
pub struct Builder<'a, C> {
    graphics: &'a Graphics,
    pub theme: &'a Theme,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    /// Where the last part ends.
    pub y: i32,
    /// Its window and card get their height at the end.
    pub layout: Layout<C>,
}

impl<'a, C> Builder<'a, C> {
    /// `width` is the width of the card at 100% scaling.
    pub fn new(graphics: &'a Graphics, width: i32, scale: f32, theme: &'a Theme) -> Self {
        let px = |size| scaled(size, scale);
        let card = Rect::new(px(MARGIN), px(MARGIN), px(MARGIN + width), px(MARGIN));
        Self::inside(graphics, card, scale, theme)
    }

    /// Starts at the top of `card`, which is in window pixels.
    pub fn inside(graphics: &'a Graphics, card: Rect, scale: f32, theme: &'a Theme) -> Self {
        let px = |size| scaled(size, scale);
        let top = card.top + px(PADDING);
        let close_right = card.right - px(CLOSE_INSET);
        let close_top = card.top + px(CLOSE_INSET);
        let close = Rect::new(
            close_right - px(CLOSE_SIZE),
            close_top,
            close_right,
            close_top + px(CLOSE_SIZE),
        );
        Self {
            graphics,
            theme,
            left: card.left + px(PADDING),
            top,
            right: card.right - px(PADDING),
            y: top,
            layout: Layout {
                scale,
                window: Rect::default(),
                card,
                close,
                logo: None,
                texts: Vec::new(),
                progress: None,
                ticks: Vec::new(),
                buttons: Vec::new(),
                actions: Vec::new(),
            },
        }
    }

    pub fn px(&self, size: i32) -> i32 {
        scaled(size, self.layout.scale)
    }

    pub fn title(&self, text: &str) -> Result<Text> {
        self.graphics.text(text, TITLE_FONT * self.layout.scale)
    }

    pub fn small_text(&self, text: &str) -> Result<Text> {
        self.graphics.text(text, SMALL_FONT * self.layout.scale)
    }

    pub fn put(&mut self, text: Text, at: Point, color: Color) {
        self.layout.texts.push((text, at, color));
    }

    /// Adds text up to the right edge, `gap` pixels below the last part. Returns
    /// where it starts.
    pub fn paragraph(&mut self, text: &str, x: i32, gap: i32, color: Color) -> Result<i32> {
        let size = SMALL_FONT * self.layout.scale;
        let text = self.graphics.wrapped_text(text, size, self.right - x)?;
        let at = Point { x, y: self.y + gap };
        self.y = at.y + text.height;
        self.put(text, at, color);
        Ok(at.y)
    }

    /// Adds the bar of a download, with the percentage at `text_at`.
    pub fn progress(&mut self, text_at: Point, gap: i32) {
        let top = self.y + gap;
        self.y = top + self.px(BAR_HEIGHT);
        let bar = Rect::new(self.left, top, self.right, self.y);
        self.layout.progress = Some((text_at, bar));
    }

    /// Adds a row of buttons, from right to left.
    pub fn buttons(&mut self, buttons: Vec<NewButton<C>>) -> Result<()> {
        if buttons.is_empty() {
            return Ok(());
        }
        let top = self.y + self.px(SECTION_GAP);
        self.y = top + self.px(BUTTON_HEIGHT);
        let mut right = self.right;
        for button in buttons {
            let width = self.small_text(&button.text)?.width + 2 * self.px(BUTTON_PADDING);
            let area = Rect::new(right - width, top, right, self.y);
            right = area.left - self.px(BUTTON_GAP);
            self.layout.buttons.push(Button {
                text: button.text,
                area,
                is_main: button.is_main,
                is_enabled: button.choice.is_some(),
            });
            let action = button.choice.map(|choice| (area, choice));
            self.layout.actions.extend(action);
        }
        Ok(())
    }

    /// `close` is what a click on the cross means.
    pub fn finish(self, close: C) -> Layout<C> {
        let (margin, padding) = (self.px(MARGIN), self.px(PADDING));
        let mut layout = self.layout;
        layout.actions.push((layout.close, close));
        let content_bottom = self.y.max(layout.close.bottom) + padding;
        layout.card.bottom = layout.card.bottom.max(content_bottom);
        layout.window = Rect::new(
            0,
            0,
            layout.card.right + margin,
            layout.card.bottom + margin,
        );
        layout
    }
}
