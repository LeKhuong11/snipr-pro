//! The bars above and below the image in an editor: what is on them, where it
//! is, and how it looks.

use super::icons::{self, Icon};
use super::scaled;
use super::theme::Theme;
use crate::geometry::{Point, Rect};
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color};

pub const COLORS: [u32; 7] = [
    0xE53935, 0xFB8C00, 0xFDD835, 0x43A047, 0x1E88E5, 0x212121, 0xFFFFFF,
];
const COLOR_NAMES: [&str; 7] = ["Đỏ", "Cam", "Vàng", "Xanh lá", "Xanh dương", "Đen", "Trắng"];
/// Stroke widths at 100% scaling.
pub const WIDTHS: [i32; 3] = [2, 4, 7];
const WIDTH_NAMES: [&str; 3] = ["Nét mảnh", "Nét vừa", "Nét dày"];

// Sizes at 100% scaling.
pub const TOP_HEIGHT: i32 = 44;
pub const BOTTOM_HEIGHT: i32 = 40;
/// Room for every button on the top bar.
pub const MIN_WIDTH: i32 = 1010;
const PADDING: i32 = 10;
const TOOL: i32 = 34;
const SWATCH: i32 = 26;
const SWATCH_DOT: i32 = 18;
const WIDTH_BUTTON: i32 = 30;
const REDACTION_BUTTON: i32 = 72;
const ACTION_BUTTON: i32 = 72;
const GROUP_GAP: i32 = 16;
const BUTTON_HEIGHT: i32 = 32;
const ACTION_HEIGHT: i32 = 26;
const ICON_SIZE: i32 = 18;
const RADIUS: f32 = 4.0;
const FONT_SIZE: f32 = 12.0;
const LABEL_GAP: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Select,
    Arrow,
    Line,
    Pen,
    Rect,
    Ellipse,
    Highlight,
    Redact,
    Text,
    Counter,
    Crop,
}

struct ToolInfo {
    tool: Tool,
    icon: Icon,
    key: char,
    name: &'static str,
    hint: &'static str,
}

const STRAIGHT: &str = "Kéo để vẽ, giữ Shift để thẳng theo góc 45°";

const TOOLS: [ToolInfo; 11] = [
    info(
        Tool::Select,
        Icon::Select,
        'V',
        "Chọn",
        "Bấm chú thích để dời, đổi cỡ, đổi màu; Delete để xóa; bấm đúp để sửa chữ",
    ),
    info(Tool::Arrow, Icon::Arrow, 'A', "Mũi tên", STRAIGHT),
    info(Tool::Line, Icon::Line, 'L', "Đường thẳng", STRAIGHT),
    info(Tool::Pen, Icon::Pen, 'P', "Bút vẽ tay", "Kéo để vẽ tự do"),
    info(
        Tool::Rect,
        Icon::Rect,
        'R',
        "Đóng khung",
        "Kéo để vẽ, giữ Shift để thành hình vuông",
    ),
    info(
        Tool::Ellipse,
        Icon::Ellipse,
        'E',
        "Elip",
        "Kéo để vẽ, giữ Shift để thành hình tròn",
    ),
    info(
        Tool::Highlight,
        Icon::Highlight,
        'H',
        "Highlight",
        "Kéo để tô sáng một vùng",
    ),
    info(
        Tool::Redact,
        Icon::Redact,
        'B',
        "Che thông tin",
        "Kéo để che một vùng, người nhận ảnh không xem lại được",
    ),
    info(
        Tool::Text,
        Icon::Text,
        'T',
        "Chữ",
        "Bấm vào ảnh rồi gõ, Enter xuống dòng, Esc để xong",
    ),
    info(
        Tool::Counter,
        Icon::Counter,
        'N',
        "Số thứ tự",
        "Mỗi lần bấm đặt số kế tiếp",
    ),
    info(
        Tool::Crop,
        Icon::Crop,
        'C',
        "Cắt ảnh",
        "Kéo để chọn phần giữ lại, Ctrl+Z để lấy lại",
    ),
];

const fn info(
    tool: Tool,
    icon: Icon,
    key: char,
    name: &'static str,
    hint: &'static str,
) -> ToolInfo {
    ToolInfo {
        tool,
        icon,
        key,
        name,
        hint,
    }
}

