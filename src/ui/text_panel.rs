//! The panel beside the picture in an editor that shows the text in it.

use std::path::Path;
use std::sync::Arc;

use super::card::layout::{Builder, Layout, NewButton};
use super::scaled;
use crate::config::colors::{TEXT_SELECTION_ALPHA, Theme};
use crate::config::layout::editor::FONT_SIZE;
use crate::config::layout::popup::BUTTON_GAP;
use crate::config::layout::text_panel::*;
use crate::config::layout::update_card::{LINE_GAP, SECTION_GAP};
use crate::geometry::{Point, Rect};
use crate::ocr::Language;
use crate::ocr::download::Download;
use crate::ocr::engine::Failure;
use crate::ocr::files::{self, megabytes};
use crate::ocr::reading::{Reading, has_doubtful_numbers};
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Graphics, Text};
use crate::text_edit::TextEdit;

const FIRST_LANGUAGES: [Language; 2] = [Language::Vietnamese, Language::English];

pub enum Content {
    Languages {
        is_first: bool,
        /// In bytes; 0 when the engine is already there.
        engine_size: usize,
        /// With the size of the download and whether it is ticked.
        choices: Vec<(Language, usize, bool)>,
    },
    Downloading(Arc<Download>),
    /// With the languages that were wanted.
    DownloadFailed(Vec<Language>),
    Reading,
    Text,
    NothingFound,
    TooLarge,
    ReadFailed,
}

impl Content {
    fn title(&self) -> &'static str {
        match self {
            Self::Languages { is_first: true, .. } => "Tải bộ đọc chữ",
            Self::Languages { .. } => "Thêm ngôn ngữ",
            Self::Downloading(_) => "Đang tải bộ đọc chữ",
            Self::DownloadFailed(_) => "Chưa tải được bộ đọc chữ",
            Self::Reading => "Đang đọc chữ…",
            Self::Text => "Lấy chữ",
            Self::NothingFound => "Không tìm thấy chữ",
            Self::TooLarge => "Ảnh quá lớn để đọc",
            Self::ReadFailed => "Không đọc được chữ",
        }
    }

    fn message(&self) -> Option<&'static str> {
        match self {
            Self::Languages { .. } => {
                Some("Chỉ tải một lần. Ảnh được đọc ngay trên máy, không gửi đi đâu.")
            }
            Self::DownloadFailed(_) => Some("Kiểm tra mạng rồi thử lại. Ảnh vừa chụp vẫn còn."),
            Self::NothingFound => Some("Clipboard được giữ nguyên. Thử kéo một vùng khác."),
            Self::TooLarge => Some("Kéo một vùng nhỏ hơn trên ảnh."),
            Self::ReadFailed => Some("Clipboard được giữ nguyên."),
            Self::Downloading(_) | Self::Reading | Self::Text => None,
        }
    }
}

/// What a click in the panel does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Close,
    Copy,
    /// Read the whole picture instead of a part.
    WholeImage,
    AddLanguages,
    /// Ticks or unticks a language, by its row.
    Toggle(usize),
    Download(Vec<Language>),
    /// Download nothing for now.
    Later,
    Retry,
}

pub struct PanelLayout {
    pub parts: Layout<Action>,
    /// The box with the text, when there is one.
    pub text_box: Option<Rect>,
}

pub struct TextPanel {
    pub content: Content,
    pub edit: TextEdit,
    /// Whether the keyboard goes to the text.
    pub is_typing: bool,
    /// Where the text was found, in pixels of the picture.
    pub found: Vec<Rect>,
    /// Those that were used to read it.
    languages: Vec<Language>,
    /// Only a part of the picture is read.
    is_partial: bool,
    has_small_japanese: bool,
    copied: Option<String>,
    /// How far the text is scrolled, in window pixels.
    scroll: i32,
}

impl TextPanel {
    pub fn new() -> Self {
        Self {
            content: Content::Reading,
            edit: TextEdit::new(""),
            is_typing: false,
            found: Vec::new(),
            languages: Vec::new(),
            is_partial: false,
            has_small_japanese: false,
            copied: None,
            scroll: 0,
        }
    }

