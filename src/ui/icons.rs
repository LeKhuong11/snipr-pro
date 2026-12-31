//! Toolbar icons, drawn on a 20 x 20 grid.

use crate::geometry::Rect;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color};

const GRID: f32 = 20.0;
const STROKE: f32 = 1.6;

type Line = &'static [(f32, f32)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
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
    Camera,
    ScrollCapture,
    ReadText,
    Eyedropper,
    Close,
    Undo,
    Redo,
}

/// Draws the icon to fill the square `area`, keeping `canvas` placed at 1:1.
pub fn draw(canvas: &Canvas, icon: Icon, area: Rect, color: Color) -> Result<()> {
    let zoom = area.width() as f32 / GRID;
    canvas.place(zoom, area.left as f32, area.top as f32);
    let drawn = draw_on_grid(canvas, icon, color);
    canvas.place(1.0, 0.0, 0.0);
    drawn
}

fn draw_on_grid(canvas: &Canvas, icon: Icon, color: Color) -> Result<()> {
    let circle = Rect::new(3, 3, 17, 17);
    match icon {
        Icon::Rect => canvas.stroke_rounded(Rect::new(3, 5, 17, 15), 1.5, STROKE, color)?,
        Icon::Ellipse => canvas.stroke_ellipse(Rect::new(3, 5, 17, 15), STROKE, color)?,
        Icon::Camera => {
            canvas.stroke_rounded(Rect::new(2, 6, 18, 17), 2.0, STROKE, color)?;
            canvas.stroke_ellipse(Rect::new(7, 8, 13, 14), STROKE, color)?;
        }
        Icon::Counter => canvas.stroke_ellipse(circle, STROKE, color)?,
        Icon::Redact => {
            canvas.fill(Rect::new(3, 3, 10, 10), color)?;
            canvas.fill(Rect::new(10, 10, 17, 17), color)?;
        }
        _ => {}
    }
    lines(icon)
        .iter()
        .try_for_each(|line| canvas.stroke_path(line, STROKE, color))
}

fn lines(icon: Icon) -> &'static [Line] {
    match icon {
        Icon::Select => &[&[
            (5.0, 3.0),
            (15.0, 9.0),
            (10.5, 10.5),
            (9.0, 15.0),
            (5.0, 3.0),
        ]],
        Icon::Arrow => &[
            &[(4.0, 16.0), (16.0, 4.0)],
            &[(9.0, 4.0), (16.0, 4.0), (16.0, 11.0)],
        ],
        Icon::Line => &[&[(4.0, 16.0), (16.0, 4.0)]],
        Icon::Pen => &[&[
            (3.0, 17.0),
            (4.0, 13.0),
            (14.0, 3.0),
            (17.0, 6.0),
            (7.0, 16.0),
            (3.0, 17.0),
        ]],
        Icon::Rect | Icon::Ellipse => &[],
        Icon::Highlight => &[
            &[
                (6.0, 13.0),
                (13.0, 4.0),
                (16.0, 6.5),
                (9.0, 15.5),
                (6.0, 15.5),
                (6.0, 13.0),
            ],
            &[(3.0, 18.0), (17.0, 18.0)],
        ],
        Icon::Redact => &[&[
            (3.0, 3.0),
            (17.0, 3.0),
            (17.0, 17.0),
            (3.0, 17.0),
            (3.0, 3.0),
        ]],
        Icon::Text => &[&[(4.0, 5.0), (16.0, 5.0)], &[(10.0, 5.0), (10.0, 16.0)]],
        Icon::Counter => &[&[(8.5, 7.8), (10.5, 6.5), (10.5, 13.5)]],
        Icon::Crop => &[
            &[(6.0, 2.0), (6.0, 14.0), (18.0, 14.0)],
            &[(2.0, 6.0), (14.0, 6.0), (14.0, 18.0)],
        ],
        Icon::Camera => &[&[(6.0, 6.0), (7.5, 3.0), (12.5, 3.0), (14.0, 6.0)]],
        Icon::ScrollCapture => &[
            &[(3.0, 7.0), (3.0, 3.0), (7.0, 3.0)],
            &[(13.0, 3.0), (17.0, 3.0), (17.0, 7.0)],
            &[(17.0, 13.0), (17.0, 17.0), (13.0, 17.0)],
            &[(7.0, 17.0), (3.0, 17.0), (3.0, 13.0)],
            &[(10.0, 5.5), (10.0, 14.0)],
            &[(7.0, 11.0), (10.0, 14.0), (13.0, 11.0)],
        ],
        Icon::ReadText => &[
            &[(3.0, 7.0), (3.0, 3.0), (7.0, 3.0)],
            &[(13.0, 3.0), (17.0, 3.0), (17.0, 7.0)],
            &[(17.0, 13.0), (17.0, 17.0), (13.0, 17.0)],
            &[(7.0, 17.0), (3.0, 17.0), (3.0, 13.0)],
            &[(7.0, 7.0), (13.0, 7.0)],
            &[(10.0, 7.0), (10.0, 13.5)],
        ],
        Icon::Eyedropper => &[
            &[
                (3.0, 17.0),
                (4.0, 13.0),
                (13.0, 4.0),
                (16.0, 7.0),
                (7.0, 16.0),
                (3.0, 17.0),
            ],
            &[(9.0, 5.0), (15.0, 11.0)],
        ],
        Icon::Close => &[&[(5.0, 5.0), (15.0, 15.0)], &[(15.0, 5.0), (5.0, 15.0)]],
        Icon::Undo => &[
            &[(7.0, 4.0), (3.0, 8.0), (7.0, 12.0)],
            &[
                (3.0, 8.0),
                (11.0, 8.0),
                (14.5, 9.5),
                (16.0, 13.0),
                (14.5, 16.5),
                (11.0, 18.0),
                (8.0, 18.0),
            ],
        ],
        Icon::Redo => &[
            &[(13.0, 4.0), (17.0, 8.0), (13.0, 12.0)],
            &[
                (17.0, 8.0),
                (9.0, 8.0),
                (5.5, 9.5),
                (4.0, 13.0),
                (5.5, 16.5),
                (9.0, 18.0),
                (12.0, 18.0),
            ],
        ],
    }
}
