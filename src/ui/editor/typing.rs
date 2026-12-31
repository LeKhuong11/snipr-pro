//! Typing text annotations.

use super::{State, Typing};
use crate::annotation::{self, Annotation, Shape};
use crate::geometry::{Point, Rect};
use crate::platform::d2d::Text;
use crate::platform::window::{self, Key, WindowRef};
use crate::platform::{Result, clipboard};
use crate::text_edit::TextEdit;
use crate::ui::render;
use crate::ui::text_panel::TextPanel;

impl State {
    pub(super) fn typed(&mut self, unit: u16) -> Result<()> {
        if let Some(typing) = &mut self.typing {
            typing.edit.typed(unit);
        } else if self.types_in_panel()
            && let Some(panel) = &mut self.text.panel
        {
            panel.edit.typed(unit);
            return self.in_text_box(TextPanel::show_cursor);
        }
        Ok(())
    }

    pub(super) fn start_typing(&mut self, typing: Typing) {
        self.selected = None;
        self.typing = Some(typing);
    }

    /// Changes the text annotation number `index`, if it is one.
    pub(super) fn retype(&mut self, index: usize) {
        if let Some(a) = self.annotation(index)
            && let Shape::Text(area, text) = &a.shape
        {
            let typing = Typing {
                edit: TextEdit::new(text),
                at: render::corner(*area),
                color: a.color,
                width: a.width,
                index: Some(index),
            };
            self.start_typing(typing);
        }
    }

    pub(super) fn finish_typing(&mut self) -> Result<()> {
        let Some(typing) = self.typing.take() else {
            return Ok(());
        };
        let text = typing.edit.text();
        let size = self.typed_text(&typing)?;
        let new = (!text.trim().is_empty()).then(|| Annotation {
            shape: Shape::Text(text_area(typing.at, &size), text),
            color: typing.color,
            width: typing.width,
        });
        self.edit(|all| match (typing.index, new) {
            (Some(index), Some(new)) => all[index] = new,
            (Some(index), None) => {
                all.remove(index);
            }
            (None, Some(new)) => all.push(new),
            (None, None) => {}
        });
        Ok(())
    }

    pub(super) fn typed_text(&self, typing: &Typing) -> Result<Text> {
        let size = annotation::font_size(typing.width);
        self.graphics.text(&typing.edit.text(), size)
    }

    pub(super) fn put_text_cursor(&mut self, at: Point, select: bool) -> Result<()> {
        if let Some(typing) = &self.typing {
            let offset = self.typed_text(typing)?.offset_at(Point {
                x: at.x - typing.at.x,
                y: at.y - typing.at.y,
            });
            if let Some(typing) = &mut self.typing {
                typing.edit.go_to_utf16(offset, select);
            }
        }
        Ok(())
    }

    /// Moves the text cursor one line up or down.
    pub(super) fn change_line(&mut self, down: bool, select: bool) -> Result<()> {
        let Some(typing) = &self.typing else {
            return Ok(());
        };
        let cursor = self
            .typed_text(typing)?
            .cursor(typing.edit.cursor_utf16())
            .offset(typing.at.x, typing.at.y);
        let step = if down {
            cursor.height()
        } else {
            -cursor.height()
        };
        let target = Point {
            x: cursor.left,
            y: cursor.center().y + step,
        };
        self.put_text_cursor(target, select)
    }

    pub(super) fn key_while_typing(&mut self, window: WindowRef, key: Key) -> Result<()> {
        let select = window::shift_is_down();
        let ctrl = window::ctrl_is_down();
        match key {
            Key::Escape => return self.finish_typing(),
            Key::Char('S') if ctrl => return self.save(window),
            Key::Up => return self.change_line(false, select),
            Key::Down => return self.change_line(true, select),
            _ => {}
        }
        if let Some(typing) = &mut self.typing {
            edit_with_key(&mut typing.edit, window, key)?;
        }
        Ok(())
    }
}

/// Returns whether it put text on the clipboard.
pub(super) fn edit_with_key(edit: &mut TextEdit, window: WindowRef, key: Key) -> Result<bool> {
    let select = window::shift_is_down();
    let ctrl = window::ctrl_is_down();
    match key {
        Key::Left => edit.left(select),
        Key::Right => edit.right(select),
        Key::Home => edit.line_start(select),
        Key::End => edit.line_end(select),
        Key::Delete => edit.delete(),
        Key::Char('A') if ctrl => edit.select_all(),
        Key::Char('Z') if ctrl && select => edit.redo(),
        Key::Char('Z') if ctrl => edit.undo(),
        Key::Char('Y') if ctrl => edit.redo(),
        Key::Char('C' | 'X') if ctrl => {
            let text = edit.selected_text();
            if !text.is_empty() {
                clipboard::write_text(window, &text)?;
                if key == Key::Char('X') {
                    edit.insert("");
                }
                return Ok(true);
            }
        }
        Key::Char('V') if ctrl => {
            if let Some(text) = clipboard::read_text(window)? {
                edit.insert(&text);
            }
        }
        _ => {}
    }
    Ok(false)
}

pub(super) fn text_area(at: Point, text: &Text) -> Rect {
    Rect::new(at.x, at.y, at.x + text.width, at.y + text.height)
}