    /// Forgets the old text at once, as it may hold what was just redacted.
    pub fn start_reading(&mut self, is_partial: bool) {
        *self = Self {
            is_partial,
            ..Self::new()
        };
    }

    /// `corner` is where the part that was read starts in the picture. Returns the
    /// text if there is any.
    pub fn finish_reading(
        &mut self,
        result: std::result::Result<Reading, Failure>,
        languages: Vec<Language>,
        corner: Point,
    ) -> Option<String> {
        self.languages = languages;
        self.content = match &result {
            Ok(reading) if reading.is_empty() => Content::NothingFound,
            Ok(_) => Content::Text,
            Err(Failure::TooLarge) => Content::TooLarge,
            Err(Failure::Engine) => Content::ReadFailed,
        };
        let reading = result.ok().filter(|reading| !reading.is_empty())?;
        let cells = reading.lines.iter().flatten();
        self.found = cells
            .map(|cell| cell.area.offset(corner.x, corner.y))
            .collect();
        self.has_small_japanese = reading.has_small_japanese();
        let text = reading.text();
        self.set_text(&text);
        Some(text)
    }

    pub fn set_text(&mut self, text: &str) {
        self.edit = TextEdit::new(text);
        self.edit.go_to_utf16(0, false);
    }

    pub fn offer(&mut self, offer: Content) {
        self.is_typing = false;
        self.content = offer;
    }

    pub fn toggle(&mut self, row: usize) {
        if let Content::Languages { choices, .. } = &mut self.content
            && let Some((_, _, is_ticked)) = choices.get_mut(row)
        {
            *is_ticked = !*is_ticked;
        }
    }

    /// Shows the text again that was there before something was offered. Returns
    /// whether there was any.
    pub fn show_text(&mut self) -> bool {
        let has_text = !self.found.is_empty();
        if has_text {
            self.content = Content::Text;
        }
        has_text
    }

    pub fn has_text(&self) -> bool {
        matches!(self.content, Content::Text)
    }

    pub fn mark_copied(&mut self) {
        self.copied = Some(self.edit.text());
    }

    fn is_copied(&self) -> bool {
        self.copied.as_ref() == Some(&self.edit.text())
    }

    pub fn layout(
        &self,
        graphics: &Graphics,
        area: Rect,
        scale: f32,
        theme: &Theme,
    ) -> Result<PanelLayout> {
        let mut parts = Builder::inside(graphics, area, scale, theme);
        let (left, line_gap) = (parts.left, parts.px(LINE_GAP));

        let title = parts.title(self.content.title())?;
        parts.y += title.height;
        let title_at = Point {
            x: left,
            y: parts.top,
        };
        parts.put(title, title_at, theme.text);
        parts.y = parts.y.max(parts.layout.close.bottom);
        if let Some(message) = self.content.message() {
            parts.paragraph(message, left, line_gap, theme.muted)?;
        }

        let mut text_box = None;
        match &self.content {
            Content::Languages {
                engine_size,
                choices,
                ..
            } => {
                parts.y += line_gap;
                for (row, choice) in choices.iter().enumerate() {
                    add_language(&mut parts, row, choice)?;
                }
                let download = download_button(*engine_size, choices);
                parts.buttons(vec![download, NewButton::plain("Để sau", Action::Later)])?;
            }
            Content::Downloading(_) => {
                let text_at = Point {
                    x: left,
                    y: parts.y + line_gap,
                };
                parts.y = text_at.y + parts.small_text("0%")?.height;
                parts.progress(text_at, line_gap);
            }
            Content::DownloadFailed(languages) => {
                let again = Action::Download(languages.clone());
                parts.buttons(vec![
                    NewButton::main("Thử lại", again),
                    NewButton::plain("Để sau", Action::Later),
                ])?;
            }
            Content::Text => {
                self.add_languages_used(&mut parts)?;
                // Built once to see how much room it needs below the text.
                let mut footer = Builder::inside(graphics, area, scale, theme);
                footer.y = 0;
                self.add_footer(&mut footer)?;
                let bottom = area.bottom - parts.px(TEXT_PADDING);
                let top = parts.y + parts.px(BUTTON_GAP);
                let end = (bottom - footer.y).max(top);
                text_box = Some(Rect::new(left, top, parts.right, end));
                parts.y = end;
                self.add_footer(&mut parts)?;
            }
            Content::NothingFound | Content::TooLarge | Content::ReadFailed => {
                let mut buttons = Vec::new();
                if matches!(self.content, Content::ReadFailed) {
                    buttons.push(NewButton::main("Thử lại", Action::Retry));
                }
                if matches!(self.content, Content::NothingFound) && self.lacks_languages() {
                    buttons.push(NewButton::plain("Thêm ngôn ngữ", Action::AddLanguages));
                }
                if self.is_partial {
                    buttons.push(NewButton::plain("Cả ảnh", Action::WholeImage));
                }
                parts.buttons(buttons)?;
            }
            Content::Reading => {}
        }
        Ok(PanelLayout {
            parts: parts.finish(Action::Close),
            text_box,
        })
    }

