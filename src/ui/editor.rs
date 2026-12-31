//! The window for annotating an image.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::shared::{Request, Shared};
use super::toolbar::{Button, Layout, Status, Tool};
use super::{render, scaled, theme};
use crate::annotation::{self, Annotation, Redaction, Shape};
use crate::config::behavior::EDITOR_SCROLL_STEP;
use crate::config::colors::{COLORS, CROP_DIM, TEXT_SELECTION_ALPHA, WHITE};
use crate::config::layout::annotation::WIDTHS;
use crate::config::layout::editor::*;
use crate::config::layout::toolbar::{BOTTOM_HEIGHT, MIN_WIDTH, TOP_HEIGHT};
use crate::document::{Background, Document, Edits};
use crate::export;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Text, Texture};
use crate::platform::desktop::Monitor;
use crate::platform::window::{self, Cursor, Event, Key, Kind, Window, WindowRef};
use crate::platform::{Result, clipboard, decode, process};
use crate::redact;
use crate::text_edit::TextEdit;
use crate::view::View;

const PADDING_TRANSITION: Duration = Duration::from_millis(180);
const ANIMATION_FRAME_MS: u32 = 16;

pub struct Editor {
    _window: Window,
    closed: Rc<Cell<bool>>,
    unexported: Rc<Cell<bool>>,
}

impl Editor {
    /// Without a document, the window waits for one to be pasted or dropped.
    pub fn open(
        graphics: Rc<Graphics>,
        shared: Rc<Shared>,
        document: Option<Document>,
        monitor: &Monitor,
    ) -> Result<Self> {
        let area = first_area(document.as_ref().map(Document::crop), monitor);
        let closed = Rc::new(Cell::new(false));
        let unexported = Rc::new(Cell::new(false));
        let mut state = State {
            graphics,
            shared,
            closed: closed.clone(),
            unexported: unexported.clone(),
            document: None,
            copied: None,
            size: (0, 0),
            scale: 1.0,
            view: View {
                zoom: 1.0,
                x: 0.0,
                y: 0.0,
            },
            is_fitted: true,
            canvas: None,
            picture: None,
            last_background: Background::default(),
            padding_motion: None,
            tool: Tool::Select,
            selected: None,
            action: Action::None,
            typing: None,
            hovered: None,
            mouse_inside: false,
        };
        if let Some(document) = document {
            state.show(document);
        }
        let window = Window::new(Kind::Editor, area, move |window, event| {
            state.on(window, event);
        })?;
        window.set_min_size(MIN_WIDTH, MIN_HEIGHT);
        window.handle().use_dark_title_bar(theme::is_dark());
        window.handle().show_and_focus();
        Ok(Self {
            _window: window,
            closed,
            unexported,
        })
    }

    pub fn has_unexported_edits(&self) -> bool {
        self.unexported.get()
    }

    pub fn is_closed(&self) -> bool {
        self.closed.get()
    }
}

/// Large enough for the image at full size if the monitor allows it.
fn first_area(image: Option<Rect>, monitor: &Monitor) -> Rect {
    let px = |size| scaled(size, monitor.scale);
    let (width, height) = image.map_or((0, 0), |i| (i.width(), i.height()));
    let bars = TOP_HEIGHT + BOTTOM_HEIGHT;
    let wanted = Rect::new(
        0,
        0,
        (width + px(MARGIN * 2)).max(px(MIN_WIDTH)) + px(FRAME_WIDTH),
        (height + px(MARGIN * 2 + bars)).max(px(MIN_HEIGHT)) + px(FRAME_HEIGHT),
    );
    let room = monitor.work_area;
    let (width, height) = (
        wanted.width().min(room.width()),
        wanted.height().min(room.height()),
    );
    let left = room.left + (room.width() - width) / 2;
    let top = room.top + (room.height() - height) / 2;
    Rect::new(left, top, left + width, top + height)
}