impl Tool {
    pub fn from_key(key: char) -> Option<Self> {
        TOOLS.iter().find(|t| t.key == key).map(|t| t.tool)
    }

    pub fn hint(self) -> &'static str {
        TOOLS.iter().find(|t| t.tool == self).map_or("", |t| t.hint)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Tool(Tool),
    /// Index into `COLORS`.
    Color(usize),
    /// Index into `WIDTHS`.
    Width(usize),
    Undo,
    Redo,
    Mosaic,
    Solid,
    Save,
    Copy,
}

impl Button {
    fn tip(self) -> Option<String> {
        Some(match self {
            Button::Tool(tool) => {
                let info = TOOLS.iter().find(|t| t.tool == tool)?;
                format!("{} ({})", info.name, info.key)
            }
            Button::Color(i) => COLOR_NAMES[i].into(),
            Button::Width(i) => WIDTH_NAMES[i].into(),
            Button::Undo => "Hoàn tác (Ctrl+Z)".into(),
            Button::Redo => "Làm lại (Ctrl+Y)".into(),
            Button::Mosaic => "Che bằng ô màu ngẫu nhiên".into(),
            Button::Solid => "Che bằng một màu".into(),
            Button::Save => "Lưu thành file (Ctrl+S)".into(),
            Button::Copy => "Copy rồi đóng (Enter)".into(),
        })
    }
}

/// What the bars need to know about the editor.
pub struct Status {
    pub tool: Tool,
    pub color: usize,
    pub width: usize,
    /// Whether redactions are solid, when that choice is shown.
    pub solid: Option<bool>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Image size and zoom.
    pub info: String,
    pub hovered: Option<Button>,
}

/// Where everything sits, in window pixels.
pub struct Layout {
    scale: f32,
    pub top: Rect,
    /// The area between the bars.
    pub middle: Rect,
    pub bottom: Rect,
    buttons: Vec<(Button, Rect)>,
    separators: Vec<i32>,
}

impl Layout {
    /// `with_redaction` adds the mosaic/solid choice.
    pub fn new(width: i32, height: i32, scale: f32, with_redaction: bool) -> Self {
        let px = |size| scaled(size, scale);
        let top = Rect::new(0, 0, width, px(TOP_HEIGHT));
        let bottom = Rect::new(0, height - px(BOTTOM_HEIGHT), width, height);
        let mut buttons = Vec::new();
        let mut separators = Vec::new();

        let mut groups = vec![
            (TOOL, TOOLS.iter().map(|t| Button::Tool(t.tool)).collect()),
            (SWATCH, (0..COLORS.len()).map(Button::Color).collect()),
            (WIDTH_BUTTON, (0..WIDTHS.len()).map(Button::Width).collect()),
            (TOOL, vec![Button::Undo, Button::Redo]),
        ];
        if with_redaction {
            groups.push((REDACTION_BUTTON, vec![Button::Mosaic, Button::Solid]));
        }
        let mut x = px(PADDING);
        let y = (top.height() - px(BUTTON_HEIGHT)) / 2;
        for (i, (size, group)) in groups.into_iter().enumerate() {
            if i > 0 {
                separators.push(x + px(GROUP_GAP) / 2);
                x += px(GROUP_GAP);
            }
            for button in group {
                let area = Rect::new(x, y, x + px(size), y + px(BUTTON_HEIGHT));
                buttons.push((button, area));
                x = area.right + px(2);
            }
        }

        let y = bottom.top + (bottom.height() - px(ACTION_HEIGHT)) / 2;
        let mut right = width - px(PADDING);
        for button in [Button::Copy, Button::Save] {
            let area = Rect::new(right - px(ACTION_BUTTON), y, right, y + px(ACTION_HEIGHT));
            buttons.push((button, area));
            right = area.left - px(6);
        }
        Self {
            scale,
            top,
            middle: Rect::new(0, top.bottom, width, bottom.top.max(top.bottom + 1)),
            bottom,
            buttons,
            separators,
        }
    }

    pub fn hit(&self, p: Point) -> Option<Button> {
        self.buttons
            .iter()
            .find(|(_, area)| area.contains(p))
            .map(|(button, _)| *button)
    }