    fn lacks_languages(&self) -> bool {
        self.languages.len() < Language::ALL.len()
    }

    fn add_languages_used(&self, parts: &mut Builder<Action>) -> Result<()> {
        let names: Vec<_> = self.languages.iter().map(|l| l.name()).collect();
        let used = format!("Đang đọc: {}", names.join(", "));
        let (left, gap, color) = (parts.left, parts.px(LINE_GAP), parts.theme.muted);
        parts.paragraph(&used, left, gap, color)?;
        Ok(())
    }

    fn add_footer(&self, parts: &mut Builder<Action>) -> Result<()> {
        let (left, gap, theme) = (parts.left, parts.px(BUTTON_GAP), parts.theme);
        let warning = if self.has_small_japanese {
            Some("Chữ Nhật hơi nhỏ, dễ đọc sai. Hãy phóng to trang rồi chụp lại.")
        } else if has_doubtful_numbers(&self.edit.text()) {
            Some("Có số trong chữ Nhật, nên kiểm tra lại.")
        } else {
            None
        };
        if let Some(warning) = warning {
            parts.paragraph(warning, left, gap, theme.warning)?;
        }
        if self.lacks_languages() {
            let hint = "Chữ ra lạ? Có thể ảnh có ngôn ngữ chưa tải.";
            parts.paragraph(hint, left, gap, theme.muted)?;
        }
        let mut more = Vec::new();
        if self.lacks_languages() {
            more.push(NewButton::plain("Thêm ngôn ngữ", Action::AddLanguages));
        }
        if self.is_partial {
            more.push(NewButton::plain("Cả ảnh", Action::WholeImage));
        }
        parts.buttons(more)?;
        // Close to the row above, if there is one.
        parts.y -= parts.px(SECTION_GAP) - gap;
        let label = if self.is_copied() {
            "Đã copy"
        } else {
            "Copy chữ"
        };
        parts.buttons(vec![NewButton::main(label, Action::Copy)])
    }

    // The text in its box

    fn text(&self, graphics: &Graphics, text_box: Rect, scale: f32) -> Result<Text> {
        let width = text_box.width() - 2 * scaled(TEXT_PADDING, scale);
        graphics.wrapped_text(&self.edit.text(), FONT_SIZE * scale, width.max(1))
    }

    /// Where the text starts, in window pixels.
    fn text_corner(&self, text_box: Rect, scale: f32) -> Point {
        let padding = scaled(TEXT_PADDING, scale);
        Point {
            x: text_box.left + padding,
            y: text_box.top + padding - self.scroll,
        }
    }

