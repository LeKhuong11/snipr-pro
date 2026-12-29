//! The card about a new version, in the bottom-right corner.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use super::card;
use super::scaled;
use super::theme;
use crate::config::behavior::{POPUP_VISIBLE_MS, PROGRESS_REDRAW_MS};
use crate::config::colors::{BRAND, Theme, WHITE};
use crate::config::layout::popup::{
    BUTTON_GAP, BUTTON_HEIGHT, CARD_WIDTH, CLOSE_SIZE, MARGIN, SMALL_FONT, TITLE_FONT,
};
use crate::config::layout::update_card::*;
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Frame, Graphics, Text};
use crate::platform::desktop::Monitor;
use crate::platform::window::{Event, Kind, Window, WindowRef};
use crate::update::{Release, VERSION};

pub enum Content {
    Available(Release),
    /// With the percentage done so far.
    Downloading(Release, Arc<AtomicU32>),
    /// Edited images would be lost, so the user decides when to restart.
    RestartNeeded(Release),
    /// The first start of this version.
    Updated,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Close,
    Update,
    Restart,
}

struct Button {
    text: &'static str,
    choice: Choice,
    is_main: bool,
    area: Rect,
}

/// Where everything sits, in window pixels.
struct Layout {
    scale: f32,
    window: Rect,
    card: Rect,
    logo: Rect,
    close: Rect,
    texts: Vec<(Text, Point, Color)>,
    /// The percentage and the bar below it.
    progress: Option<(Point, Rect)>,
    buttons: Vec<Button>,
}

impl Layout {
    fn new(graphics: &Graphics, content: &Content, scale: f32, theme: &Theme) -> Result<Self> {
        let px = |size| scaled(size, scale);
        let (left, top) = (px(MARGIN + PADDING), px(MARGIN + PADDING));
        let right = px(MARGIN + CARD_WIDTH - PADDING);
        let logo = Rect::new(left, top, left + px(LOGO_SIZE), top + px(LOGO_SIZE));
        let close_right = px(MARGIN + CARD_WIDTH - CLOSE_INSET);
        let close_top = px(MARGIN + CLOSE_INSET);
        let close = Rect::new(
            close_right - px(CLOSE_SIZE),
            close_top,
            close_right,
            close_top + px(CLOSE_SIZE),
        );

        let (title, detail) = match content {
            Content::Available(new) => (
                format!("Có bản mới {}", new.version),
                format!("Bạn đang dùng {VERSION}"),
            ),
            Content::Downloading(new, _) => (format!("Đang tải bản {}", new.version), "".into()),
            Content::RestartNeeded(new) => (
                format!("Đã tải xong bản {}", new.version),
                "Mở lại app để dùng".into(),
            ),
            Content::Updated => (
                format!("Đã cập nhật lên {VERSION}"),
                "Bấm Win+Shift+S để chụp".into(),
            ),
            Content::Failed => (
                "Chưa cập nhật được".into(),
                format!("Bạn vẫn đang dùng {VERSION}"),
            ),
        };
        let mut texts = Vec::new();
        let beside_logo = logo.right + px(LOGO_GAP);
        let title = graphics.text(&title, TITLE_FONT * scale)?;
        // An empty line is as high as the percentage that is drawn there later.
        let detail = graphics.text(&detail, SMALL_FONT * scale)?;
        let title_at = Point {
            x: beside_logo,
            y: logo.center().y - (title.height + detail.height) / 2,
        };
        let detail_at = Point {
            x: beside_logo,
            y: title_at.y + title.height,
        };
        let mut y = logo.bottom.max(detail_at.y + detail.height);
        texts.push((title, title_at, theme.text));
        texts.push((detail, detail_at, theme.muted));

        let mut paragraph = |text: &str, x: i32, gap: i32, color: Color| -> Result<i32> {
            let text = graphics.wrapped_text(text, SMALL_FONT * scale, right - x)?;
            let at = Point { x, y: y + px(gap) };
            y = at.y + text.height;
            texts.push((text, at, color));
            Ok(at.y)
        };
        let mut bullets = Vec::new();
        match content {
            Content::Available(new) => {
                for (i, note) in new.notes.iter().enumerate() {
                    let gap = if i == 0 { SECTION_GAP } else { LINE_GAP };
                    bullets.push(paragraph(note, left + px(BULLET_INDENT), gap, theme.text)?);
                }
                let warning = "App sẽ tự mở lại. Ảnh ghim và ảnh gần đây sẽ mất.";
                paragraph(warning, left, SECTION_GAP, theme.muted)?;
            }
            Content::RestartNeeded(_) => {
                let warning =
                    "Có ảnh đã sửa nhưng chưa copy hoặc lưu. Mở lại bây giờ sẽ mất ảnh đó.";
                paragraph(warning, left, SECTION_GAP, theme.warning)?;
            }
            Content::Failed => {
                paragraph("Kiểm tra mạng rồi thử lại.", left, SECTION_GAP, theme.text)?;
            }
            Content::Downloading(..) | Content::Updated => {}
        }
        for y in bullets {
            let dot = graphics.text("•", SMALL_FONT * scale)?;
            texts.push((dot, Point { x: left, y }, theme.text));
        }

        let progress = matches!(content, Content::Downloading(..)).then(|| {
            let top = y + px(SECTION_GAP);
            y = top + px(BAR_HEIGHT);
            (detail_at, Rect::new(left, top, right, y))
        });

        let later = ("Để sau", Choice::Close, false);
        let wanted = match content {
            Content::Available(_) => vec![("Cập nhật", Choice::Update, true), later],
            Content::RestartNeeded(_) => vec![("Mở lại ngay", Choice::Restart, true), later],
            Content::Failed => vec![("Thử lại", Choice::Update, true), later],
            Content::Downloading(..) | Content::Updated => Vec::new(),
        };
        let mut buttons = Vec::new();
        if !wanted.is_empty() {
            let top = y + px(SECTION_GAP);
            y = top + px(BUTTON_HEIGHT);
            let mut button_right = right;
            for (text, choice, is_main) in wanted {
                let width = graphics.text(text, SMALL_FONT * scale)?.width + 2 * px(BUTTON_PADDING);
                buttons.push(Button {
                    text,
                    choice,
                    is_main,
                    area: Rect::new(button_right - width, top, button_right, y),
                });
                button_right -= width + px(BUTTON_GAP);
            }
        }

        let card = Rect::new(
            px(MARGIN),
            px(MARGIN),
            px(MARGIN + CARD_WIDTH),
            y + px(PADDING),
        );
        Ok(Self {
            scale,
            window: Rect::new(0, 0, card.right + px(MARGIN), card.bottom + px(MARGIN)),
            card,
            logo,
            close,
            texts,
            progress,
            buttons,
        })
    }

