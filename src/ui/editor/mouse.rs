//! What the mouse does to the image: drawing, moving, resizing and cropping.

use super::typing::text_area;
use super::{Action, State, Typing};
use crate::annotation::{self, Annotation, Shape};
use crate::config::behavior::EDITOR_SCROLL_STEP;
use crate::config::layout::editor::REACH;
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::window::{self, Cursor, WindowRef};
use crate::text_edit::TextEdit;
use crate::ui::toolbar::Tool;

impl State {
    pub(super) fn wheel(&mut self, at: Point, dx: f32, dy: f32) -> Result<()> {
        if self.panel_area().is_some_and(|area| area.contains(at)) {
            let by = -(dy * EDITOR_SCROLL_STEP * self.scale) as i32;
            return self.in_text_box(|panel, graphics, text_box, scale| {
                panel.scroll_by(graphics, text_box, scale, by)
            });
        }
        if window::ctrl_is_down() {
            self.view.zoom_at(at, dy);
            self.is_fitted = false;
        } else {
            let step = EDITOR_SCROLL_STEP * self.scale;
            let (dx, dy) = if window::shift_is_down() {
                (dx + dy, 0.0)
            } else {
                (dx, dy)
            };
            self.view.scroll(dx * step, dy * step);
        }
        if let Some(document) = &self.document {
            self.view.keep_in(self.framed_crop(document), self.room());
        }
        Ok(())
    }

    /// `REACH` in image pixels.
    pub(super) fn reach(&self) -> i32 {
        (REACH as f32 * self.scale / self.view.zoom).ceil() as i32
    }

    pub(super) fn press(&mut self, window: WindowRef, p: Point) -> Result<()> {
        self.action = Action::None;
        let layout = self.layout();
        if let Some(button) = layout.hit(p) {
            if self.document.is_some() {
                return self.push(window, button);
            }
            return Ok(());
        }
        if let Some(edge) = self.panel_edge().filter(|edge| edge.contains(p)) {
            self.action = Action::ResizePanel {
                grab: p.x - edge.center().x,
                width: self.shared.settings().text_width,
            };
            return Ok(());
        }
        if self.panel_area().is_some_and(|area| area.contains(p)) {
            return self.press_panel(window, p);
        }
        if !layout.middle.contains(p) {
            return Ok(());
        }
        if let Some(panel) = &mut self.text.panel {
            panel.is_typing = false;
        }
        let at = self.view.to_image(p);
        if let Some(typing) = &self.typing {
            let area = text_area(typing.at, &self.typed_text(typing)?);
            if !area.expand(self.reach()).contains(at) {
                return self.finish_typing();
            }
            self.action = Action::SelectText;
            return self.put_text_cursor(at, window::shift_is_down());
        }
        self.start_action(at)
    }

    fn start_action(&mut self, at: Point) -> Result<()> {
        let Some(document) = &self.document else {
            return Ok(());
        };
        let (color, width) = (self.color(), self.width());
        let is_inside = document.crop().contains(at);
        let hit = document.hit(at, self.reach());
        let dot = Rect::spanning(at, at);
        let shape = match self.tool {
            Tool::Select => {
                self.grab(at, hit);
                return Ok(());
            }
            Tool::Text => {
                let is_text = |i: &usize| {
                    self.annotation(*i)
                        .is_some_and(|a| matches!(a.shape, Shape::Text(..)))
                };
                if let Some(index) = hit.filter(is_text) {
                    self.retype(index);
                } else if is_inside {
                    // The click lands in the middle of the first line.
                    let line = self.graphics.text("", annotation::font_size(width))?;
                    self.start_typing(Typing {
                        edit: TextEdit::new(""),
                        at: Point {
                            x: at.x,
                            y: at.y - line.height / 2,
                        },
                        color,
                        width,
                        index: None,
                    });
                }
                return Ok(());
            }
            Tool::Counter => {
                if is_inside {
                    let new = Annotation {
                        shape: Shape::Counter(at, document.next_number()),
                        color,
                        width,
                    };
                    self.edit(|all| all.push(new));
                }
                return Ok(());
            }
            Tool::Crop => {
                self.action = Action::Crop {
                    start: at,
                    area: dot,
                };
                return Ok(());
            }
            Tool::Read => {
                self.action = Action::Read {
                    start: at,
                    area: dot,
                };
                return Ok(());
            }
            Tool::Arrow => Shape::Arrow(at, at),
            Tool::Line => Shape::Line(at, at),
            Tool::Pen => Shape::Pen(vec![at]),
            Tool::Rect => Shape::Rect(dot),
            Tool::Ellipse => Shape::Ellipse(dot),
            Tool::Highlight => Shape::Highlight(dot),
            Tool::Redact => Shape::Redact(dot, self.new_redaction()),
        };
        self.action = Action::Draw {
            start: at,
            new: Annotation {
                shape,
                color,
                width,
            },
        };
        Ok(())
    }

