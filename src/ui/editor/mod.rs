//! The window for annotating an image.

mod mouse;
mod painting;
mod reading;
mod typing;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use self::typing::text_area;
use super::shared::{Request, Shared};
use super::text_panel::{Content, TextPanel};
use super::toolbar::{Button, Layout, Tool};
use super::{render, scaled, theme};
use crate::annotation::{self, Annotation, Redaction, Shape};
use crate::config::behavior::{ANIMATION_FRAME_MS, PADDING_TRANSITION};
use crate::config::colors::COLORS;
use crate::config::layout::annotation::WIDTHS;
use crate::config::layout::background::PADDING;
use crate::config::layout::editor::{FRAME_HEIGHT, FRAME_WIDTH, MARGIN, MIN_HEIGHT};
use crate::config::layout::toolbar::{BOTTOM_HEIGHT, MIN_WIDTH, TOP_HEIGHT};
use crate::document::{Background, Document, Edits, TextSource};
use crate::export;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::ocr::Language;
use crate::ocr::engine::Failure;
use crate::ocr::reading::Reading;
use crate::platform::d2d::{Canvas, Graphics, Texture};
use crate::platform::desktop::Monitor;
use crate::platform::window::{self, Event, Key, Kind, Window, WindowRef};
use crate::platform::{Result, clipboard, decode, process};
use crate::task::Task;
use crate::text_edit::TextEdit;
use crate::view::View;