    /// The button at `p`, by its index; the cross comes after all others.
    fn hit(&self, p: Point) -> Option<usize> {
        self.areas().position(|(area, _)| area.contains(p))
    }

    fn areas(&self) -> impl Iterator<Item = (Rect, Choice)> {
        self.buttons
            .iter()
            .map(|button| (button.area, button.choice))
            .chain([(self.close, Choice::Close)])
    }

    fn draw(
        &self,
        canvas: &Canvas,
        percent: u32,
        hovered: Option<usize>,
        theme: &Theme,
    ) -> Result<()> {
        let scale = self.scale;
        card::draw_back(canvas, self.card, scale, theme)?;
        draw_logo(canvas, self.logo)?;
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
        for (i, button) in self.buttons.iter().enumerate() {
            let look = (button.is_main, hovered == Some(i));
            card::draw_button(canvas, button.area, button.text, look, scale, theme)?;
        }
        let is_hovered = hovered == Some(self.buttons.len());
        card::draw_close(canvas, self.close, is_hovered, scale, theme)
    }
}

/// The same picture as `assets/icon.ico`, on a grid of 32 units.
fn draw_logo(canvas: &Canvas, area: Rect) -> Result<()> {
    const GRID: f32 = 32.0;
    let unit = area.width() as f32 / GRID;
    canvas.fill_rounded(area, 7.0 * unit, Color::new(BRAND, 1.0))?;
    let at = |v: i32| (v as f32 * unit).round() as i32;
    let far = |v: i32| area.width() - at(v);
    let fill = |x0, y0, x1, y1| {
        let part = Rect::new(x0, y0, x1, y1).offset(area.left, area.top);
        canvas.fill(part, WHITE)
    };
    let (outer, inner, end) = (7, 10, 14);
    for (top, bottom) in [(at(outer), at(inner)), (far(inner), far(outer))] {
        fill(at(outer), top, at(end), bottom)?;
        fill(far(end), top, far(outer), bottom)?;
    }
    for (left, right) in [(at(outer), at(inner)), (far(inner), far(outer))] {
        fill(left, at(outer), right, at(end))?;
        fill(left, far(end), right, far(outer))?;
    }
    Ok(())
}