    pub fn put_cursor(
        &mut self,
        graphics: &Graphics,
        text_box: Rect,
        scale: f32,
        at: Point,
        select: bool,
    ) -> Result<()> {
        let text = self.text(graphics, text_box, scale)?;
        let corner = self.text_corner(text_box, scale);
        let at = Point {
            x: at.x - corner.x,
            y: at.y - corner.y,
        };
        self.go_to(&text, text_box, scale, at, select);
        Ok(())
    }

    /// `at` is counted from where the text starts.
    fn go_to(&mut self, text: &Text, text_box: Rect, scale: f32, at: Point, select: bool) {
        self.edit.go_to_utf16(text.offset_at(at), select);
        self.scroll_to_cursor(text, text_box, scale);
    }

    /// Moves the cursor one line up or down.
    pub fn change_line(
        &mut self,
        graphics: &Graphics,
        text_box: Rect,
        scale: f32,
        down: bool,
        select: bool,
    ) -> Result<()> {
        let text = self.text(graphics, text_box, scale)?;
        let cursor = text.cursor(self.edit.cursor_utf16());
        let step = if down {
            cursor.height()
        } else {
            -cursor.height()
        };
        let target = Point {
            x: cursor.left,
            y: cursor.center().y + step,
        };
        self.go_to(&text, text_box, scale, target, select);
        Ok(())
    }

    pub fn show_cursor(&mut self, graphics: &Graphics, text_box: Rect, scale: f32) -> Result<()> {
        let text = self.text(graphics, text_box, scale)?;
        self.scroll_to_cursor(&text, text_box, scale);
        Ok(())
    }

    /// Scrolls just enough to see the cursor.
    fn scroll_to_cursor(&mut self, text: &Text, text_box: Rect, scale: f32) {
        let cursor = text.cursor(self.edit.cursor_utf16());
        let room = text_box.height() - 2 * scaled(TEXT_PADDING, scale);
        self.scroll = self.scroll.max(cursor.bottom - room).min(cursor.top);
        self.keep_scroll(text, text_box, scale);
    }

    /// Never leaves more empty space below the text than there has to be.
    fn keep_scroll(&mut self, text: &Text, text_box: Rect, scale: f32) {
        let room = text_box.height() - 2 * scaled(TEXT_PADDING, scale);
        self.scroll = self.scroll.min(text.height - room).max(0);
    }

    pub fn scroll_by(
        &mut self,
        graphics: &Graphics,
        text_box: Rect,
        scale: f32,
        by: i32,
    ) -> Result<()> {
        let text = self.text(graphics, text_box, scale)?;
        self.scroll += by;
        self.keep_scroll(&text, text_box, scale);
        Ok(())
    }

    pub fn draw(
        &self,
        canvas: &Canvas,
        graphics: &Graphics,
        layout: &PanelLayout,
        hovered: Option<Rect>,
        theme: &Theme,
    ) -> Result<()> {
        let area = layout.parts.card;
        canvas.fill(area, theme.surface)?;
        let edge = Rect::new(area.left, area.top, area.left + 1, area.bottom);
        canvas.fill(edge, theme.border)?;
        let percent = match &self.content {
            Content::Downloading(download) => download.percent(),
            _ => 0,
        };
        layout.parts.draw_parts(canvas, percent, hovered, theme)?;
        match layout.text_box {
            Some(text_box) => self.draw_text(canvas, graphics, text_box, layout.parts.scale, theme),
            None => Ok(()),
        }
    }

    fn draw_text(
        &self,
        canvas: &Canvas,
        graphics: &Graphics,
        text_box: Rect,
        scale: f32,
        theme: &Theme,
    ) -> Result<()> {
        let edge = if self.is_typing {
            theme.accent
        } else {
            theme.border
        };
        canvas.fill(text_box, edge)?;
        let inside = text_box.expand(-1);
        canvas.fill(inside, theme.surface)?;
        let text = self.text(graphics, text_box, scale)?;
        let corner = self.text_corner(text_box, scale);
        canvas.clip(inside);
        let drawn = (|| {
            let selected = self.edit.selected_utf16();
            if !selected.is_empty() {
                let back = Color::new(theme.accent.rgb, TEXT_SELECTION_ALPHA);
                for area in text.selection(selected) {
                    canvas.fill(area.offset(corner.x, corner.y), back)?;
                }
            }
            canvas.draw_text(&text, corner, theme.text)?;
            if self.is_typing {
                let cursor = text.cursor(self.edit.cursor_utf16());
                canvas.outline(cursor.offset(corner.x, corner.y), scale, theme.accent)?;
            }
            Ok(())
        })();
        canvas.unclip();
        drawn
    }
}

