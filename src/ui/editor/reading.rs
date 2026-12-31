//! Reading the text in the image, and the panel that shows it.

use super::typing::edit_with_key;
use super::{Action, Answer, State, TextReader};
use crate::config::behavior::PROGRESS_REDRAW_MS;
use crate::config::layout::text_panel::{EDGE_REACH, NARROWEST, WIDEST};
use crate::document::ReadText;
use crate::geometry::{Point, Rect};
use crate::ocr::engine::Failure;
use crate::ocr::reading::Reading;
use crate::ocr::{Language, engine, files};
use crate::platform::d2d::Graphics;
use crate::platform::window::{self, Key, WindowRef};
use crate::platform::{Result, clipboard};
use crate::task::Task;
use crate::ui::text_panel::{Content, PanelLayout, TextPanel, language_choices};
use crate::ui::toolbar::Tool;
use crate::ui::{render, scaled, text_panel, theme};

impl State {
    pub(super) fn panel_area(&self) -> Option<Rect> {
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
    pub(super) fn panel_edge(&self) -> Option<Rect> {
        let area = self.panel_area()?;
        let reach = scaled(EDGE_REACH, self.scale);
        let (left, right) = (area.left - reach, area.left + reach);
        Some(Rect::new(left, area.top, right, area.bottom))
    }

    pub(super) fn resize_panel(&mut self, x: i32) -> Result<()> {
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

    /// Drops the text and whatever is still being read.
    pub(super) fn close_panel(&mut self) {
        self.keep_changed_text();
        self.text = TextReader::default();
        if self.tool == Tool::Read {
            self.tool = Tool::Select;
        }
        self.place_image();
    }

    /// Before the panel shows something else, or nothing any more.
    pub(super) fn keep_changed_text(&mut self) {
        if let (Some(document), Some(panel), Some(source)) =
            (&mut self.document, &self.text.panel, &self.text.source)
            && !panel.found.is_empty()
        {
            document.change_read_text(source, panel.edit.text());
        }
    }

    /// Shows other text when the image changed in a way that matters.
    pub(super) fn refresh_text(&mut self, window: WindowRef) {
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

    pub(super) fn take_text(&mut self, window: WindowRef) -> Result<()> {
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
    pub(super) fn rest_timer(&self, window: WindowRef) {
        let content = self.text.panel.as_ref().map(|panel| &panel.content);
        if let Some(Content::Downloading(_)) = content {
            window.start_timer(PROGRESS_REDRAW_MS);
        } else {
            window.stop_timer();
        }
    }

    pub(super) fn follow_download(&mut self, window: WindowRef) {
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

    pub(super) fn panel_layout(&self) -> Result<Option<PanelLayout>> {
        let Some((panel, area)) = self.text.panel.as_ref().zip(self.panel_area()) else {
            return Ok(None);
        };
        panel
            .layout(&self.graphics, area, self.scale, theme::current())
            .map(Some)
    }

    /// Does something with the text in the panel, if there is any.
    pub(super) fn in_text_box(
        &mut self,
        change: impl FnOnce(&mut TextPanel, &Graphics, Rect, f32) -> Result<()>,
    ) -> Result<()> {
        let text_box = self.panel_layout()?.and_then(|layout| layout.text_box);
        match (&mut self.text.panel, text_box) {
            (Some(panel), Some(text_box)) => change(panel, &self.graphics, text_box, self.scale),
            _ => Ok(()),
        }
    }

    pub(super) fn press_panel(&mut self, window: WindowRef, p: Point) -> Result<()> {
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

    pub(super) fn put_read_cursor(&mut self, at: Point, select: bool) -> Result<()> {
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

    pub(super) fn copy_text(&mut self, window: WindowRef) -> Result<()> {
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

    pub(super) fn reads_text(&self) -> bool {
        let has_text = self.text.panel.as_ref().is_some_and(TextPanel::has_text);
        self.tool == Tool::Read && has_text
    }

    pub(super) fn types_in_panel(&self) -> bool {
        let panel = self.text.panel.as_ref();
        panel.is_some_and(|panel| panel.is_typing && panel.has_text())
    }

    pub(super) fn key_in_panel(&mut self, window: WindowRef, key: Key) -> Result<()> {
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::dragging;
    use super::*;
    use crate::annotation::{Annotation, Redaction, Shape};
    use crate::document::Document;
    use crate::platform::window::Window;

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
}