struct State {
    graphics: Rc<Graphics>,
    /// The app's main window, told when this card is done.
    owner: WindowRef,
    choice: Rc<Cell<Choice>>,
    layout: Layout,
    theme: &'static Theme,
    canvas: Option<Canvas>,
    progress: Option<Arc<AtomicU32>>,
    /// The percentage on the screen.
    percent: u32,
    closes_itself: bool,
    hovered: Option<usize>,
    pressed: Option<usize>,
    mouse_inside: bool,
}

pub struct UpdateCard {
    window: Window,
    choice: Rc<Cell<Choice>>,
    is_visible: Cell<bool>,
}

impl UpdateCard {
    /// Creates the card; `set_visible` shows it.
    pub fn new(
        graphics: Rc<Graphics>,
        owner: WindowRef,
        content: &Content,
        monitor: &Monitor,
    ) -> Result<Self> {
        let theme = theme::current();
        let layout = Layout::new(&graphics, content, monitor.scale, theme)?;
        let area = card::corner(layout.window, monitor);
        let choice = Rc::new(Cell::new(Choice::Close));
        let progress = match content {
            Content::Downloading(_, progress) => Some(progress.clone()),
            _ => None,
        };
        let closes_itself = matches!(content, Content::Updated);
        let is_downloading = progress.is_some();
        let mut state = State {
            graphics,
            owner,
            choice: choice.clone(),
            layout,
            theme,
            canvas: None,
            progress,
            percent: 0,
            closes_itself,
            hovered: None,
            pressed: None,
            mouse_inside: false,
        };
        let window = Window::new(Kind::Popup, area, move |window, event| {
            state.on(window, event);
        })?;
        if closes_itself {
            window.handle().start_timer(POPUP_VISIBLE_MS);
        } else if is_downloading {
            window.handle().start_timer(PROGRESS_REDRAW_MS);
        }
        Ok(Self {
            window,
            choice,
            is_visible: Cell::new(false),
        })
    }

    pub fn set_visible(&self, visible: bool) {
        if self.is_visible.replace(visible) == visible {
            return;
        }
        if visible {
            self.window.handle().show_without_focus();
        } else {
            self.window.handle().hide();
        }
    }

    /// What the user picked. Valid once the card says it is closed.
    pub fn choice(&self) -> Choice {
        self.choice.get()
    }

    pub fn is(&self, window: WindowRef) -> bool {
        self.window.handle() == window
    }
}

impl State {
    fn on(&mut self, window: WindowRef, event: Event) {
        match event {
            Event::Paint => match self.paint(window) {
                Ok(Frame::Shown) => {}
                Ok(Frame::DeviceLost) => {
                    self.canvas = None;
                    window.redraw();
                }
                Err(_) => self.close(window, Choice::Close),
            },
            Event::MouseMove(p) => {
                if !self.mouse_inside {
                    self.mouse_inside = true;
                    window.watch_mouse_leave();
                    if self.closes_itself {
                        window.stop_timer();
                    }
                }
                self.hover(window, self.layout.hit(p));
            }
            Event::MouseLeave => {
                self.mouse_inside = false;
                if self.closes_itself {
                    window.start_timer(POPUP_VISIBLE_MS);
                }
                self.hover(window, None);
            }
            Event::LeftDown(p) => self.pressed = self.layout.hit(p),
            Event::LeftUp(p) => {
                let pressed = self.pressed.take();
                let choice = pressed
                    .filter(|_| pressed == self.layout.hit(p))
                    .and_then(|i| self.layout.areas().nth(i));
                if let Some((_, choice)) = choice {
                    self.close(window, choice);
                }
            }
            Event::Timer if self.closes_itself => self.close(window, Choice::Close),
            Event::Timer => {
                let now = self.progress.as_ref().map(|p| p.load(Ordering::Relaxed));
                if let Some(percent) = now.filter(|now| *now != self.percent) {
                    self.percent = percent;
                    window.redraw();
                }
                window.start_timer(PROGRESS_REDRAW_MS);
            }
            _ => {}
        }
    }

    fn hover(&mut self, window: WindowRef, hovered: Option<usize>) {
        if hovered != self.hovered {
            self.hovered = hovered;
            window.redraw();
        }
    }