/// Adds a row that can be ticked.
fn add_language(
    parts: &mut Builder<Action>,
    row: usize,
    &(language, size, is_ticked): &(Language, usize, bool),
) -> Result<()> {
    let area = Rect::new(
        parts.left,
        parts.y,
        parts.right,
        parts.y + parts.px(ROW_HEIGHT),
    );
    let middle = area.center().y;
    parts.y = area.bottom;

    let tick_size = parts.px(TICK_SIZE);
    let tick_top = middle - tick_size / 2;
    let tick = Rect::new(
        area.left,
        tick_top,
        area.left + tick_size,
        tick_top + tick_size,
    );
    parts.layout.ticks.push((tick, is_ticked));
    parts.layout.actions.push((area, Action::Toggle(row)));

    let name = parts.small_text(language.name())?;
    let name_at = Point {
        x: tick.right + parts.px(TICK_GAP),
        y: middle - name.height / 2,
    };
    parts.put(name, name_at, parts.theme.text);
    // Nothing to download for a language that is already there.
    if size > 0 {
        let size = parts.small_text(&megabytes(size))?;
        let size_at = Point {
            x: area.right - size.width,
            y: middle - size.height / 2,
        };
        parts.put(size, size_at, parts.theme.muted);
    }
    Ok(())
}

fn download_button(engine_size: usize, choices: &[(Language, usize, bool)]) -> NewButton<Action> {
    let mut size = engine_size;
    let mut languages = Vec::new();
    for &(language, language_size, is_ticked) in choices {
        if is_ticked {
            size += language_size;
            languages.push(language);
        }
    }
    if languages.is_empty() {
        return NewButton::disabled("Tải");
    }
    let text = format!("Tải {}", megabytes(size));
    NewButton::main(text, Action::Download(languages))
}

/// Checks every file, which is too slow for the thread of the windows.
pub fn language_choices(folder: &Path) -> Content {
    let installed = files::installed(folder);
    let engine_size = files::download_size(folder, &[]);
    let offered = offered_languages(&installed, &files::present(folder));
    let with_size = |(language, is_ticked)| {
        let size = files::download_size(folder, &[language]) - engine_size;
        (language, size, is_ticked)
    };
    Content::Languages {
        is_first: installed.is_empty(),
        engine_size,
        choices: offered.into_iter().map(with_size).collect(),
    }
}

