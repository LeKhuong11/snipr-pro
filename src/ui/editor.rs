//! The window for annotating an image.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use super::shared::{Request, Shared};
use super::text_panel::{self, Content, PanelLayout, TextPanel, language_choices};
use super::toolbar::{Button, Layout, Status, Tool};
use super::{render, scaled, theme};
use crate::annotation::{self, Annotation, Redaction, Shape};
use crate::config::behavior::{
    ANIMATION_FRAME_MS, EDITOR_SCROLL_STEP, PADDING_TRANSITION, PROGRESS_REDRAW_MS,
};
use crate::config::colors::{
    COLORS, CROP_DIM, FOUND_TEXT_ALPHA, FRAME_SHADOW, READ_DIM, TEXT_SELECTION_ALPHA, WHITE,
};
use crate::config::layout::annotation::WIDTHS;
use crate::config::layout::background::{FRAME_RADIUS, PADDING, SHADOW_DROP, SHADOW_SPREAD};
use crate::config::layout::editor::*;
use crate::config::layout::text_panel::{EDGE_REACH, GRIP_HEIGHT, GRIP_WIDTH, NARROWEST, WIDEST};
use crate::config::layout::toolbar::{BOTTOM_HEIGHT, MIN_WIDTH, TOP_HEIGHT};
use crate::document::{Background, Document, Edits, ReadText, TextSource};
use crate::export;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::ocr::engine::{self, Failure};
use crate::ocr::reading::Reading;
use crate::ocr::{Language, files};
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Text, Texture};
use crate::platform::desktop::Monitor;
use crate::platform::window::{self, Cursor, Event, Key, Kind, Window, WindowRef};
use crate::platform::{Result, clipboard, decode, process};
use crate::redact;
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

    fn panel_area(&self) -> Option<Rect> {
        self.text.panel.as_ref()?;
        let middle = self.layout().middle;
        let width = match self.action {
            Action::ResizePanel { width, .. } => width,
            _ => self.shared.settings().text_width,
        };
        // Part of the picture always stays visible.
        let width = scaled(width, self.scale).min(middle.width() * 2 / 3);
        let left = middle.right - width;
        Some(Rect::new(left, middle.top, middle.right, middle.bottom))
    }

    /// Where the mouse can take the panel to resize it.
    fn panel_edge(&self) -> Option<Rect> {
        let area = self.panel_area()?;
        let reach = scaled(EDGE_REACH, self.scale);
        let (left, right) = (area.left - reach, area.left + reach);
        Some(Rect::new(left, area.top, right, area.bottom))
    }

    fn resize_panel(&mut self, x: i32) -> Result<()> {
        let right = self.layout().middle.right;
        if let Action::ResizePanel { grab, width } = &mut self.action {
            let wanted = (right - (x - *grab)) as f32 / self.scale;
            *width = (wanted.round() as i32).clamp(NARROWEST, WIDEST);
            self.place_image();
        }
        // Wider lines need less scrolling.
        self.in_text_box(|panel, graphics, text_box, scale| {
            panel.scroll_by(graphics, text_box, scale, 0)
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

    fn wheel(&mut self, at: Point, dx: f32, dy: f32) -> Result<()> {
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

    // Reading text

    /// Drops the text and whatever is still being read.
    fn close_panel(&mut self) {
        self.keep_changed_text();
        self.text = TextReader::default();
        if self.tool == Tool::Read {
            self.tool = Tool::Select;
        }
        self.place_image();
    }

    /// Before the panel shows something else, or nothing any more.
    fn keep_changed_text(&mut self) {
        if let (Some(document), Some(panel), Some(source)) =
            (&mut self.document, &self.text.panel, &self.text.source)
            && !panel.found.is_empty()
        {
            document.change_read_text(source, panel.edit.text());
        }
    }

    /// Shows other text when the image changed in a way that matters.
    fn refresh_text(&mut self, window: WindowRef) {
        let Some(document) = &self.document else {
            return;
        };
        if self.text.panel.is_none() || !matches!(self.action, Action::None) {
            return;
        }
        let crop = document.crop();
        self.text.chosen = self.text.chosen.and_then(|area| area.intersect(&crop));
        let source = document.text_source(self.text.chosen);
        if self.text.source.as_ref() == Some(&source) {
            return;
        }
        self.keep_changed_text();
        if self.text.source.replace(source).is_some() {
            // Only what was captured is copied without asking.
            self.text.copies_result = false;
        }
        if !self.show_text_again() {
            self.start_reading(window);
        }
        window.redraw();
    }

    /// Shows what was read before from the same source. Returns whether there was
    /// any; with other languages than now, it does not count.
    fn show_text_again(&mut self) -> bool {
        let (Some(document), Some(panel), Some(source)) =
            (&self.document, &mut self.text.panel, &self.text.source)
        else {
            return false;
        };
        let is_current = |read: &&ReadText| {
            files::folder().is_some_and(|folder| files::found(&folder) == read.languages)
        };
        let Some(read) = document.read_text(source).filter(is_current) else {
            return false;
        };
        self.text.task = None;
        panel.start_reading(self.text.chosen.is_some());
        let corner = render::corner(source.area);
        let text = panel.finish_reading(Ok(read.reading.clone()), read.languages.clone(), corner);
        if text.is_some() {
            panel.set_text(&read.text);
        }
        true
    }

    fn start_reading(&mut self, window: WindowRef) {
        self.text.task = None;
        let (Some(panel), Some(source)) = (&mut self.text.panel, &self.text.source) else {
            return;
        };
        panel.start_reading(self.text.chosen.is_some());
        let document = self.document.as_ref();
        let image = document.and_then(|document| render::readable(document, source.area));
        let (Some(image), Some(folder)) = (image, files::folder()) else {
            panel.content = Content::ReadFailed;
            return;
        };
        self.text.task = Some(Task::start(window.waker(), move |is_wanted| {
            // Checked every time, right before the engine runs.
            let languages = files::installed(&folder);
            if languages.is_empty() {
                return Answer::Offer(language_choices(&folder));
            }
            let result = engine::read(&folder, &image, &languages, is_wanted);
            Answer::Read(result, languages)
        }));
    }

    fn take_text(&mut self, window: WindowRef) -> Result<()> {
        let Some(answer) = self.text.task.as_ref().and_then(Task::take) else {
            return Ok(());
        };
        self.text.task = None;
        match answer {
            Answer::Read(result, languages) => self.finish_reading(window, result, languages),
            Answer::Offer(choices) => {
                self.show_offer(window, choices);
                Ok(())
            }
        }
    }

    fn finish_reading(
        &mut self,
        window: WindowRef,
        result: std::result::Result<Reading, Failure>,
        languages: Vec<Language>,
    ) -> Result<()> {
        let (Some(document), Some(panel), Some(source)) =
            (&mut self.document, &mut self.text.panel, &self.text.source)
        else {
            return Ok(());
        };
        if let Ok(reading) = &result {
            let read = ReadText {
                reading: reading.clone(),
                languages: languages.clone(),
                text: reading.text(),
            };
            document.keep_read_text(source.clone(), read);
        }
        let has_failed = result.is_err();
        let text = panel.finish_reading(result, languages, render::corner(source.area));
        // Still wanted when the user tries again.
        let copies = self.text.copies_result && !has_failed;
        self.text.copies_result &= has_failed;
        if let Some(text) = text.filter(|_| copies) {
            clipboard::write_captured_text(window, &text)?;
            panel.mark_copied();
        }
        Ok(())
    }

    /// Lets the user choose what to download, unless a download is running already.
    fn offer_languages(&mut self, window: WindowRef) {
        if let Some(download) = self.shared.running_download() {
            self.show_offer(window, Content::Downloading(download));
        } else if let Some(folder) = files::folder() {
            self.text.task = Some(Task::start(window.waker(), move |_| {
                Answer::Offer(language_choices(&folder))
            }));
        } else {
            self.show_offer(window, Content::ReadFailed);
        }
    }

    fn show_offer(&mut self, window: WindowRef, offer: Content) {
        // One may have started in another editor meanwhile.
        let running = self.shared.running_download();
        let Some(panel) = &mut self.text.panel else {
            return;
        };
        panel.offer(running.map_or(offer, Content::Downloading));
        if self.padding_motion.is_none() {
            self.rest_timer(window);
        }
    }

    /// The timer for when nothing moves.
    fn rest_timer(&self, window: WindowRef) {
        let content = self.text.panel.as_ref().map(|panel| &panel.content);
        if let Some(Content::Downloading(_)) = content {
            window.start_timer(PROGRESS_REDRAW_MS);
        } else {
            window.stop_timer();
        }
    }

    fn follow_download(&mut self, window: WindowRef) {
        let Some(panel) = &mut self.text.panel else {
            return;
        };
        let Content::Downloading(download) = &panel.content else {
            return;
        };
        match download.result() {
            None => return,
            Some(true) => self.start_reading(window),
            Some(false) => {
                panel.content = Content::DownloadFailed(download.languages.clone());
            }
        }
        if self.padding_motion.is_none() {
            self.rest_timer(window);
        }
    }

    fn panel_layout(&self) -> Result<Option<PanelLayout>> {
        let Some((panel, area)) = self.text.panel.as_ref().zip(self.panel_area()) else {
            return Ok(None);
        };
        panel
            .layout(&self.graphics, area, self.scale, theme::current())
            .map(Some)
    }

    /// Does something with the text in the panel, if there is any.
    fn in_text_box(
        &mut self,
        change: impl FnOnce(&mut TextPanel, &Graphics, Rect, f32) -> Result<()>,
    ) -> Result<()> {
        let text_box = self.panel_layout()?.and_then(|layout| layout.text_box);
        match (&mut self.text.panel, text_box) {
            (Some(panel), Some(text_box)) => change(panel, &self.graphics, text_box, self.scale),
            _ => Ok(()),
        }
    }

    fn press_panel(&mut self, window: WindowRef, p: Point) -> Result<()> {
        self.finish_typing()?;
        let Some(layout) = self.panel_layout()? else {
            return Ok(());
        };
        let is_text = layout.text_box.is_some_and(|area| area.contains(p));
        if let Some(panel) = &mut self.text.panel {
            panel.is_typing = is_text;
        }
        if is_text {
            self.action = Action::SelectReadText;
            return self.put_read_cursor(p, window::shift_is_down());
        }
        match layout.parts.hit(p) {
            Some((_, action)) => self.push_in_panel(window, action.clone()),
            None => Ok(()),
        }
    }

    fn put_read_cursor(&mut self, at: Point, select: bool) -> Result<()> {
        self.in_text_box(|panel, graphics, text_box, scale| {
            panel.put_cursor(graphics, text_box, scale, at, select)
        })
    }

    fn push_in_panel(&mut self, window: WindowRef, action: text_panel::Action) -> Result<()> {
        use text_panel::Action::*;
        match action {
            Close => self.close_panel(),
            Copy => return self.copy_text(window),
            // The change is noticed after this event.
            WholeImage => self.text.chosen = None,
            AddLanguages => self.offer_languages(window),
            Toggle(row) => {
                if let Some(panel) = &mut self.text.panel {
                    panel.toggle(row);
                }
            }
            Download(languages) => {
                if let Some(folder) = files::folder() {
                    self.shared.download(folder, languages);
                }
                self.offer_languages(window);
            }
            Later => {
                let has_text = self.text.panel.as_mut().is_some_and(TextPanel::show_text);
                if !has_text {
                    self.close_panel();
                }
            }
            Retry => self.start_reading(window),
        }
        Ok(())
    }

    fn copy_text(&mut self, window: WindowRef) -> Result<()> {
        if let Some(panel) = self.text.panel.as_mut().filter(|panel| panel.has_text()) {
            clipboard::write_text(window, &panel.edit.text())?;
            panel.mark_copied();
            self.keep_clipboard();
        }
        Ok(())
    }

    /// Leaving the window must not put the image over the text.
    fn keep_clipboard(&mut self) {
        self.copied = self.document.as_ref().map(|d| d.edits().clone());
    }

    fn reads_text(&self) -> bool {
        let has_text = self.text.panel.as_ref().is_some_and(TextPanel::has_text);
        self.tool == Tool::Read && has_text
    }

    fn types_in_panel(&self) -> bool {
        let panel = self.text.panel.as_ref();
        panel.is_some_and(|panel| panel.is_typing && panel.has_text())
    }

    fn key_in_panel(&mut self, window: WindowRef, key: Key) -> Result<()> {
        let select = window::shift_is_down();
        if let Key::Up | Key::Down = key {
            return self.in_text_box(|panel, graphics, text_box, scale| {
                panel.change_line(graphics, text_box, scale, key == Key::Down, select)
            });
        }
        let Some(panel) = &mut self.text.panel else {
            return Ok(());
        };
        match key {
            Key::Escape => {
                panel.is_typing = false;
                return Ok(());
            }
            Key::Char('S') if window::ctrl_is_down() => return self.save(window),
            _ => {}
        }
        if edit_with_key(&mut panel.edit, window, key)? {
            self.keep_clipboard();
        }
        self.in_text_box(TextPanel::show_cursor)
    }

    // Text

    fn typed(&mut self, unit: u16) -> Result<()> {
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
        if let Some(typing) = &mut self.typing {
            edit_with_key(&mut typing.edit, window, key)?;
        }
        Ok(())
    }

    // Keyboard and buttons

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

    fn release(&mut self) {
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

/// Returns whether it put text on the clipboard.
fn edit_with_key(edit: &mut TextEdit, window: WindowRef, key: Key) -> Result<bool> {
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

    /// The editor of `dragging` without the drag, after it read some text.
    fn reading() -> (State, Window) {
        let (mut state, owner) = dragging();
        state.action = Action::None;
        state.selected = None;
        state.choose_tool(Tool::Read);
        state.refresh_text(owner.handle());
        finish(&mut state, owner.handle());
        (state, owner)
    }

    /// Ends the reading without the engine.
    fn finish(state: &mut State, window: WindowRef) {
        state.text.task = None;
        let tsv = "5\t1\t1\t1\t1\t1\t10\t10\t50\t20\t95\tsecret\n";
        let result = Ok(Reading::parse(tsv, 1, 30.0));
        let languages = files::found(&files::folder().unwrap());
        state.finish_reading(window, result, languages).unwrap();
    }

    fn shown_text(state: &State) -> String {
        state.text.panel.as_ref().unwrap().edit.text()
    }

    fn annotate(state: &mut State, shape: Shape) {
        state.edit(|all| {
            all.push(Annotation {
                shape,
                color: 0,
                width: 4,
            });
        });
    }

    #[test]
    fn redacting_makes_older_results_invalid() {
        let area = Rect::new(0, 0, 100, 100);
        let (mut state, owner) = reading();
        let window = owner.handle();
        annotate(&mut state, Shape::Arrow(Point::default(), area.center()));
        state.refresh_text(window);
        assert!(shown_text(&state) == "secret" && state.text.task.is_none());

        type Change = fn(&mut State);
        let changes: [Change; 3] = [
            |s| {
                annotate(
                    s,
                    Shape::Redact(Rect::new(0, 0, 100, 100), Redaction::Mosaic),
                )
            },
            |s| {
                let document = s.document.as_mut().unwrap();
                document.edit(|edits| edits.crop = Rect::new(0, 0, 90, 90));
            },
            |s| s.text.chosen = Some(Rect::new(0, 0, 50, 50)),
        ];
        for change in changes {
            finish(&mut state, window);
            state.text.copies_result = true;
            change(&mut state);
            state.refresh_text(window);
            assert_eq!(shown_text(&state), "");
            assert!(state.text.panel.as_ref().unwrap().found.is_empty());
            assert!(state.text.task.is_some() && !state.text.copies_result);
        }
    }

    #[test]
    fn what_was_read_before_is_not_read_again() {
        let (mut state, owner) = reading();
        let window = owner.handle();
        let is_shown = |state: &State, text: &str| {
            let is_found = !state.text.panel.as_ref().unwrap().found.is_empty();
            shown_text(state) == text && is_found && state.text.task.is_none()
        };
        // With what the user typed into it.
        state.text.panel.as_mut().unwrap().edit.insert("my ");
        state.close_panel();
        state.choose_tool(Tool::Read);
        state.refresh_text(window);
        assert!(is_shown(&state, "my secret"));

        let redaction = Shape::Redact(Rect::new(0, 0, 100, 100), Redaction::Solid);
        annotate(&mut state, redaction);
        state.refresh_text(window);
        assert!(shown_text(&state).is_empty() && state.text.task.is_some());
        state.undo_or_redo(Document::undo);
        state.refresh_text(window);
        assert!(is_shown(&state, "my secret"));

        state.text.chosen = Some(Rect::new(0, 0, 50, 50));
        state.refresh_text(window);
        assert!(state.text.task.is_some());
        finish(&mut state, window);
        state.text.chosen = None;
        state.refresh_text(window);
        assert!(is_shown(&state, "my secret"));

        // Also when the image is opened again later.
        let document = state.document.take().unwrap();
        state.text = TextReader::default();
        state.show(document);
        state.text.panel = Some(TextPanel::new());
        state.refresh_text(window);
        assert!(is_shown(&state, "my secret"));
    }

    #[test]
    fn new_languages_and_failures_are_read_again() {
        let (mut state, owner) = reading();
        let window = owner.handle();
        let reopen = |state: &mut State| {
            state.close_panel();
            state.choose_tool(Tool::Read);
            state.refresh_text(window);
            state.text.task.is_some()
        };
        assert!(!reopen(&mut state));
        let mut languages = files::found(&files::folder().unwrap());
        languages.push(Language::English);
        let result = Ok(Reading::default());
        state.finish_reading(window, result, languages).unwrap();
        assert!(reopen(&mut state));

        let (mut state, owner) = reading();
        let window = owner.handle();
        state.text.chosen = Some(Rect::new(0, 0, 50, 50));
        state.refresh_text(window);
        let failed = Err(Failure::Engine);
        state.finish_reading(window, failed, Vec::new()).unwrap();
        state.text.chosen = None;
        state.refresh_text(window);
        state.text.chosen = Some(Rect::new(0, 0, 50, 50));
        state.refresh_text(window);
        assert!(state.text.task.is_some());
    }

    #[test]
    fn the_text_stays_until_the_languages_were_checked() {
        let (mut state, owner) = reading();
        let window = owner.handle();
        state.offer_languages(window);
        assert!(state.reads_text() && state.text.task.is_some());
        let choices = Content::Languages {
            is_first: false,
            engine_size: 0,
            choices: vec![(Language::Japanese, 1, true)],
        };
        state.show_offer(window, choices);
        assert!(!state.reads_text());
        let later = text_panel::Action::Later;
        state.push_in_panel(window, later).unwrap();
        assert!(state.reads_text());
        assert_eq!(shown_text(&state), "secret");
    }

    #[test]
    fn dragging_its_edge_resizes_the_panel() {
        let _file = crate::settings::TEST_FILE.lock().unwrap();
        let (mut state, owner) = reading();
        let window = owner.handle();
        state.size = (2000, 700);
        let edge = state.panel_edge().unwrap().center();
        let width = |state: &State| state.panel_area().unwrap().width();
        let before = width(&state);
        let drag = |state: &mut State, by: i32| {
            let to = Point {
                x: edge.x + by,
                y: edge.y,
            };
            state.mouse_move(window, to).unwrap();
        };

        state.press(window, edge).unwrap();
        drag(&mut state, -150);
        assert_eq!(width(&state), before + 150);
        assert_eq!(state.picture_area().right, state.panel_area().unwrap().left);
        drag(&mut state, 5000);
        assert_eq!(width(&state), NARROWEST);
        drag(&mut state, -5000);
        assert_eq!(width(&state), WIDEST);
        drag(&mut state, -100);
        state.release();
        assert_eq!(width(&state), before + 100);
        assert_eq!(state.shared.settings().text_width, before + 100);

        // A narrow window still shows some of the picture.
        state.size = (600, 700);
        assert_eq!(width(&state), 400);
    }

    #[test]
    fn copied_text_survives_leaving_the_window() {
        let (mut state, _owner) = reading();
        let would_copy_image =
            |state: &State| state.document.as_ref().map(Document::edits) != state.copied.as_ref();
        annotate(&mut state, Shape::Rect(Rect::new(0, 0, 9, 9)));
        assert!(would_copy_image(&state));
        state.keep_clipboard();
        assert!(!would_copy_image(&state));
        annotate(&mut state, Shape::Rect(Rect::new(0, 0, 19, 19)));
        assert!(would_copy_image(&state));
        // The image still counts as unsaved.
        assert!(state.document.unwrap().has_unexported_edits());
    }

    #[test]
    fn the_tool_opens_and_closes_the_panel() {
        let (mut state, _owner) = reading();
        let narrow = state.picture_area();
        assert_eq!(narrow.right, state.panel_area().unwrap().left);
        state.choose_tool(Tool::Redact);
        state.choose_tool(Tool::Read);
        assert!(state.text.panel.is_some());
        state.choose_tool(Tool::Read);
        assert!(state.text.panel.is_none() && state.tool == Tool::Select);
        assert!(state.picture_area().width() > narrow.width());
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
