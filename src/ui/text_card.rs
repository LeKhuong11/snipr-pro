//! The card about reading text from a picture, in the bottom-right corner.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use super::card::layout::{Builder, Layout, NewButton};
use super::card::window::{CardWindow, Timing};
use super::theme;
use crate::config::behavior::TEXT_CARD_VISIBLE_MS;
use crate::config::colors::Theme;
use crate::config::layout::popup::BUTTON_GAP;
use crate::config::layout::text_card::*;
use crate::config::layout::update_card::LINE_GAP;
use crate::geometry::{Point, Rect};
use crate::ocr::Language;
use crate::ocr::files::megabytes;
use crate::ocr::reading::has_doubtful_numbers;
use crate::platform::Result;
use crate::platform::d2d::{Graphics, Text};
use crate::platform::desktop::Monitor;
use crate::platform::window::WindowRef;

const EXCERPT_LINES: usize = 3;
/// More than fits on the card, so longer lines need not be measured.
const EXCERPT_CHARS: usize = 150;

pub enum Content {
    Languages {
        is_first: bool,
        /// In bytes; 0 when the engine is already there.
        engine_size: usize,
        /// With the size of the download and whether it is ticked.
        choices: Vec<(Language, usize, bool)>,
    },
    /// With the percentage done so far.
    Downloading(Arc<AtomicU32>),
    /// With the languages that were wanted.
    DownloadFailed(Vec<Language>),
    Reading,
    Copied {
        text: String,
        /// Those that were used to read it.
        languages: Vec<Language>,
    },
    NothingFound,
    TooLarge,
    ReadFailed,
}

impl Content {
    fn toggle(&mut self, row: usize) {
        if let Self::Languages { choices, .. } = self
            && let Some((_, _, is_ticked)) = choices.get_mut(row)
        {
            *is_ticked = !*is_ticked;
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Languages { is_first: true, .. } => "Tải bộ đọc chữ",
            Self::Languages { .. } => "Thêm ngôn ngữ",
            Self::Downloading(_) => "Đang tải bộ đọc chữ",
            Self::DownloadFailed(_) => "Chưa tải được bộ đọc chữ",
            Self::Reading => "Đang đọc chữ…",
            Self::Copied { .. } => "Đã copy chữ",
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
            Self::NothingFound => Some("Clipboard được giữ nguyên. Thử chọn vùng rộng hơn."),
            Self::TooLarge => Some("Mở ảnh rồi kéo một vùng nhỏ hơn."),
            Self::ReadFailed => Some("Clipboard được giữ nguyên."),
            Self::Downloading(_) | Self::Reading | Self::Copied { .. } => None,
        }
    }

    /// From right to left.
    fn buttons(&self) -> Vec<NewButton<Action>> {
        let main = |text: &str, choice| NewButton::main(text, Action::Choose(choice));
        let plain = |text: &str, choice| NewButton::plain(text, Action::Choose(choice));
        match self {
            Self::Languages {
                engine_size,
                choices,
                ..
            } => vec![
                download_button(*engine_size, choices),
                plain("Để sau", Choice::Close),
            ],
            Self::DownloadFailed(languages) => {
                vec![main("Thử lại", Choice::Download(languages.clone()))]
            }
            Self::ReadFailed => vec![main("Thử lại", Choice::Retry)],
            Self::TooLarge => vec![main("Mở ảnh", Choice::Edit)],
            Self::Copied { languages, .. } => {
                let mut buttons = vec![plain("Xem và sửa", Choice::Edit)];
                if languages.len() < Language::ALL.len() {
                    buttons.insert(0, plain("Thêm ngôn ngữ", Choice::AddLanguages));
                }
                buttons
            }
            Self::Downloading(_) | Self::Reading | Self::NothingFound => Vec::new(),
        }
    }

    fn timing(&self) -> Timing {
        match self {
            Self::Downloading(progress) => Timing::Follows(progress.clone()),
            Self::Copied { .. } | Self::NothingFound | Self::TooLarge => {
                Timing::Closes(TEXT_CARD_VISIBLE_MS)
            }
            _ => Timing::Stays,
        }
    }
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
    let choice = Action::Choose(Choice::Download(languages));
    NewButton::main(format!("Tải {}", megabytes(size)), choice)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Close,
    Download(Vec<Language>),
    /// Read the picture again.
    Retry,
    /// Open the picture.
    Edit,
    AddLanguages,
}

/// What a click does.
#[derive(Clone, Debug, PartialEq)]
enum Action {
    Choose(Choice),
    /// Ticks or unticks a language, by its row.
    Toggle(usize),
}