    fn area(&self, wanted: Button) -> Rect {
        self.buttons
            .iter()
            .find(|(button, _)| *button == wanted)
            .map_or(Rect::default(), |(_, area)| *area)
    }

    pub fn draw(&self, canvas: &Canvas, theme: &Theme, status: &Status) -> Result<()> {
        canvas.fill(self.top, theme.surface)?;
        canvas.fill(self.bottom, theme.surface)?;
        let line = |y| Rect::new(0, y, self.top.right, y + 1);
        canvas.fill(line(self.top.bottom - 1), theme.border)?;
        canvas.fill(line(self.bottom.top), theme.border)?;
        let inset = self.top.height() / 4;
        for x in &self.separators {
            let line = Rect::new(*x, inset, x + 1, self.top.height() - inset);
            canvas.fill(line, theme.border)?;
        }
        for (button, area) in &self.buttons {
            self.draw_button(canvas, theme, status, *button, *area)?;
        }
        self.draw_labels(canvas, theme, status)?;
        self.draw_tip(canvas, theme, status)
    }

    fn draw_button(
        &self,
        canvas: &Canvas,
        theme: &Theme,
        status: &Status,
        button: Button,
        area: Rect,
    ) -> Result<()> {
        let radius = RADIUS * self.scale;
        let is_on = match button {
            Button::Tool(tool) => tool == status.tool,
            Button::Color(i) => i == status.color,
            Button::Width(i) => i == status.width,
            Button::Mosaic => status.solid == Some(false),
            Button::Solid => status.solid == Some(true),
            Button::Copy => true,
            _ => false,
        };
        let is_hovered = status.hovered == Some(button);
        match button {
            Button::Tool(tool) => {
                let icon = TOOLS
                    .iter()
                    .find(|t| t.tool == tool)
                    .map_or(Icon::Select, |t| t.icon);
                let color = if is_on {
                    canvas.fill_rounded(area, radius, theme.accent)?;
                    WHITE
                } else {
                    if is_hovered {
                        canvas.fill_rounded(area, radius, theme.hover)?;
                    }
                    theme.text
                };
                self.draw_icon(canvas, icon, area, color)
            }
            Button::Undo | Button::Redo => {
                let (icon, enabled) = if button == Button::Undo {
                    (Icon::Undo, status.can_undo)
                } else {
                    (Icon::Redo, status.can_redo)
                };
                if is_hovered && enabled {
                    canvas.fill_rounded(area, radius, theme.hover)?;
                }
                let color = if enabled { theme.text } else { theme.border };
                self.draw_icon(canvas, icon, area, color)
            }
            Button::Color(i) => {
                let dot = centered(area, scaled(SWATCH_DOT, self.scale));
                if is_on || is_hovered {
                    let ring = if is_on { theme.accent } else { theme.border };
                    let gap = scaled(3, self.scale);
                    canvas.stroke_ellipse(dot.expand(gap), 2.0 * self.scale, ring)?;
                }
                canvas.fill_ellipse(dot, Color::new(COLORS[i], 1.0))?;
                canvas.stroke_ellipse(dot, 1.0, SWATCH_EDGE)
            }
            Button::Width(i) => {
                if is_on || is_hovered {
                    let back = if is_on {
                        theme.accent_soft
                    } else {
                        theme.hover
                    };
                    canvas.fill_rounded(area, radius, back)?;
                }
                let line = centered(area, scaled(ICON_SIZE, self.scale));
                let y = area.center().y;
                let half = scaled(WIDTHS[i], self.scale).max(2) / 2;
                canvas.fill(
                    Rect::new(line.left, y - half, line.right, y + half),
                    theme.text,
                )
            }
            Button::Mosaic => {
                self.draw_text_button(canvas, theme, "Mosaic", area, is_on, is_hovered)
            }
            Button::Solid => {
                self.draw_text_button(canvas, theme, "Tô đặc", area, is_on, is_hovered)
            }
            Button::Save => self.draw_text_button(canvas, theme, "Lưu", area, false, is_hovered),
            Button::Copy => self.draw_text_button(canvas, theme, "Copy", area, true, is_hovered),
        }
    }

    fn draw_icon(&self, canvas: &Canvas, icon: Icon, area: Rect, color: Color) -> Result<()> {
        let square = centered(area, scaled(ICON_SIZE, self.scale));
        icons::draw(canvas, icon, square, color)
    }

