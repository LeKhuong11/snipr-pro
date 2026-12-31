//! Draws the editor: the image with its annotations, the bars and the panel.

use super::typing::text_area;
use super::{Action, Picture, State};
use crate::annotation::{Annotation, Shape};
use crate::config::colors::{
    COLORS, CROP_DIM, FOUND_TEXT_ALPHA, FRAME_SHADOW, READ_DIM, TEXT_SELECTION_ALPHA, WHITE,
};
use crate::config::layout::annotation::WIDTHS;
use crate::config::layout::background::{FRAME_RADIUS, SHADOW_DROP, SHADOW_SPREAD};
use crate::config::layout::editor::{FONT_SIZE, HANDLE_SIZE, HANDLE_STROKE, TITLE_FONT};
use crate::config::layout::text_panel::{GRIP_HEIGHT, GRIP_WIDTH};
use crate::document::Background;
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Frame};
use crate::platform::window::WindowRef;
use crate::redact;
use crate::ui::toolbar::Status;
use crate::ui::{render, scaled, theme};

impl State {
    pub(super) fn on_paint(&mut self, window: WindowRef) -> Result<()> {
        match self.paint(window) {
            Ok(Frame::Shown) => {}
            Ok(Frame::DeviceLost) => {
                self.forget_graphics();
                window.redraw();
            }
            Err(e) => {
                // An error on every frame would trap the user in messages.
                self.close(window);
                return Err(e);
            }
        }
        Ok(())
    }

    /// The annotations as they look right now, in the middle of a drag as well.
    pub(super) fn visible_annotations(&self) -> Vec<Annotation> {
        let Some(document) = &self.document else {
            return Vec::new();
        };
        let mut all = document.annotations().to_vec();
        match &self.action {
            Action::Draw { new, .. } => all.push(new.clone()),
            Action::Move { index, changed, .. } | Action::Resize { index, changed, .. } => {
                all[*index] = changed.clone();
            }
            _ => {}
        }
        // The text being changed is drawn separately, together with its cursor.
        if let Some(index) = self.typing.as_ref().and_then(|t| t.index) {
            all.remove(index);
        }
        all
    }

    fn paint(&mut self, window: WindowRef) -> Result<Frame> {
        let canvas = match self.canvas.take() {
            Some(canvas) => canvas,
            None => self.graphics.canvas(window, self.size.0, self.size.1)?,
        };
        let annotations = self.visible_annotations();
        self.load_picture(&canvas)?;
        canvas.begin();
        let drawn = self.draw(&canvas, &annotations);
        let frame = canvas.end();
        self.canvas = Some(canvas);
        drawn.and(frame)
    }

    fn load_picture(&mut self, canvas: &Canvas) -> Result<()> {
        if let (Some(document), None) = (&self.document, &self.picture) {
            self.picture = Some(Picture {
                image: canvas.texture(&document.image)?,
                mosaic: canvas.texture(&redact::mosaic_tile())?,
            });
        }
        Ok(())
    }

    fn draw(&self, canvas: &Canvas, annotations: &[Annotation]) -> Result<()> {
        let theme = theme::current();
        let (width, height) = self.size;
        canvas.place(1.0, 0.0, 0.0);
        canvas.fill(Rect::new(0, 0, width, height), theme.backdrop)?;
        let layout = self.layout();
        let (Some(document), Some(picture)) = (&self.document, &self.picture) else {
            return self.draw_empty(canvas);
        };

        let background = self.background();
        let preview_inset = self.preview_inset();
        canvas.clip(self.picture_area());
        let drawn = (|| {
            self.place(canvas);
            if background.is_some() {
                let mut shadow = document.crop().expand(preview_inset + SHADOW_SPREAD);
                shadow.top += SHADOW_DROP;
                shadow.bottom += SHADOW_DROP;
                let radius = FRAME_RADIUS + SHADOW_SPREAD as f32;
                canvas.fill_rounded(shadow, radius, FRAME_SHADOW)?;
            }
            render::draw_background(
                canvas,
                document.crop(),
                background,
                preview_inset,
                FRAME_RADIUS,
                || {
                    if self.view.zoom < 1.0 {
                        canvas.draw_scaled(&picture.image, document.image.bounds());
                    } else {
                        canvas.draw(&picture.image, document.crop());
                    }
                    for a in annotations {
                        render::preview_redaction(canvas, &picture.mosaic, a)?;
                    }
                    for a in annotations {
                        render::draw(canvas, a)?;
                    }
                    match &self.action {
                        Action::Crop { area, .. } => {
                            dim_around(canvas, document.crop(), *area, CROP_DIM)?;
                        }
                        Action::Read { area, .. } => {
                            dim_around(canvas, document.crop(), *area, READ_DIM)?;
                        }
                        _ => self.draw_found_text(canvas)?,
                    }
                    if background.is_some() {
                        self.draw_typing(canvas)?;
                    }
                    Ok(())
                },
            )?;
            if background.is_none() {
                self.draw_typing(canvas)?;
            }
            canvas.place(1.0, 0.0, 0.0);
            self.draw_read_area(canvas)?;
            self.draw_handles(canvas, annotations)
        })();
        canvas.unclip();
        drawn?;

        let crop = match &self.action {
            Action::Crop { area, .. } => area.intersect(&document.crop()).unwrap_or(*area),
            _ => document.crop(),
        };
        let output = crop.expand(background.map_or(0, Background::inset));
        let zoom = (self.view.zoom * 100.0).round();
        let shown = self.selected_annotation();
        let style = self.shared.settings();
        let status = Status {
            tool: self.tool,
            color: shown
                .and_then(|a| COLORS.iter().position(|c| *c == a.color))
                .unwrap_or(style.color),
            width: shown
                .and_then(|a| {
                    WIDTHS
                        .iter()
                        .position(|w| scaled(*w, self.scale) == a.width)
                })
                .unwrap_or(style.width),
            solid: self.solid(),
            can_undo: document.can_undo(),
            can_redo: document.can_redo(),
            background,
            padding_position: self.padding_position(),
            info: format!("{} × {}   {zoom}%", output.width(), output.height()),
            hovered: self.hovered,
        };
        if let Some((panel, parts)) = self.text.panel.as_ref().zip(self.panel_layout()?) {
            panel.draw(canvas, &self.graphics, &parts, self.text.hovered, theme)?;
            self.draw_grip(canvas, parts.parts.card)?;
        }
        layout.draw(canvas, theme, &status)
    }