fn layout(
    graphics: &Graphics,
    content: &Content,
    scale: f32,
    theme: &Theme,
) -> Result<Layout<Action>> {
    let mut card = Builder::new(graphics, CARD_WIDTH, scale, theme);
    let (left, line_gap) = (card.left, card.px(LINE_GAP));

    let title = card.title(content.title())?;
    let title_right = left + title.width;
    card.y += title.height;
    let title_at = Point {
        x: left,
        y: card.top,
    };
    card.put(title, title_at, theme.text);

    if let Some(message) = content.message() {
        card.y = card.y.max(card.layout.close.bottom);
        card.paragraph(message, left, line_gap, theme.muted)?;
    }
    match content {
        Content::Languages { choices, .. } => {
            card.y += line_gap;
            for (row, choice) in choices.iter().enumerate() {
                add_language(&mut card, row, choice)?;
            }
        }
        Content::Downloading(_) => {
            let text_at = Point {
                x: left,
                y: card.y + line_gap,
            };
            card.y = text_at.y + card.small_text("0%")?.height;
            card.progress(text_at, line_gap);
        }
        Content::Copied { text, languages } => {
            add_language_names(&mut card, title_right, languages)?;
            card.y = card.y.max(card.layout.close.bottom) + line_gap;
            add_excerpt(&mut card, text)?;
            if has_doubtful_numbers(text) {
                let warning = "Có số trong chữ Nhật, nên kiểm tra lại.";
                card.paragraph(warning, left, card.px(BUTTON_GAP), theme.warning)?;
            }
        }
        _ => {}
    }
    card.buttons(content.buttons())?;
    Ok(card.finish(Action::Choose(Choice::Close)))
}

/// Adds a row that can be ticked.
fn add_language(
    card: &mut Builder<Action>,
    row: usize,
    &(language, size, is_ticked): &(Language, usize, bool),
) -> Result<()> {
    let area = Rect::new(card.left, card.y, card.right, card.y + card.px(ROW_HEIGHT));
    let middle = area.center().y;
    card.y = area.bottom;

    let tick_size = card.px(TICK_SIZE);
    let tick_top = middle - tick_size / 2;
    let tick = Rect::new(
        area.left,
        tick_top,
        area.left + tick_size,
        tick_top + tick_size,
    );
    card.layout.ticks.push((tick, is_ticked));
    card.layout.actions.push((area, Action::Toggle(row)));

    let name = card.small_text(language.name())?;
    let name_at = Point {
        x: tick.right + card.px(TICK_GAP),
        y: middle - name.height / 2,
    };
    card.put(name, name_at, card.theme.text);
    // Nothing to download for a language that is already there.
    if size > 0 {
        let size = card.small_text(&megabytes(size))?;
        let size_at = Point {
            x: area.right - size.width,
            y: middle - size.height / 2,
        };
        card.put(size, size_at, card.theme.muted);
    }
    Ok(())
}

/// Adds the languages behind the title.
fn add_language_names(
    card: &mut Builder<Action>,
    title_right: i32,
    languages: &[Language],
) -> Result<()> {
    let names: Vec<_> = languages.iter().map(|language| language.name()).collect();
    let names = card.small_text(&format!("·  {}", names.join(", ")))?;
    let at = Point {
        x: title_right + card.px(TITLE_GAP),
        // The smaller letters stand on the same line as the title.
        y: card.y - names.height - card.px(1),
    };
    card.put(names, at, card.theme.muted);
    Ok(())
}

/// Adds the first lines of `text`; a click on them opens the picture.
fn add_excerpt(card: &mut Builder<Action>, text: &str) -> Result<()> {
    let (top, padding) = (card.y, card.px(EXCERPT_PADDING));
    let left = card.left + padding;
    card.y += padding;
    for line in excerpt_lines(text) {
        let line = shortened(card, &line, card.right - padding - left)?;
        let at = Point { x: left, y: card.y };
        card.y += line.height;
        card.put(line, at, card.theme.text);
    }
    card.y += padding;
    let area = Rect::new(card.left, top, card.right, card.y);
    card.layout.panel = Some(area);
    card.layout
        .actions
        .push((area, Action::Choose(Choice::Edit)));
    Ok(())
}

fn excerpt_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .take(EXCERPT_LINES)
        .map(|line| line.replace('\t', "   "))
        .collect()
}

/// `line`, cut so that it is at most `width` pixels wide.
fn shortened(card: &Builder<Action>, line: &str, width: i32) -> Result<Text> {
    let mut kept: String = line.chars().take(EXCERPT_CHARS).collect();
    if kept.len() == line.len() {
        let text = card.small_text(line)?;
        if text.width <= width {
            return Ok(text);
        }
    }
    loop {
        let text = card.small_text(&format!("{}…", kept.trim_end()))?;
        if text.width <= width || kept.pop().is_none() {
            return Ok(text);
        }
    }
}

pub struct TextCard {
    window: CardWindow<Action>,
}