    fn draw_text_button(
        &self,
        canvas: &Canvas,
        theme: &Theme,
        text: &str,
        area: Rect,
        is_on: bool,
        is_hovered: bool,
    ) -> Result<()> {
        let radius = RADIUS * self.scale;
        let (edge, back, color) = if is_on {
            (theme.accent, theme.accent, WHITE)
        } else if is_hovered {
            (theme.border, theme.hover, theme.text)
        } else {
            (theme.border, theme.surface, theme.text)
        };
        canvas.fill_rounded(area, radius, edge)?;
        canvas.fill_rounded(area.expand(-1), radius - 1.0, back)?;
        let text = canvas.text(text, FONT_SIZE * self.scale)?;
        let at = Point {
            x: (area.left + area.right - text.width) / 2,
            y: (area.top + area.bottom - text.height) / 2,
        };
        canvas.draw_text(&text, at, color)
    }

    fn draw_labels(&self, canvas: &Canvas, theme: &Theme, status: &Status) -> Result<()> {
        let room = Rect::new(
            scaled(PADDING, self.scale),
            self.bottom.top,
            self.area(Button::Save).left - scaled(PADDING, self.scale),
            self.bottom.bottom,
        );
        let mut x = room.left;
        canvas.clip(room);
        for (label, color) in [
            (status.info.as_str(), theme.text),
            (status.tool.hint(), theme.muted),
        ] {
            let text = canvas.text(label, FONT_SIZE * self.scale)?;
            let y = (room.top + room.bottom - text.height) / 2;
            canvas.draw_text(&text, Point { x, y }, color)?;
            x += text.width + scaled(LABEL_GAP, self.scale);
        }
        canvas.unclip();
        Ok(())
    }

    /// The name and shortcut of the button under the mouse.
    fn draw_tip(&self, canvas: &Canvas, theme: &Theme, status: &Status) -> Result<()> {
        let Some((button, tip)) = status.hovered.and_then(|b| b.tip().map(|tip| (b, tip))) else {
            return Ok(());
        };
        let area = self.area(button);
        let padding = scaled(6, self.scale);
        let text = canvas.text(&tip, FONT_SIZE * self.scale)?;
        let (width, height) = (text.width + padding * 2, text.height + padding);
        let left = (area.center().x - width / 2)
            .min(self.top.right - width - padding)
            .max(padding);
        let top = if area.top < self.middle.top {
            self.top.bottom + padding / 2
        } else {
            self.bottom.top - height - padding / 2
        };
        let back = Rect::new(left, top, left + width, top + height);
        let radius = RADIUS * self.scale;
        canvas.fill_rounded(back.expand(1), radius + 1.0, theme.border)?;
        canvas.fill_rounded(back, radius, theme.surface)?;
        let at = Point {
            x: left + padding,
            y: top + padding / 2,
        };
        canvas.draw_text(&text, at, theme.text)
    }
}

const WHITE: Color = Color::new(0xFFFFFF, 1.0);
/// Keeps the white swatch visible on a white bar and the black one on a dark bar.
const SWATCH_EDGE: Color = Color::new(0x808080, 0.6);

fn centered(area: Rect, size: i32) -> Rect {
    let left = area.left + (area.width() - size) / 2;
    let top = area.top + (area.height() - size) / 2;
    Rect::new(left, top, left + size, top + size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_fits_the_smallest_window_and_is_clickable() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let (width, height) = (scaled(MIN_WIDTH, scale), scaled(400, scale));
            let layout = Layout::new(width, height, scale, true);
            for (button, area) in &layout.buttons {
                let bar = if area.top < layout.middle.top {
                    layout.top
                } else {
                    layout.bottom
                };
                assert_eq!(area.intersect(&bar), Some(*area), "{button:?} at {scale}");
                assert_eq!(layout.hit(area.center()), Some(*button));
            }
            assert_eq!(layout.hit(layout.middle.center()), None);
        }
    }

    #[test]
    fn tool_shortcuts_are_unique() {
        for t in &TOOLS {
            assert_eq!(Tool::from_key(t.key), Some(t.tool));
        }
        assert_eq!(Tool::from_key('Z'), None);
    }
}