    /// Only a help for the eye; it is no part of the finished image.
    fn draw_found_text(&self, canvas: &Canvas) -> Result<()> {
        let Some(panel) = &self.text.panel else {
            return Ok(());
        };
        let accent = theme::current().accent;
        for area in &panel.found {
            canvas.fill(*area, Color::new(accent.rgb, FOUND_TEXT_ALPHA))?;
        }
        Ok(())
    }

    /// Outlines the part of the image that is read. White beside the accent keeps it
    /// visible on dark and light pictures.
    fn draw_read_area(&self, canvas: &Canvas) -> Result<()> {
        let chosen = self.text.chosen.filter(|_| self.text.panel.is_some());
        let area = match &self.action {
            Action::Read { area, .. } => Some(*area),
            _ => chosen,
        };
        let Some(area) = area.map(|area| self.view.rect_to_window(area)) else {
            return Ok(());
        };
        let white = scaled(1, self.scale);
        canvas.outline(area, white as f32, WHITE)?;
        canvas.outline(
            area.expand(white),
            2.0 * self.scale,
            theme::current().accent,
        )
    }

    /// Shows that the edge of the panel can be dragged.
    fn draw_grip(&self, canvas: &Canvas, panel: Rect) -> Result<()> {
        let theme = theme::current();
        let is_used =
            self.text.is_edge_hovered || matches!(self.action, Action::ResizePanel { .. });
        let color = if is_used { theme.accent } else { theme.muted };
        let (width, height) = (
            scaled(GRIP_WIDTH, self.scale),
            scaled(GRIP_HEIGHT, self.scale),
        );
        let (left, top) = (panel.left - width / 2, panel.center().y - height / 2);
        let grip = Rect::new(left, top, left + width, top + height);
        canvas.fill_rounded(grip, width as f32 / 2.0, color)
    }

    fn place(&self, canvas: &Canvas) {
        canvas.place(self.view.zoom, self.view.x, self.view.y);
    }

    fn draw_typing(&self, canvas: &Canvas) -> Result<()> {
        let Some(typing) = &self.typing else {
            return Ok(());
        };
        let accent = theme::current().accent;
        let Point { x, y } = typing.at;
        let text = self.typed_text(typing)?;
        // One window pixel, however far the image is zoomed.
        let thin = 1.0 / self.view.zoom;
        let gap = self.reach() / 2;
        canvas.outline(text_area(typing.at, &text).expand(gap), thin, accent)?;
        let selected = typing.edit.selected_utf16();
        if !selected.is_empty() {
            for area in text.selection(selected) {
                let back = Color::new(accent.rgb, TEXT_SELECTION_ALPHA);
                canvas.fill(area.offset(x, y), back)?;
            }
        }
        canvas.draw_text(&text, typing.at, Color::new(typing.color, 1.0))?;
        let cursor = text.cursor(typing.edit.cursor_utf16()).offset(x, y);
        canvas.outline(cursor, thin, accent)
    }

    fn draw_handles(&self, canvas: &Canvas, annotations: &[Annotation]) -> Result<()> {
        let Some(a) = self.selected.and_then(|i| annotations.get(i)) else {
            return Ok(());
        };
        let accent = theme::current().accent;
        if !matches!(a.shape, Shape::Arrow(..) | Shape::Line(..)) {
            let area = self.view.rect_to_window(a.bounds());
            canvas.outline(area, self.scale, accent)?;
        }
        for handle in a.handles() {
            let at = self.view.to_window(handle);
            let area = Rect::spanning(at, at).expand(scaled(HANDLE_SIZE, self.scale) / 2);
            canvas.fill_ellipse(area, WHITE)?;
            canvas.stroke_ellipse(area, HANDLE_STROKE * self.scale, accent)?;
        }
        Ok(())
    }

    fn draw_empty(&self, canvas: &Canvas) -> Result<()> {
        let theme = theme::current();
        let (width, height) = self.size;
        let title = canvas.text("Dán ảnh bằng Ctrl+V", TITLE_FONT * self.scale)?;
        let more = canvas.text("hoặc kéo một file ảnh vào đây", FONT_SIZE * self.scale)?;
        let mut y = (height - title.height - more.height) / 2;
        for (text, color) in [(title, theme.text), (more, theme.muted)] {
            let x = (width - text.width) / 2;
            canvas.draw_text(&text, Point { x, y }, color)?;
            y += text.height;
        }
        Ok(())
    }
}

/// Darkens everything but `keep`.
fn dim_around(canvas: &Canvas, whole: Rect, keep: Rect, dim: Color) -> Result<()> {
    let Some(keep) = keep.intersect(&whole) else {
        return canvas.fill(whole, dim);
    };
    for part in [
        Rect::new(whole.left, whole.top, whole.right, keep.top),
        Rect::new(whole.left, keep.bottom, whole.right, whole.bottom),
        Rect::new(whole.left, keep.top, keep.left, keep.bottom),
        Rect::new(keep.right, keep.top, whole.right, keep.bottom),
    ] {
        canvas.fill(part, dim)?;
    }
    Ok(())
}