/// The languages to choose from, and whether they start out ticked. `present` are
/// those whose data is there, even if the engine is not.
fn offered_languages(installed: &[Language], present: &[Language]) -> Vec<(Language, bool)> {
    let mut offered = Language::ALL.to_vec();
    if !installed.is_empty() {
        offered.retain(|language| !installed.contains(language));
        return offered
            .into_iter()
            .map(|language| (language, true))
            .collect();
    }
    let ticked = if present.is_empty() {
        &FIRST_LANGUAGES
    } else {
        present
    };
    let with_tick = |language| (language, ticked.contains(&language));
    offered.into_iter().map(with_tick).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::colors::{DARK, LIGHT};
    use crate::config::layout::editor::MIN_HEIGHT;
    use crate::config::layout::toolbar as toolbar_size;
    use crate::image::Image;
    use crate::ocr::reading::Cell;
    use crate::platform::{png, process};
    use crate::ui::toolbar;

    const CHOICES: [(Language, usize, bool); 3] = [
        (Language::Vietnamese, 400_000, true),
        (Language::English, 2_000_000, true),
        (Language::Japanese, 1_500_000, false),
    ];

    fn panel(content: Content) -> TextPanel {
        TextPanel {
            content,
            ..TextPanel::new()
        }
    }

    fn languages(is_first: bool) -> TextPanel {
        panel(Content::Languages {
            is_first,
            engine_size: if is_first { 1_900_000 } else { 0 },
            choices: CHOICES[if is_first { 0 } else { 2 }..].to_vec(),
        })
    }

    fn with_text(text: &str, languages: &[Language], is_partial: bool) -> TextPanel {
        with_text_of_height(30, text, languages, is_partial)
    }

    fn with_text_of_height(
        height: i32,
        text: &str,
        languages: &[Language],
        is_partial: bool,
    ) -> TextPanel {
        let cell = |line: &str| {
            vec![Cell {
                text: line.into(),
                area: Rect::new(0, 0, 10, height),
            }]
        };
        let reading = Reading {
            lines: text.lines().map(cell).collect(),
        };
        let mut panel = TextPanel::new();
        panel.start_reading(is_partial);
        panel.finish_reading(Ok(reading), languages.to_vec(), Point::default());
        panel
    }

    fn all() -> Vec<TextPanel> {
        let download = Download::start_with(Vec::new(), |_, _| Ok(()));
        vec![
            languages(true),
            languages(false),
            panel(Content::Downloading(download)),
            panel(Content::DownloadFailed(vec![Language::Japanese])),
            panel(Content::Reading),
            with_text(
                "Mã đơn\tTổng tiền\n#1001\t2.490.000 đ",
                &Language::ALL[..2],
                true,
            ),
            with_text(
                &"注文番号 1002 の支払いエラーを確認してください。\n".repeat(30),
                &[Language::Japanese],
                true,
            ),
            with_text("Hello", &Language::ALL, false),
            TextPanel {
                is_partial: true,
                ..panel(Content::NothingFound)
            },
            panel(Content::TooLarge),
            TextPanel {
                is_partial: true,
                ..panel(Content::ReadFailed)
            },
            with_text_of_height(9, "合計 12,490円", &[Language::Japanese], true),
        ]
    }

    /// The least room for the panel in the smallest editor.
    fn smallest(scale: f32) -> Rect {
        let px = |size| scaled(size, scale);
        let middle = toolbar::Layout::new(
            px(toolbar_size::MIN_WIDTH),
            px(MIN_HEIGHT),
            scale,
            true,
            true,
        )
        .middle;
        Rect::new(
            middle.right - px(NARROWEST),
            middle.top,
            middle.right,
            middle.bottom,
        )
    }

    #[test]
    fn everything_fits_and_no_buttons_overlap() {
        let graphics = Graphics::new().unwrap();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let area = smallest(scale);
            for (i, panel) in all().iter().enumerate() {
                let l = panel.layout(&graphics, area, scale, &LIGHT).unwrap();
                let texts = l.parts.texts.iter().map(|(text, at, _)| {
                    Rect::new(at.x, at.y, at.x + text.width, at.y + text.height)
                });
                let solid: Vec<Rect> = l
                    .parts
                    .buttons
                    .iter()
                    .map(|b| b.area)
                    .chain([l.parts.close])
                    .chain(l.text_box)
                    .collect();
                let parts: Vec<Rect> = texts
                    .chain(solid.iter().copied())
                    .chain(l.parts.ticks.iter().map(|(area, _)| *area))
                    .chain(l.parts.progress.map(|(_, bar)| bar))
                    .collect();
                for part in &parts {
                    assert_eq!(part.intersect(&area), Some(*part), "panel {i} at {scale}");
                }
                for area in &solid {
                    let covered = parts.iter().filter(|p| p.intersect(area).is_some());
                    assert_eq!(covered.count(), 1, "panel {i} at {scale}: {area:?}");
                }
                if let Some(text_box) = l.text_box {
                    let line = graphics.text("A", FONT_SIZE * scale).unwrap().height;
                    assert!(text_box.height() > line, "panel {i} at {scale}");
                }
            }
        }
    }

    #[test]
    fn buttons_answer_where_they_are_drawn() {
        let graphics = Graphics::new().unwrap();
        let area = smallest(1.5);
        let answers = |panel: &TextPanel| -> Vec<Action> {
            let l = panel.layout(&graphics, area, 1.5, &LIGHT).unwrap().parts;
            assert_eq!(l.hit(l.close.center()).unwrap().1, Action::Close);
            l.buttons
                .iter()
                .map(|b| l.hit(b.area.center()).unwrap().1.clone())
                .collect()
        };
        let all = all();
        let download = Action::Download(vec![Language::Vietnamese, Language::English]);
        assert_eq!(answers(&all[0]), [download, Action::Later]);
        let again = Action::Download(vec![Language::Japanese]);
        assert_eq!(answers(&all[3]), [again, Action::Later]);
        assert_eq!(answers(&all[4]), []);
        let more = [Action::AddLanguages, Action::WholeImage, Action::Copy];
        assert_eq!(answers(&all[5]), more);
        // All languages are there, and the whole picture is read.
        assert_eq!(answers(&all[7]), [Action::Copy]);
        assert_eq!(answers(&all[10]), [Action::Retry, Action::WholeImage]);
    }

    #[test]
    fn the_download_button_shows_the_ticked_total() {
        let graphics = Graphics::new().unwrap();
        let mut panel = languages(true);
        let mut click = |rows: &[usize]| {
            let layout = |panel: &TextPanel| {
                let layout = panel.layout(&graphics, smallest(1.0), 1.0, &LIGHT);
                layout.unwrap().parts
            };
            for &row in rows {
                let l = layout(&panel);
                let (_, action) = l.hit(l.ticks[row].0.center()).unwrap();
                assert_eq!(*action, Action::Toggle(row));
                panel.toggle(row);
            }
            let l = layout(&panel);
            let answer = l.hit(l.buttons[0].area.center()).map(|(_, a)| a.clone());
            (l.buttons[0].text.clone(), answer)
        };
        assert_eq!(click(&[]).0, "Tải 4,3 MB");
        assert_eq!(click(&[2]).0, "Tải 5,8 MB");
        assert_eq!(click(&[2, 0]).0, "Tải 3,9 MB");
        assert_eq!(click(&[1]), ("Tải".into(), None));
        let only_japanese = Action::Download(vec![Language::Japanese]);
        assert_eq!(click(&[2]).1, Some(only_japanese));
    }

    #[test]
    fn doubtful_japanese_adds_a_warning() {
        let graphics = Graphics::new().unwrap();
        let has_warning = |height: i32, text: &str| {
            let panel = with_text_of_height(height, text, &Language::ALL, false);
            let l = panel.layout(&graphics, smallest(1.0), 1.0, &LIGHT).unwrap();
            let mut colors = l.parts.texts.iter().map(|(_, _, color)| color.rgb);
            colors.any(|rgb| rgb == LIGHT.warning.rgb)
        };
        assert!(has_warning(30, "合計 12,490円"));
        assert!(!has_warning(30, "合計"));
        assert!(!has_warning(30, "Tổng 12.490 đ"));
        // Small Japanese is doubtful even without numbers.
        assert!(has_warning(9, "合計"));
        assert!(!has_warning(9, "Tổng 12.490 đ"));
    }

    #[test]
    fn long_text_scrolls_and_keeps_the_cursor_visible() {
        let graphics = Graphics::new().unwrap();
        let mut panel = with_text(&"một dòng chữ\n".repeat(60), &Language::ALL, false);
        let area = smallest(1.5);
        let text_box = panel.layout(&graphics, area, 1.5, &LIGHT).unwrap().text_box;
        let text_box = text_box.unwrap();
        let is_visible = |panel: &TextPanel| {
            let corner = panel.text_corner(text_box, 1.5);
            let text = panel.text(&graphics, text_box, 1.5).unwrap();
            let cursor = text.cursor(panel.edit.cursor_utf16());
            let cursor = cursor.offset(corner.x, corner.y);
            cursor.top >= text_box.top && cursor.bottom <= text_box.bottom
        };
        assert!(panel.scroll == 0 && is_visible(&panel));
        panel.edit.select_all();
        panel.show_cursor(&graphics, text_box, 1.5).unwrap();
        assert!(panel.scroll > 0 && is_visible(&panel));
        let end = panel.scroll;
        panel.scroll_by(&graphics, text_box, 1.5, 10_000).unwrap();
        // The box around the text is rounded up.
        assert!(panel.scroll - end <= 1, "{} {end}", panel.scroll);
        for _ in 0..5 {
            let moved = panel.change_line(&graphics, text_box, 1.5, false, false);
            moved.unwrap();
            assert!(is_visible(&panel));
        }
        panel.scroll_by(&graphics, text_box, 1.5, -10_000).unwrap();
        assert_eq!(panel.scroll, 0);
    }

    #[test]
    fn only_found_text_is_offered_for_copying() {
        let finish = |result| {
            let mut panel = TextPanel::new();
            let text = panel.finish_reading(result, vec![Language::English], Point::default());
            (text, panel.content)
        };
        let (text, content) = finish(Ok(Reading::default()));
        assert!(text.is_none() && matches!(content, Content::NothingFound));
        let (text, content) = finish(Err(Failure::TooLarge));
        assert!(text.is_none() && matches!(content, Content::TooLarge));
        let (text, content) = finish(Err(Failure::Engine));
        assert!(text.is_none() && matches!(content, Content::ReadFailed));

        let mut panel = with_text("a\nb", &Language::ALL, false);
        assert!(panel.has_text() && !panel.is_copied());
        panel.mark_copied();
        assert!(panel.is_copied());
        panel.edit.insert("x");
        assert!(!panel.is_copied());
        panel.start_reading(false);
        assert!(panel.edit.text().is_empty() && panel.found.is_empty());
    }

    #[test]
    fn the_first_time_offers_all_languages() {
        let ticked = |installed: &[Language], present: &[Language]| {
            let offered = offered_languages(installed, present);
            offered
                .into_iter()
                .map(|(language, is_ticked)| (language.code(), is_ticked))
                .collect::<Vec<_>>()
        };
        use Language::*;
        assert_eq!(
            ticked(&[], &[]),
            [("vie", true), ("eng", true), ("jpn", false)]
        );
        // Only the engine is missing or was replaced by a newer one.
        assert_eq!(
            ticked(&[], &[Japanese]),
            [("vie", false), ("eng", false), ("jpn", true)]
        );
        assert_eq!(
            ticked(&[Vietnamese], &[Vietnamese]),
            [("eng", true), ("jpn", true)]
        );
    }

    /// Saves a picture of every panel as `target/text-panels.png`:
    /// `cargo test -- --ignored pictures_of_text_panels`
    #[test]
    #[ignore]
    fn pictures_of_text_panels() {
        process::init_com();
        const HEIGHT: i32 = 330;
        let graphics = Graphics::new().unwrap();
        let panels = all();
        let sheet = Image {
            width: WIDTH * panels.len() as i32,
            height: HEIGHT * 2,
            pixels: vec![200; (WIDTH * HEIGHT * 8) as usize * panels.len()],
        };
        let sheet = graphics
            .draw_on(&sheet, |canvas| {
                for (row, theme) in [&LIGHT, &DARK].into_iter().enumerate() {
                    for (column, panel) in panels.iter().enumerate() {
                        let area = Rect::new(0, 0, WIDTH, HEIGHT)
                            .offset(column as i32 * WIDTH, row as i32 * HEIGHT);
                        let l = panel.layout(&graphics, area, 1.0, theme)?;
                        panel.draw(canvas, &graphics, &l, None, theme)?;
                    }
                }
                Ok(())
            })
            .unwrap();
        std::fs::write("target/text-panels.png", png::encode(&sheet).unwrap()).unwrap();
    }
}