impl TextCard {
    pub fn show(
        graphics: Rc<Graphics>,
        owner: WindowRef,
        mut content: Content,
        monitor: &Monitor,
    ) -> Result<Self> {
        let (theme, scale) = (theme::current(), monitor.scale);
        let look = (layout(&graphics, &content, scale, theme)?, theme);
        let timing = content.timing();
        let change = {
            let graphics = graphics.clone();
            move |action: &Action| match action {
                Action::Toggle(row) => {
                    content.toggle(*row);
                    Some(layout(&graphics, &content, scale, theme))
                }
                Action::Choose(_) => None,
            }
        };
        let window = CardWindow::new(graphics, owner, monitor, look, timing, change)?;
        window.handle().show_without_focus();
        Ok(Self { window })
    }

    /// What the user picked. `None` while the card is open.
    pub fn choice(&self) -> Option<Choice> {
        match self.window.choice()? {
            Action::Choose(choice) => Some(choice),
            Action::Toggle(_) => None,
        }
    }

    pub fn is(&self, window: WindowRef) -> bool {
        self.window.handle() == window
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::colors::{DARK, LIGHT};
    use crate::image::Image;
    use crate::platform::d2d::Color;
    use crate::platform::{png, process};

    const CHOICES: [(Language, usize, bool); 3] = [
        (Language::Vietnamese, 400_000, true),
        (Language::English, 2_000_000, true),
        (Language::Japanese, 1_500_000, false),
    ];

    fn languages(is_first: bool) -> Content {
        Content::Languages {
            is_first,
            engine_size: if is_first { 1_900_000 } else { 0 },
            choices: CHOICES[if is_first { 0 } else { 2 }..].to_vec(),
        }
    }

    fn copied(text: &str, languages: &[Language]) -> Content {
        Content::Copied {
            text: text.into(),
            languages: languages.to_vec(),
        }
    }

    fn all() -> Vec<Content> {
        vec![
            languages(true),
            languages(false),
            Content::Downloading(Arc::new(AtomicU32::new(45))),
            Content::DownloadFailed(vec![Language::Japanese]),
            Content::Reading,
            copied(
                "Mã đơn\tKhách hàng\tTổng tiền\n#1001\tKhách hàng 1\t2.490.000 đ",
                &Language::ALL[..2],
            ),
            copied(
                &"注文番号 1002 の支払いエラーを確認してください。合計\t12,490円\n".repeat(5),
                &Language::ALL,
            ),
            Content::NothingFound,
            Content::TooLarge,
            Content::ReadFailed,
        ]
    }

    fn light(graphics: &Graphics, content: &Content, scale: f32) -> Layout<Action> {
        layout(graphics, content, scale, &LIGHT).unwrap()
    }

    fn area_of((text, at, _): &(Text, Point, Color)) -> Rect {
        Rect::new(at.x, at.y, at.x + text.width, at.y + text.height)
    }

    #[test]
    fn everything_fits_on_the_card_at_common_scales() {
        let graphics = Graphics::new().unwrap();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for content in all() {
                let l = light(&graphics, &content, scale);
                let texts: Vec<Rect> = l.texts.iter().map(area_of).collect();
                let buttons = l.buttons.iter().map(|button| button.area);
                let solid: Vec<Rect> = buttons.chain([l.close]).collect();
                let parts = texts.iter().chain(&solid).copied();
                let parts: Vec<Rect> = parts
                    .chain(l.progress.map(|(_, bar)| bar))
                    .chain(l.panel)
                    .chain(l.ticks.iter().map(|(area, _)| *area))
                    .collect();
                for part in &parts {
                    assert_eq!(part.intersect(&l.card), Some(*part));
                }
                for area in &solid {
                    let covered = parts.iter().filter(|p| p.intersect(area).is_some());
                    assert_eq!(covered.count(), 1, "something is under a button");
                }
                for (i, text) in texts.iter().enumerate() {
                    let covers = |other: &Rect| other.intersect(text).is_some();
                    assert!(!texts[i + 1..].iter().any(covers), "texts overlap");
                }
            }
        }
    }