    fn close(&mut self, window: WindowRef, choice: Choice) {
        self.choice.set(choice);
        window.stop_timer();
        window.hide();
        self.owner.post_popup_closed(window);
    }

    fn paint(&mut self, window: WindowRef) -> Result<Frame> {
        if self.canvas.is_none() {
            let size = self.layout.window;
            let canvas = self
                .graphics
                .transparent_canvas(window, size.width(), size.height())?;
            self.canvas = Some(canvas);
        }
        let Some(canvas) = &self.canvas else {
            return Ok(Frame::DeviceLost);
        };
        canvas.begin();
        canvas.clear();
        let drawn = self
            .layout
            .draw(canvas, self.percent, self.hovered, self.theme);
        let frame = canvas.end();
        drawn.and(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::colors::{DARK, LIGHT};
    use crate::image::Image;
    use crate::platform::{png, process};

    fn all() -> Vec<Content> {
        let release = Release::example(&[
            "Chụp cuộn mượt hơn trên trang dài",
            "Một dòng dài hơn chiều rộng của popup thì phải tự xuống hàng, không bị cắt",
            "Sửa lỗi dán ảnh vào một số app",
        ]);
        vec![
            Content::Available(release.clone()),
            Content::Available(Release::example(&[])),
            Content::Downloading(release.clone(), Arc::new(AtomicU32::new(45))),
            Content::RestartNeeded(release),
            Content::Updated,
            Content::Failed,
        ]
    }

    #[test]
    fn everything_fits_on_the_card_at_common_scales() {
        let graphics = Graphics::new().unwrap();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for content in all() {
                let l = Layout::new(&graphics, &content, scale, &LIGHT).unwrap();
                let texts = l.texts.iter().map(|(text, at, _)| {
                    Rect::new(at.x, at.y, at.x + text.width, at.y + text.height)
                });
                let parts: Vec<Rect> = texts
                    // The place of the percentage is empty until it is drawn.
                    .filter(|text| text.width() > 0)
                    .chain([l.logo])
                    .chain(l.progress.map(|(_, bar)| bar))
                    .chain(l.areas().map(|(area, _)| area))
                    .collect();
                for part in &parts {
                    assert_eq!(part.intersect(&l.card), Some(*part));
                }
                for (area, _) in l.areas() {
                    let covered = parts.iter().filter(|p| p.intersect(&area).is_some());
                    assert_eq!(covered.count(), 1, "something is under a button");
                }
            }
        }
    }

    #[test]
    fn buttons_answer_where_they_are_drawn() {
        let graphics = Graphics::new().unwrap();
        let choice_at = |content: &Content, i: usize| {
            let l = Layout::new(&graphics, content, 1.5, &LIGHT).unwrap();
            let (area, choice) = l.areas().nth(i).unwrap();
            assert_eq!(l.hit(area.center()), Some(i));
            assert_eq!(l.hit(l.logo.center()), None);
            choice
        };
        let all = all();
        assert_eq!(choice_at(&all[0], 0), Choice::Update);
        assert_eq!(choice_at(&all[0], 1), Choice::Close);
        assert_eq!(choice_at(&all[2], 0), Choice::Close);
        assert_eq!(choice_at(&all[3], 0), Choice::Restart);
        assert_eq!(choice_at(&all[5], 0), Choice::Update);
    }

    /// Saves a picture of every card as `target/update-cards.png`:
    /// `cargo test -- --ignored pictures_of_update_cards`
    #[test]
    #[ignore]
    fn pictures_of_update_cards() {
        process::init_com();
        const SCALE: f32 = 1.0;
        let graphics = Graphics::new().unwrap();
        let (width, height) = (344, 280);
        let contents = all();
        let sheet = Image {
            width: width * contents.len() as i32,
            height: height * 2,
            pixels: vec![200; (width * height * 8) as usize * contents.len()],
        };
        let sheet = graphics
            .draw_on(&sheet, |canvas| {
                for (row, theme) in [&LIGHT, &DARK].into_iter().enumerate() {
                    for (column, content) in contents.iter().enumerate() {
                        let layout = Layout::new(&graphics, content, SCALE, theme)?;
                        canvas.place(
                            1.0,
                            (column as i32 * width) as f32,
                            (row as i32 * height) as f32,
                        );
                        layout.draw(canvas, 45, None, theme)?;
                    }
                }
                Ok(())
            })
            .unwrap();
        std::fs::write("target/update-cards.png", png::encode(&sheet).unwrap()).unwrap();
    }
}
