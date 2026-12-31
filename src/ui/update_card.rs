//! The card about a new version, in the bottom-right corner.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use super::card::layout::{Builder, Layout, NewButton};
use super::card::window::{CardWindow, Timing};
use super::theme;
use crate::config::behavior::POPUP_VISIBLE_MS;
use crate::config::colors::Theme;
use crate::config::layout::update_card::*;
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::d2d::Graphics;
use crate::platform::desktop::Monitor;
use crate::platform::window::WindowRef;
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

impl Content {
    /// The title and the line below it.
    fn heading(&self) -> (String, String) {
        match self {
            Self::Available(new) => (
                format!("Có bản mới {}", new.version),
                format!("Bạn đang dùng {VERSION}"),
            ),
            // The percentage is drawn in the empty line.
            Self::Downloading(new, _) => (format!("Đang tải bản {}", new.version), "".into()),
            Self::RestartNeeded(new) => (
                format!("Đã tải xong bản {}", new.version),
                "Mở lại app để dùng".into(),
            ),
            Self::Updated => (
                format!("Đã cập nhật lên {VERSION}"),
                "Bấm Win+Shift+S để chụp".into(),
            ),
            Self::Failed => (
                "Chưa cập nhật được".into(),
                format!("Bạn vẫn đang dùng {VERSION}"),
            ),
        }
    }

    /// From right to left.
    fn buttons(&self) -> Vec<NewButton<Choice>> {
        let main = match self {
            Self::Available(_) => NewButton::main("Cập nhật", Choice::Update),
            Self::RestartNeeded(_) => NewButton::main("Mở lại ngay", Choice::Restart),
            Self::Failed => NewButton::main("Thử lại", Choice::Update),
            Self::Downloading(..) | Self::Updated => return Vec::new(),
        };
        vec![main, NewButton::plain("Để sau", Choice::Close)]
    }

    fn timing(&self) -> Timing {
        match self {
            Self::Downloading(_, progress) => Timing::Follows(progress.clone()),
            Self::Updated => Timing::Closes(POPUP_VISIBLE_MS),
            _ => Timing::Stays,
        }
    }
}

fn layout(
    graphics: &Graphics,
    content: &Content,
    scale: f32,
    theme: &Theme,
) -> Result<Layout<Choice>> {
    let mut card = Builder::new(graphics, CARD_WIDTH, scale, theme);
    let (left, section_gap) = (card.left, card.px(SECTION_GAP));

    let logo_size = card.px(LOGO_SIZE);
    let logo = Rect::new(left, card.top, left + logo_size, card.top + logo_size);
    card.layout.logo = Some(logo);

    let (title, detail) = content.heading();
    let (title, detail) = (card.title(&title)?, card.small_text(&detail)?);
    let title_at = Point {
        x: logo.right + card.px(LOGO_GAP),
        y: logo.center().y - (title.height + detail.height) / 2,
    };
    let detail_at = Point {
        x: title_at.x,
        y: title_at.y + title.height,
    };
    card.y = logo.bottom.max(detail_at.y + detail.height);
    card.put(title, title_at, theme.text);
    card.put(detail, detail_at, theme.muted);

    match content {
        Content::Available(new) => {
            for (i, note) in new.notes.iter().enumerate() {
                let gap = card.px(if i == 0 { SECTION_GAP } else { LINE_GAP });
                let y = card.paragraph(note, left + card.px(BULLET_INDENT), gap, theme.text)?;
                card.put(card.small_text("•")?, Point { x: left, y }, theme.text);
            }
            let warning = "App sẽ tự mở lại. Ảnh ghim và ảnh gần đây sẽ mất.";
            card.paragraph(warning, left, section_gap, theme.muted)?;
        }
        Content::RestartNeeded(_) => {
            let warning = "Có ảnh đã sửa nhưng chưa copy hoặc lưu. Mở lại bây giờ sẽ mất ảnh đó.";
            card.paragraph(warning, left, section_gap, theme.warning)?;
        }
        Content::Failed => {
            card.paragraph("Kiểm tra mạng rồi thử lại.", left, section_gap, theme.text)?;
        }
        Content::Downloading(..) => card.progress(detail_at, section_gap),
        Content::Updated => {}
    }
    card.buttons(content.buttons())?;
    Ok(card.finish(Choice::Close))
}

pub struct UpdateCard {
    window: CardWindow<Choice>,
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
        let layout = layout(&graphics, content, monitor.scale, theme)?;
        let look = (layout, theme);
        let window = CardWindow::new(graphics, owner, monitor, look, content.timing(), |_| None)?;
        Ok(Self {
            window,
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
        self.window.choice().unwrap_or(Choice::Close)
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
                let l = layout(&graphics, &content, scale, &LIGHT).unwrap();
                let texts = l.texts.iter().map(|(text, at, _)| {
                    Rect::new(at.x, at.y, at.x + text.width, at.y + text.height)
                });
                let parts: Vec<Rect> = texts
                    // The place of the percentage is empty until it is drawn.
                    .filter(|text| text.width() > 0)
                    .chain(l.logo)
                    .chain(l.progress.map(|(_, bar)| bar))
                    .chain(l.actions.iter().map(|(area, _)| *area))
                    .collect();
                for part in &parts {
                    assert_eq!(part.intersect(&l.card), Some(*part));
                }
                for (area, _) in &l.actions {
                    let covered = parts.iter().filter(|p| p.intersect(area).is_some());
                    assert_eq!(covered.count(), 1, "something is under a button");
                }
            }
        }
    }

    #[test]
    fn buttons_answer_where_they_are_drawn() {
        let graphics = Graphics::new().unwrap();
        let choice_at = |content: &Content, i: usize| {
            let l = layout(&graphics, content, 1.5, &LIGHT).unwrap();
            let action = &l.actions[i];
            assert_eq!(l.hit(action.0.center()), Some(action));
            assert_eq!(l.hit(l.logo.unwrap().center()), None);
            action.1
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
                        let card = layout(&graphics, content, SCALE, theme)?;
                        canvas.place(
                            1.0,
                            (column as i32 * width) as f32,
                            (row as i32 * height) as f32,
                        );
                        card.draw(canvas, 45, None, theme)?;
                    }
                }
                Ok(())
            })
            .unwrap();
        std::fs::write("target/update-cards.png", png::encode(&sheet).unwrap()).unwrap();
    }
}