    #[test]
    fn buttons_answer_where_they_are_drawn() {
        let graphics = Graphics::new().unwrap();
        let choices = |content: &Content| {
            let l = light(&graphics, content, 1.5);
            assert_eq!(
                l.hit(l.close.center()).unwrap().1,
                Action::Choose(Choice::Close)
            );
            assert_eq!(
                l.hit(Point {
                    x: l.card.left + 2,
                    y: l.card.top + 2
                }),
                None
            );
            let answers = l
                .buttons
                .iter()
                .map(|b| l.hit(b.area.center()).unwrap().1.clone());
            answers.collect::<Vec<_>>()
        };
        let download = Choice::Download(vec![Language::Vietnamese, Language::English]);
        let choose =
            |list: &[Choice]| -> Vec<_> { list.iter().cloned().map(Action::Choose).collect() };
        let all = all();
        assert_eq!(choices(&all[0]), choose(&[download, Choice::Close]));
        assert_eq!(choices(&all[2]), []);
        let again = Choice::Download(vec![Language::Japanese]);
        assert_eq!(choices(&all[3]), choose(&[again]));
        assert_eq!(choices(&all[4]), []);
        assert_eq!(
            choices(&all[5]),
            choose(&[Choice::AddLanguages, Choice::Edit])
        );
        // All languages are there already.
        assert_eq!(choices(&all[6]), choose(&[Choice::Edit]));
        assert_eq!(choices(&all[7]), []);
        assert_eq!(choices(&all[8]), choose(&[Choice::Edit]));
        assert_eq!(choices(&all[9]), choose(&[Choice::Retry]));
        let l = light(&graphics, &all[5], 1.0);
        let excerpt = l.panel.unwrap().center();
        assert_eq!(l.hit(excerpt).unwrap().1, Action::Choose(Choice::Edit));
    }

    #[test]
    fn the_download_button_shows_the_ticked_total() {
        let graphics = Graphics::new().unwrap();
        let mut content = languages(true);
        let mut click = |rows: &[usize]| {
            for &row in rows {
                let l = light(&graphics, &content, 1.0);
                let (_, action) = l.hit(l.ticks[row].0.center()).unwrap();
                assert_eq!(*action, Action::Toggle(row));
                content.toggle(row);
            }
            let l = light(&graphics, &content, 1.0);
            let answer = l
                .hit(l.buttons[0].area.center())
                .map(|(_, action)| action.clone());
            (l.buttons[0].text.clone(), answer)
        };
        assert_eq!(click(&[]).0, "Tải 4,3 MB");
        assert_eq!(click(&[2]).0, "Tải 5,8 MB");
        assert_eq!(click(&[2, 0]).0, "Tải 3,9 MB");
        assert_eq!(click(&[1]), ("Tải".into(), None));
        let only_japanese = Choice::Download(vec![Language::Japanese]);
        assert_eq!(click(&[2]).1, Some(Action::Choose(only_japanese)));
    }

    #[test]
    fn japanese_numbers_add_a_warning() {
        let graphics = Graphics::new().unwrap();
        let has_warning = |text: &str| {
            let l = light(&graphics, &copied(text, &Language::ALL), 1.0);
            l.texts
                .iter()
                .any(|(_, _, color)| color.rgb == LIGHT.warning.rgb)
        };
        assert!(has_warning("合計 12,490円"));
        assert!(!has_warning("合計"));
        assert!(!has_warning("Tổng 12.490 đ"));
    }

    #[test]
    fn the_excerpt_has_whole_lines() {
        let graphics = Graphics::new().unwrap();
        let line = format!("{}\t{}\n", "Một ô rất dài ".repeat(20), "W".repeat(300));
        for scale in [1.0, 1.5] {
            let l = light(&graphics, &copied(&line.repeat(10), &Language::ALL), scale);
            let excerpt = l.panel.unwrap();
            let lines = l.texts.iter().map(area_of);
            let lines: Vec<Rect> = lines.filter(|t| t.intersect(&excerpt).is_some()).collect();
            assert_eq!(lines.len(), 3);
            for line in lines {
                assert_eq!(line.intersect(&excerpt), Some(line));
            }
        }
        assert_eq!(excerpt_lines("a\tb\n\nc\n"), ["a   b", "c"]);
    }

    /// Saves a picture of every card as `target/text-cards.png`:
    /// `cargo test -- --ignored pictures_of_text_cards`
    #[test]
    #[ignore]
    fn pictures_of_text_cards() {
        process::init_com();
        const SCALE: f32 = 1.0;
        const COLUMNS: usize = 5;
        let graphics = Graphics::new().unwrap();
        let (width, height) = (386, 230);
        let contents = all();
        let rows = contents.len().div_ceil(COLUMNS);
        let sheet = Image {
            width: width * COLUMNS as i32,
            height: height * 2 * rows as i32,
            pixels: vec![200; (width * height * 8) as usize * COLUMNS * rows],
        };
        let sheet = graphics
            .draw_on(&sheet, |canvas| {
                for (part, theme) in [&LIGHT, &DARK].into_iter().enumerate() {
                    for (i, content) in contents.iter().enumerate() {
                        let card = layout(&graphics, content, SCALE, theme)?;
                        let (x, y) = (i % COLUMNS, i / COLUMNS + part * rows);
                        canvas.place(1.0, (x as i32 * width) as f32, (y as i32 * height) as f32);
                        card.draw(canvas, 45, None, theme)?;
                    }
                }
                Ok(())
            })
            .unwrap();
        std::fs::write("target/text-cards.png", png::encode(&sheet).unwrap()).unwrap();
    }
}