/// What the mouse is doing while its button is down. Nothing is written to the
/// document before the button is released.
enum Action {
    None,
    Draw {
        start: Point,
        new: Annotation,
    },
    Move {
        index: usize,
        start: Point,
        changed: Annotation,
    },
    Resize {
        index: usize,
        handle: usize,
        changed: Annotation,
    },
    Crop {
        start: Point,
        area: Rect,
    },
    SelectText,
}

/// A text annotation being typed.
struct Typing {
    edit: TextEdit,
    at: Point,
    color: u32,
    width: i32,
    /// The annotation being changed, or `None` for a new one.
    index: Option<usize>,
}

/// What the canvas needs to show the document.
struct Picture {
    image: Texture,
    mosaic: Texture,
}

struct State {
    graphics: Rc<Graphics>,
    shared: Rc<Shared>,
    closed: Rc<Cell<bool>>,
    unexported: Rc<Cell<bool>>,
    document: Option<Document>,
    /// The edits that were last copied; at first the untouched image.
    copied: Option<Edits>,
    size: (i32, i32),
    scale: f32,
    view: View,
    /// The image follows the window size until the user zooms.
    is_fitted: bool,
    canvas: Option<Canvas>,
    picture: Option<Picture>,
    last_background: Background,
    padding_motion: Option<(f32, Instant)>,
    tool: Tool,
    selected: Option<usize>,
    action: Action,
    typing: Option<Typing>,
    hovered: Option<Button>,
    mouse_inside: bool,
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        self.follow_window(window);
        let hovered = self.hovered;
        let handled = match event {
            Event::Paint => self.on_paint(window),
            Event::Resized => Ok(()),
            Event::Timer => {
                if self
                    .padding_motion
                    .is_none_or(|(_, start)| start.elapsed() >= PADDING_TRANSITION)
                {
                    self.padding_motion = None;
                    window.stop_timer();
                }
                self.place_image();
                Ok(())
            }
            Event::MouseMove(p) => self.mouse_move(window, p),
            Event::MouseLeave => {
                self.mouse_inside = false;
                self.hovered = None;
                Ok(())
            }
            Event::LeftDown(p) => self.press(window, p),
            Event::DoubleClick(p) => self.double_click(window, p),
            Event::LeftUp(_) => {
                self.release();
                Ok(())
            }
            Event::Wheel { at, dx, dy } => {
                self.wheel(at, dx, dy);
                Ok(())
            }
            Event::KeyDown(key) if self.typing.is_some() => self.key_while_typing(window, key),
            Event::KeyDown(key) => self.key(window, key),
            Event::Typed(unit) => {
                if let Some(typing) = &mut self.typing {
                    typing.edit.typed(unit);
                }
                Ok(())
            }
            Event::Dropped(files) => files.finish().map_or(Ok(()), |path| {
                let image = std::fs::read(path)
                    .map_err(Into::into)
                    .and_then(|bytes| decode::decode(&bytes));
                self.receive("Không mở được file này.", window, image);
                Ok(())
            }),
            Event::Deactivated => self.copy_changes(window).map(drop),
            Event::Close => self.copy_and_close(window),
            _ => return,
        };
        if let Err(e) = handled {
            process::show_error(Some(window), &format!("Có lỗi.\n{}", e.message()));
        }
        let document = self.document.as_ref();
        self.unexported
            .set(document.is_some_and(Document::has_unexported_edits));
        let is_idle_move = matches!(event, Event::MouseMove(_))
            && matches!(self.action, Action::None)
            && self.hovered == hovered;
        if event != Event::Paint && !is_idle_move {
            window.redraw();
        }
    }

    /// Adapts to a new window size or display scaling.
    fn follow_window(&mut self, window: WindowRef) {
        let (size, scale) = (window.inner_size(), window.scale());
        let is_minimized = size.0 == 0 || size.1 == 0;
        if is_minimized || (size, scale) == (self.size, self.scale) {
            return;
        }
        (self.size, self.scale) = (size, scale);
        if let Some(canvas) = &self.canvas
            && canvas.resize(size.0, size.1).is_err()
        {
            self.forget_graphics();
        }
        self.place_image();
    }

    fn forget_graphics(&mut self) {
        self.canvas = None;
        self.picture = None;
    }

    fn close(&mut self, window: WindowRef) {
        window.stop_timer();
        window.hide();
        self.closed.set(true);
        match self.document.take() {
            Some(document) => self.shared.request(Request::Keep(document)),
            None => self.shared.notify(),
        }
    }

    fn layout(&self) -> Layout {
        let (width, height) = self.size;
        Layout::new(
            width,
            height,
            self.scale,
            self.solid().is_some(),
            self.document.is_some(),
        )
    }

    fn background(&self) -> Option<Background> {
        self.document.as_ref()?.edits().background
    }

    fn framed_crop(&self, document: &Document) -> Rect {
        document.crop().expand(self.preview_inset())
    }

    fn padding_position(&self) -> Option<f32> {
        let target = self.background()?.padding as f32;
        Some(self.padding_motion.map_or(target, |(from, start)| {
            let t = (start.elapsed().as_secs_f32() / PADDING_TRANSITION.as_secs_f32()).min(1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            from + (target - from) * eased
        }))
    }

    fn preview_inset(&self) -> i32 {
        self.padding_position().map_or(0, |position| {
            let left = Background::PADDING[position.floor() as usize] as f32;
            let right = Background::PADDING[position.ceil() as usize] as f32;
            (left + (right - left) * position.fract()).round() as i32
        })
    }

    /// Where the image may be shown.
    fn room(&self) -> Rect {
        let margin = scaled(MARGIN, self.scale);
        let Rect {
            left,
            top,
            right,
            bottom,
        } = self.layout().middle.expand(-margin);
        Rect::new(left, top, right.max(left + 1), bottom.max(top + 1))
    }

    fn place_image(&mut self) {
        let room = self.room();
        if let Some(document) = &self.document {
            let area = self.framed_crop(document);
            if self.is_fitted {
                self.view = View::fit(area, room);
            } else {
                self.view.keep_in(area, room);
            }
        }
    }

    fn wheel(&mut self, at: Point, dx: f32, dy: f32) {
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
    }

    // Changing the document

    fn edit(&mut self, change: impl FnOnce(&mut Vec<Annotation>)) {
        if let Some(document) = &mut self.document {
            document.edit(|edits| change(&mut edits.annotations));
        }
    }

    fn annotation(&self, index: usize) -> Option<&Annotation> {
        self.document.as_ref()?.annotations().get(index)
    }

    fn selected_annotation(&self) -> Option<&Annotation> {
        self.annotation(self.selected?)
    }

    fn undo_or_redo(&mut self, step: fn(&mut Document)) {
        if let Some(document) = &mut self.document {
            let crop = document.crop();
            let background = document.edits().background;
            step(document);
            self.selected = None;
            // A drag refers to its annotation by index, which may be gone now.
            self.action = Action::None;
            if document.crop() != crop {
                self.is_fitted = true;
            }
            if document.crop() != crop || document.edits().background != background {
                self.padding_motion = None;
                self.place_image();
            }
        }
    }

    fn color(&self) -> u32 {
        COLORS[self.shared.settings().color]
    }

    fn width(&self) -> i32 {
        scaled(WIDTHS[self.shared.settings().width], self.scale)
    }

    fn set_color(&mut self, index: usize) {
        self.shared.change_settings(|s| s.color = index);
        let color = COLORS[index];
        if let Some(typing) = &mut self.typing {
            typing.color = color;
        }
        if let Some(selected) = self.selected {
            self.edit(|all| {
                let a = &mut all[selected];
                // A mosaic always has the same colors.
                if !matches!(a.shape, Shape::Redact(_, Redaction::Mosaic)) {
                    a.color = color;
                }
            });
        }
    }

    fn set_width(&mut self, index: usize) -> Result<()> {
        self.shared.change_settings(|s| s.width = index);
        let width = self.width();
        if let Some(typing) = &mut self.typing {
            typing.width = width;
        }
        let Some((index, a)) = self.selected.zip(self.selected_annotation()) else {
            return Ok(());
        };
        let mut changed = a.clone();
        changed.width = width;
        match &mut changed.shape {
            // Filled areas have no stroke.
            Shape::Highlight(_) | Shape::Redact(..) => return Ok(()),
            Shape::Text(area, text) => {
                let size = self.graphics.text(text, annotation::font_size(width))?;
                *area = text_area(render::corner(*area), &size);
            }
            _ => {}
        }
        self.edit(|all| all[index] = changed);
        Ok(())
    }

    /// Whether redactions are solid, when that choice matters right now.
    fn solid(&self) -> Option<bool> {
        match self.selected_annotation().map(|a| &a.shape) {
            Some(Shape::Redact(_, how)) => Some(*how == Redaction::Solid),
            _ => (self.tool == Tool::Redact).then_some(self.shared.settings().solid),
        }
    }

    fn set_solid(&mut self, solid: bool) {
        self.shared.change_settings(|s| s.solid = solid);
        let how = self.new_redaction();
        if self.solid() == Some(solid) {
            return;
        }
        if let Some(selected) = self.selected {
            self.edit(|all| {
                if let Shape::Redact(_, old) = &mut all[selected].shape {
                    *old = how;
                }
            });
        }
    }

    fn new_redaction(&self) -> Redaction {
        if self.shared.settings().solid {
            Redaction::Solid
        } else {
            Redaction::Mosaic
        }
    }

    fn delete_selected(&mut self) {
        if let Some(index) = self.selected.take() {
            // The deleted annotation may be the one being dragged.
            self.action = Action::None;
            self.edit(|all| {
                all.remove(index);
            });
        }
    }

    fn choose_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.selected = None;
    }

    // Text

    fn start_typing(&mut self, typing: Typing) {
        self.selected = None;
        self.typing = Some(typing);
    }

    /// Changes the text annotation number `index`, if it is one.
    fn retype(&mut self, index: usize) {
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

    fn finish_typing(&mut self) -> Result<()> {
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

    fn typed_text(&self, typing: &Typing) -> Result<Text> {
        let size = annotation::font_size(typing.width);
        self.graphics.text(&typing.edit.text(), size)
    }

    fn put_text_cursor(&mut self, at: Point, select: bool) -> Result<()> {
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
    fn change_line(&mut self, down: bool, select: bool) -> Result<()> {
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

    fn key_while_typing(&mut self, window: WindowRef, key: Key) -> Result<()> {
        let select = window::shift_is_down();
        let ctrl = window::ctrl_is_down();
        match key {
            Key::Escape => return self.finish_typing(),
            Key::Char('S') if ctrl => return self.save(window),
            Key::Up => return self.change_line(false, select),
            Key::Down => return self.change_line(true, select),
            _ => {}
        }
        let Some(Typing { edit, .. }) = &mut self.typing else {
            return Ok(());
        };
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
                }
            }
            Key::Char('V') if ctrl => {
                if let Some(text) = clipboard::read_text(window)? {
                    edit.insert(&text);
                }
            }
            _ => {}
        }
        Ok(())
    }

    // Keyboard and buttons

    fn key(&mut self, window: WindowRef, key: Key) -> Result<()> {
        if window::ctrl_is_down() {
            match key {
                Key::Char('C') => return self.copy(window),
                Key::Char('S') => return self.save(window),
                Key::Char('V') => self.paste(window),
                Key::Char('Z') if window::shift_is_down() => self.undo_or_redo(Document::redo),
                Key::Char('Z') => self.undo_or_redo(Document::undo),
                Key::Char('Y') => self.undo_or_redo(Document::redo),
                _ => {}
            }
            return Ok(());
        }
        match key {
            Key::Escape if !matches!(self.action, Action::None) => self.action = Action::None,
            Key::Escape => return self.copy_and_close(window),
            Key::Enter => return self.copy(window),
            Key::Delete => self.delete_selected(),
            Key::Char(c) if self.document.is_some() => {
                if let Some(tool) = Tool::from_key(c) {
                    self.choose_tool(tool);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn push(&mut self, window: WindowRef, button: Button) -> Result<()> {
        // Colors and widths also apply to the text being typed.
        if !matches!(button, Button::Color(_) | Button::Width(_)) {
            self.finish_typing()?;
        }
        match button {
            Button::Tool(tool) => self.choose_tool(tool),
            Button::Color(i) => self.set_color(i),
            Button::Width(i) => return self.set_width(i),
            Button::Undo => self.undo_or_redo(Document::undo),
            Button::Redo => self.undo_or_redo(Document::redo),
            Button::Mosaic => self.set_solid(false),
            Button::Solid => self.set_solid(true),
            Button::Pin => return self.pin(window),
            Button::Save => return self.save(window),
            Button::Background | Button::Palette(_) | Button::Padding(_) | Button::Round => {
                self.change_background(window, button);
            }
        }
        Ok(())
    }

    fn change_background(&mut self, window: WindowRef, button: Button) {
        let position = self.padding_position();
        let Some(document) = &mut self.document else {
            return;
        };
        let current = document.edits().background;
        let mut background = current.unwrap_or(self.last_background);
        let next = match button {
            Button::Background if current.is_some() => None,
            Button::Background => Some(background),
            Button::Palette(i) => {
                background.palette = i;
                Some(background)
            }
            Button::Padding(i) => {
                background.padding = i;
                Some(background)
            }
            Button::Round => {
                background.rounded = current.is_none() || !background.rounded;
                Some(background)
            }
            _ => return,
        };
        self.last_background = background;
        document.edit(|edits| edits.background = next);
        if let (Button::Padding(i), Some(from)) = (button, position)
            && current != next
            && (from - i as f32).abs() > f32::EPSILON
        {
            self.padding_motion = Some((from, Instant::now()));
            window.start_timer(ANIMATION_FRAME_MS);
        } else if next.is_none() {
            self.padding_motion = None;
            window.stop_timer();
        }
        self.place_image();
    }

    fn show(&mut self, document: Document) {
        self.padding_motion = None;
        self.last_background = document.edits().background.unwrap_or_default();
        self.copied = Some(document.edits().clone());
        self.document = Some(document);
        self.is_fitted = true;
    }

    /// Copies the finished image and closes; on failure the window stays open.
    fn copy(&mut self, window: WindowRef) -> Result<()> {
        self.finish_typing()?;
        if self.document.is_some() {
            drop(self.write_to_clipboard(window)?);
            self.close(window);
        }
        Ok(())
    }

    /// Lets the user paste right after editing. Without new edits the clipboard is
    /// left alone, because it may hold something else by now.
    fn copy_changes(&mut self, window: WindowRef) -> Result<Option<Image>> {
        self.finish_typing()?;
        if self.document.as_ref().map(Document::edits) == self.copied.as_ref() {
            return Ok(None);
        }
        self.write_to_clipboard(window)
    }

    fn copy_and_close(&mut self, window: WindowRef) -> Result<()> {
        drop(self.copy_changes(window)?);
        self.close(window);
        Ok(())
    }

    fn write_to_clipboard(&mut self, window: WindowRef) -> Result<Option<Image>> {
        let Some(document) = &self.document else {
            return Ok(None);
        };
        // Also when copying fails: the user is told once, and can still close.
        self.copied = Some(document.edits().clone());
        let image = render::flatten(&self.graphics, document)?;
        clipboard::write_edited(window, &image)?;
        self.mark_exported();
        Ok(Some(image))
    }

    fn mark_exported(&mut self) {
        if let Some(document) = &mut self.document {
            document.mark_exported();
        }
    }

    /// Pins the finished image where this window is, and closes the window.
    fn pin(&mut self, window: WindowRef) -> Result<()> {
        let copied = self.copy_changes(window)?;
        if let Some(document) = &self.document {
            // A changed document already has a flattened image from the clipboard write.
            let image = Rc::new(match copied {
                Some(image) => image,
                None => render::flatten(&self.graphics, document)?,
            });
            let center = window.area().center();
            self.shared.request(Request::Pin(image, center));
            self.close(window);
        }
        Ok(())
    }

    fn save(&mut self, window: WindowRef) -> Result<()> {
        self.finish_typing()?;
        if let Some(document) = &self.document {
            let image = render::flatten(&self.graphics, document)?;
            if export::save_as(Some(window), &image)? {
                self.mark_exported();
            }
        }
        Ok(())
    }

    fn paste(&mut self, window: WindowRef) {
        match clipboard::read_image(window).transpose() {
            Some(image) => self.receive("Không đọc được ảnh trong clipboard.", window, image),
            None => process::show_error(Some(window), "Clipboard không có ảnh."),
        }
    }

    /// Shows a new image here if the window is still empty, else in a new window.
    fn receive(&mut self, failure: &str, window: WindowRef, image: Result<Image>) {
        match image {
            Ok(image) => {
                let document = Document::new(Rc::new(image), process::clock_time());
                if self.document.is_none() {
                    self.show(document);
                    self.place_image();
                } else {
                    self.shared.request(Request::Edit(document));
                }
            }
            Err(e) => {
                process::show_error(Some(window), &format!("{failure}\n{}", e.message()));
            }
        }
    }

    // Mouse

    /// `REACH` in image pixels.
    fn reach(&self) -> i32 {
        (REACH as f32 * self.scale / self.view.zoom).ceil() as i32
    }

    fn press(&mut self, window: WindowRef, p: Point) -> Result<()> {
        self.action = Action::None;
        let layout = self.layout();
        if let Some(button) = layout.hit(p) {
            if self.document.is_some() {
                return self.push(window, button);
            }
            return Ok(());
        }
        if !layout.middle.contains(p) {
            return Ok(());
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
    fn grab(&mut self, at: Point, hit: Option<usize>) {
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

    fn double_click(&mut self, window: WindowRef, p: Point) -> Result<()> {
        self.press(window, p)?;
        if let (Tool::Select, Action::Move { index, .. }) = (self.tool, &self.action) {
            let index = *index;
            self.action = Action::None;
            self.retype(index);
        }
        Ok(())
    }

    fn mouse_move(&mut self, window: WindowRef, p: Point) -> Result<()> {
        if !self.mouse_inside {
            self.mouse_inside = true;
            window.watch_mouse_leave();
        }
        let layout = self.layout();
        self.hovered = layout.hit(p).filter(|_| self.document.is_some());
        window::set_cursor(if !layout.middle.contains(p) || self.document.is_none() {
            Cursor::Arrow
        } else {
            match self.tool {
                Tool::Select => Cursor::Arrow,
                Tool::Text => Cursor::Text,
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
            Action::SelectText => return self.put_text_cursor(to, true),
        }
        Ok(())
    }

    fn release(&mut self) {
        match std::mem::replace(&mut self.action, Action::None) {
            Action::None | Action::SelectText => {}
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

    // Painting

    fn on_paint(&mut self, window: WindowRef) -> Result<()> {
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
    fn visible_annotations(&self) -> Vec<Annotation> {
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
        canvas.clip(layout.middle);
        let drawn = (|| {
            self.place(canvas);
            const FRAME_RADIUS: f32 = 12.0;
            if background.is_some() {
                let mut shadow = document.crop().expand(preview_inset + 3);
                shadow.top += 5;
                shadow.bottom += 5;
                canvas.fill_rounded(shadow, FRAME_RADIUS + 3.0, Color::new(0x000000, 0.12))?;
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
                    if let Action::Crop { area, .. } = &self.action {
                        dim_around(canvas, document.crop(), *area)?;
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
        layout.draw(canvas, theme, &status)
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
            canvas.stroke_ellipse(area, 1.5 * self.scale, accent)?;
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

fn text_area(at: Point, text: &Text) -> Rect {
    Rect::new(at.x, at.y, at.x + text.width, at.y + text.height)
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

/// Darkens what a crop to `keep` would remove.
fn dim_around(canvas: &Canvas, whole: Rect, keep: Rect) -> Result<()> {
    let Some(keep) = keep.intersect(&whole) else {
        return canvas.fill(whole, CROP_DIM);
    };
    for part in [
        Rect::new(whole.left, whole.top, whole.right, keep.top),
        Rect::new(whole.left, keep.bottom, whole.right, whole.bottom),
        Rect::new(whole.left, keep.top, keep.left, keep.bottom),
        Rect::new(keep.right, keep.top, whole.right, keep.bottom),
    ] {
        canvas.fill(part, CROP_DIM)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_the_image_and_the_monitor() {
        let monitor = Monitor {
            area: Rect::new(1920, -10, 3840, 1070),
            work_area: Rect::new(1920, -10, 3840, 1030),
            scale: 1.0,
        };
        let area = |width, height| first_area(Some(Rect::new(0, 0, width, height)), &monitor);
        for (width, height) in [(5, 5), (1200, 600), (3840, 1080)] {
            let r = area(width, height);
            assert_eq!(r.intersect(&monitor.work_area), Some(r));
            assert!(r.width() >= MIN_WIDTH && r.height() >= MIN_HEIGHT);
        }
        assert!(area(1200, 600).width() >= 1200);
    }

    /// An editor whose only annotation is being dragged.
    fn dragging() -> (State, Window) {
        process::init_com();
        let owner = Window::new(Kind::Hidden, Rect::default(), |_, _| {}).unwrap();
        let image = Image {
            width: 400,
            height: 300,
            pixels: vec![255; 400 * 300 * 4],
        };
        let mut document = Document::new(Rc::new(image), String::new());
        document.edit(|edits| {
            edits.annotations.push(Annotation {
                shape: Shape::Rect(Rect::new(50, 50, 200, 200)),
                color: 0,
                width: 4,
            });
        });
        let mut state = State {
            graphics: Rc::new(Graphics::new().unwrap()),
            shared: Rc::new(Shared::new(owner.handle(), Default::default())),
            closed: Rc::default(),
            unexported: Rc::default(),
            document: None,
            copied: None,
            size: (900, 700),
            scale: 1.0,
            view: View {
                zoom: 1.0,
                x: 0.0,
                y: 0.0,
            },
            is_fitted: false,
            canvas: None,
            picture: None,
            last_background: Background::default(),
            padding_motion: None,
            tool: Tool::Select,
            selected: None,
            action: Action::None,
            typing: None,
            hovered: None,
            mouse_inside: true,
        };
        state.show(document);
        state.grab(Point { x: 50, y: 100 }, Some(0));
        assert!(matches!(state.action, Action::Move { .. }));
        (state, owner)
    }

    #[test]
    fn deleting_or_undoing_during_a_drag_ends_the_drag() {
        let changes: [fn(&mut State); 2] =
            [State::delete_selected, |s| s.undo_or_redo(Document::undo)];
        for change in changes {
            let (mut state, _owner) = dragging();
            change(&mut state);
            assert!(state.visible_annotations().is_empty());
            state.release();
            assert!(state.document.unwrap().annotations().is_empty());
        }
    }

    /// Shows an editor with a test image until it is closed or time is up:
    /// `cargo test -- --ignored editor_on_screen`
    #[test]
    #[ignore]
    fn editor_on_screen() {
        const SHOWN: std::time::Duration = std::time::Duration::from_secs(12);
        process::init().unwrap();
        let owner = Window::new(Kind::Hidden, Rect::default(), |_, _| {}).unwrap();
        let image = Image {
            width: 640,
            height: 300,
            pixels: (0..640 * 300)
                .flat_map(|i| {
                    let v = if (i / 640) % 20 < 3 && i % 7 < 4 {
                        40
                    } else {
                        240
                    };
                    [v, v, v, 255]
                })
                .collect(),
        };
        let document = Document::new(Rc::new(image), String::new());
        let shared = Rc::new(Shared::new(owner.handle(), Default::default()));
        let graphics = Rc::new(Graphics::new().unwrap());
        let monitor = crate::platform::desktop::monitors()[0];
        let editor = Editor::open(graphics, shared, Some(document), &monitor).unwrap();
        owner.handle().start_timer(SHOWN.as_millis() as u32);
        let start = std::time::Instant::now();
        window::pump_until(|| editor.is_closed() || start.elapsed() >= SHOWN);
    }
}