/// What an editor does when it opens.
#[derive(Clone, Copy, PartialEq)]
pub enum Start {
    Editing,
    /// Reads the text in the image and copies it.
    ReadingText,
}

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
        start: Start,
    ) -> Result<Self> {
        let reads_text = start == Start::ReadingText;
        let panel_width = if reads_text {
            shared.settings().text_width
        } else {
            0
        };
        let area = first_area(document.as_ref().map(Document::crop), panel_width, monitor);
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
            text: TextReader::default(),
            mouse_inside: false,
        };
        if let Some(document) = document {
            state.show(document);
        }
        if reads_text {
            state.choose_tool(Tool::Read);
            state.text.copies_result = true;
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
fn first_area(image: Option<Rect>, panel_width: i32, monitor: &Monitor) -> Rect {
    let px = |size| scaled(size, monitor.scale);
    let (width, height) = image.map_or((0, 0), |i| (i.width(), i.height()));
    let bars = TOP_HEIGHT + BOTTOM_HEIGHT;
    let wanted = Rect::new(
        0,
        0,
        (width + px(MARGIN * 2 + panel_width)).max(px(MIN_WIDTH)) + px(FRAME_WIDTH),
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
    /// Choosing the part of the image to read.
    Read {
        start: Point,
        area: Rect,
    },
    SelectText,
    /// The same in the panel with the text that was read.
    SelectReadText,
    /// Dragging the edge of that panel.
    ResizePanel {
        /// How far right of the edge it was taken.
        grab: i32,
        /// At 100% scaling.
        width: i32,
    },
}

/// What work away from the thread of the windows came to.
enum Answer {
    Read(std::result::Result<Reading, Failure>, Vec<Language>),
    /// What to download, as wanted or because there is no intact engine.
    Offer(Content),
}

/// Reading the text in the image.
#[derive(Default)]
struct TextReader {
    /// Shown while there is one.
    panel: Option<TextPanel>,
    /// What the user chose to read; `None` for the whole image.
    chosen: Option<Rect>,
    /// What was read last. Another one means that the text is outdated.
    source: Option<TextSource>,
    task: Option<Task<Answer>>,
    /// Whether the text goes to the clipboard as soon as it is there.
    copies_result: bool,
    hovered: Option<Rect>,
    /// Whether the mouse is on the edge that resizes the panel.
    is_edge_hovered: bool,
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
    text: TextReader,
    mouse_inside: bool,
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        self.follow_window(window);
        let hovered = (self.hovered, self.text.hovered, self.text.is_edge_hovered);
        let handled = match event {
            Event::Paint => self.on_paint(window),
            Event::Resized => Ok(()),
            Event::Timer => {
                if self
                    .padding_motion
                    .is_none_or(|(_, start)| start.elapsed() >= PADDING_TRANSITION)
                {
                    self.padding_motion = None;
                    self.rest_timer(window);
                }
                self.place_image();
                self.follow_download(window);
                Ok(())
            }
            Event::MouseMove(p) => self.mouse_move(window, p),
            Event::MouseLeave => {
                self.mouse_inside = false;
                self.hovered = None;
                self.text.hovered = None;
                self.text.is_edge_hovered = false;
                Ok(())
            }
            Event::LeftDown(p) => self.press(window, p),
            Event::DoubleClick(p) => self.double_click(window, p),
            Event::LeftUp(_) => {
                self.release();
                Ok(())
            }
            Event::Wheel { at, dx, dy } => self.wheel(at, dx, dy),
            Event::Woken => self.take_text(window),
            Event::KeyDown(key) if self.typing.is_some() => self.key_while_typing(window, key),
            Event::KeyDown(key) if self.types_in_panel() => self.key_in_panel(window, key),
            Event::KeyDown(key) => self.key(window, key),
            Event::Typed(unit) => self.typed(unit),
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
        self.refresh_text(window);
        if let Err(e) = handled {
            process::show_error(Some(window), &format!("Có lỗi.\n{}", e.message()));
        }
        let document = self.document.as_ref();
        self.unexported
            .set(document.is_some_and(Document::has_unexported_edits));
        let is_idle_move = matches!(event, Event::MouseMove(_))
            && matches!(self.action, Action::None)
            && (self.hovered, self.text.hovered, self.text.is_edge_hovered) == hovered;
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
        self.keep_changed_text();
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
            let left = PADDING[position.floor() as usize] as f32;
            let right = PADDING[position.ceil() as usize] as f32;
            (left + (right - left) * position.fract()).round() as i32
        })
    }

    /// Between the bars, beside the panel with the text.
    fn picture_area(&self) -> Rect {
        let mut area = self.layout().middle;
        area.right -= self.panel_area().map_or(0, |panel| panel.width());
        area
    }

    /// Where the image may be shown.
    fn room(&self) -> Rect {
        let margin = scaled(MARGIN, self.scale);
        let Rect {
            left,
            top,
            right,
            bottom,
        } = self.picture_area().expand(-margin);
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
        self.selected = None;
        if tool == Tool::Read {
            if self.tool == Tool::Read && self.text.panel.is_some() {
                return self.close_panel();
            }
            self.text.panel.get_or_insert_with(TextPanel::new);
            self.place_image();
        }
        self.tool = tool;
    }

    // Keyboard and buttons

    /// Without an image there is nothing to do but close the window.
    fn is_usable(&self, button: Button) -> bool {
        self.document.is_some() || button == Button::Close
    }

    fn key(&mut self, window: WindowRef, key: Key) -> Result<()> {
        if window::ctrl_is_down() {
            match key {
                Key::Char('C') if self.reads_text() => return self.copy_text_and_close(window),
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
            Key::Escape if !matches!(self.action, Action::None) => {
                self.action = Action::None;
                self.place_image();
            }
            Key::Escape => return self.copy_and_close(window),
            Key::Enter if self.reads_text() => return self.copy_text_and_close(window),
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
            Button::Close => return self.copy_and_close(window),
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
            self.rest_timer(window);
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

    /// The same for the text, while the tool for reading it is chosen.
    fn copy_text_and_close(&mut self, window: WindowRef) -> Result<()> {
        self.copy_text(window)?;
        self.close(window);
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
        let area = |width, height| first_area(Some(Rect::new(0, 0, width, height)), 0, &monitor);
        for (width, height) in [(5, 5), (1200, 600), (3840, 1080)] {
            let r = area(width, height);
            assert_eq!(r.intersect(&monitor.work_area), Some(r));
            assert!(r.width() >= MIN_WIDTH && r.height() >= MIN_HEIGHT);
        }
        assert!(area(1200, 600).width() >= 1200);
    }

    /// An editor whose only annotation is being dragged.
    pub(super) fn dragging() -> (State, Window) {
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
            text: TextReader::default(),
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
        let editor =
            Editor::open(graphics, shared, Some(document), &monitor, Start::Editing).unwrap();
        owner.handle().start_timer(SHOWN.as_millis() as u32);
        let start = std::time::Instant::now();
        window::pump_until(|| editor.is_closed() || start.elapsed() >= SHOWN);
    }
}