    /// Takes hold of a handle of the selected annotation, or of whatever is hit.
    pub(super) fn grab(&mut self, at: Point, hit: Option<usize>) {
        let reach = self.reach();
        if let Some((index, a)) = self.selected.zip(self.selected_annotation()) {
            let handle = a
                .handles()
                .iter()
                .position(|h| Rect::spanning(*h, *h).expand(reach).contains(at));
            if let Some(handle) = handle {
                self.action = Action::Resize {
                    index,
                    handle,
                    changed: a.clone(),
                };
                return;
            }
        }
        self.selected = hit;
        if let Some((index, a)) = hit.zip(self.selected_annotation()) {
            self.action = Action::Move {
                index,
                start: at,
                changed: a.clone(),
            };
        }
    }

    pub(super) fn double_click(&mut self, window: WindowRef, p: Point) -> Result<()> {
        self.press(window, p)?;
        if let (Tool::Select, Action::Move { index, .. }) = (self.tool, &self.action) {
            let index = *index;
            self.action = Action::None;
            self.retype(index);
        }
        Ok(())
    }

    pub(super) fn mouse_move(&mut self, window: WindowRef, p: Point) -> Result<()> {
        if !self.mouse_inside {
            self.mouse_inside = true;
            window.watch_mouse_leave();
        }
        if let Action::ResizePanel { .. } = self.action {
            window::set_cursor(Cursor::ResizeWe);
            return self.resize_panel(p.x);
        }
        let layout = self.layout();
        self.text.is_edge_hovered = self.panel_edge().is_some_and(|edge| edge.contains(p));
        self.hovered = layout.hit(p).filter(|_| self.document.is_some());
        let panel = self.panel_layout()?;
        let part = panel.as_ref().and_then(|panel| panel.parts.hit(p));
        self.text.hovered = part.map(|(area, _)| *area);
        let text_box = panel.and_then(|panel| panel.text_box);
        let is_idle = matches!(self.action, Action::None);
        window::set_cursor(if is_idle && self.text.is_edge_hovered {
            Cursor::ResizeWe
        } else if text_box.is_some_and(|area| area.contains(p)) {
            Cursor::Text
        } else if !self.picture_area().contains(p) || self.document.is_none() {
            Cursor::Arrow
        } else {
            match self.tool {
                Tool::Select => Cursor::Arrow,
                Tool::Text => Cursor::Text,
                Tool::Pen => Cursor::Pen,
                _ => Cursor::Cross,
            }
        });

        let to = self.view.to_image(p);
        let shift = window::shift_is_down();
        let Some(document) = &self.document else {
            return Ok(());
        };
        match &mut self.action {
            Action::None => {}
            Action::Draw { start, new } => drag_shape(&mut new.shape, *start, to, shift),
            Action::Move {
                index,
                start,
                changed,
            } => {
                let original = &document.annotations()[*index];
                *changed = original.moved(to.x - start.x, to.y - start.y);
            }
            Action::Resize {
                index,
                handle,
                changed,
            } => *changed = document.annotations()[*index].resized(*handle, to, shift),
            Action::Crop { start, area } => *area = annotation::drag_box(*start, to, shift),
            // Not a shape, so there is no use for a square.
            Action::Read { start, area } => *area = Rect::spanning(*start, to),
            Action::SelectText => return self.put_text_cursor(to, true),
            Action::SelectReadText => return self.put_read_cursor(p, true),
            Action::ResizePanel { .. } => {}
        }
        Ok(())
    }

    pub(super) fn release(&mut self) {
        match std::mem::replace(&mut self.action, Action::None) {
            Action::None | Action::SelectText | Action::SelectReadText => {}
            Action::ResizePanel { width, .. } => {
                self.shared.change_settings(|s| s.text_width = width);
            }
            Action::Read { area, .. } => {
                if let Some(document) = &self.document
                    && annotation::is_dragged(area)
                    && let Some(chosen) = area.intersect(&document.crop())
                {
                    self.text.chosen = Some(chosen);
                }
            }
            Action::Draw { new, .. } => {
                if new.is_big_enough() {
                    self.edit(|all| all.push(new));
                }
            }
            Action::Move { index, changed, .. } | Action::Resize { index, changed, .. } => {
                self.edit(|all| all[index] = changed);
            }
            Action::Crop { area, .. } => {
                if let Some(document) = &mut self.document
                    && annotation::is_dragged(area)
                    && let Some(crop) = area.intersect(&document.crop())
                {
                    document.edit(|edits| edits.crop = crop);
                    self.is_fitted = true;
                    self.place_image();
                }
            }
        }
    }
}

/// Continues drawing a new shape while the mouse moves.
fn drag_shape(shape: &mut Shape, start: Point, to: Point, constrain: bool) {
    match shape {
        Shape::Arrow(_, end) | Shape::Line(_, end) => {
            *end = if constrain {
                annotation::snap_to_45_degrees(start, to)
            } else {
                to
            };
        }
        Shape::Pen(points) => {
            if points.last() != Some(&to) {
                points.push(to);
            }
        }
        Shape::Rect(area)
        | Shape::Ellipse(area)
        | Shape::Highlight(area)
        | Shape::Redact(area, _) => *area = annotation::drag_box(start, to, constrain),
        Shape::Text(..) | Shape::Counter(..) => {}
    }
}
