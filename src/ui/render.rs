//! Draws annotations. The editor and the exported image share this code, so what
//! the user sees is what they get.

use crate::annotation::{Annotation, Redaction, Shape};
use crate::document::Document;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::platform::Result;
use crate::platform::d2d::{Canvas, Color, Graphics};
use crate::redact;

const HIGHLIGHT_ALPHA: f32 = 0.4;
const FRAME_RADIUS: f32 = 2.0;
/// Arrow head size, in stroke widths.
const HEAD_LENGTH: f32 = 4.5;
const HEAD_HALF_WIDTH: f32 = 2.2;
/// Thin arrows still need a visible head.
const HEAD_BASE: f32 = 6.0;

/// The image as others may see it: one flat, cropped picture without layers,
/// history or anything of what was below a redaction.
pub fn flatten(graphics: &Graphics, document: &Document) -> Result<Image> {
    let covered = redacted(&document.image, document.annotations());
    let whole = graphics.draw_on(&covered, |canvas| {
        document
            .annotations()
            .iter()
            .try_for_each(|a| draw(canvas, a))
    })?;
    Ok(whole.crop(document.crop()).unwrap_or(whole))
}

/// The image with only its redactions applied; they lie below everything else.
pub fn redacted(image: &Image, annotations: &[Annotation]) -> Image {
    let mut image = image.clone();
    for a in annotations {
        match a.shape {
            Shape::Redact(area, Redaction::Mosaic(seed)) => redact::mosaic(&mut image, area, seed),
            Shape::Redact(area, Redaction::Solid) => redact::solid(&mut image, area, a.color),
            _ => {}
        }
    }
    image
}

/// Draws one annotation in image coordinates. Redactions are not drawn here but
/// change the image itself, see `redacted`.
pub fn draw(canvas: &Canvas, a: &Annotation) -> Result<()> {
    let color = Color::new(a.color, 1.0);
    let width = a.width as f32;
    match &a.shape {
        Shape::Arrow(from, to) => draw_arrow(canvas, *from, *to, width, color),
        Shape::Line(from, to) => {
            let ends = [from, to].map(|p| (p.x as f32, p.y as f32));
            canvas.stroke_path(&ends, width, color)
        }
        Shape::Pen(points) => canvas.stroke_smooth(points, width, color),
        Shape::Rect(area) => canvas.stroke_rounded(*area, FRAME_RADIUS, width, color),
        Shape::Ellipse(area) => canvas.stroke_ellipse(*area, width, color),
        Shape::Highlight(area) => canvas.fill(*area, Color::new(a.color, HIGHLIGHT_ALPHA)),
        Shape::Redact(..) => Ok(()),
        Shape::Text(area, text) => {
            let text = canvas.text(text, a.font_size())?;
            canvas.draw_text(&text, corner(*area), color)
        }
        Shape::Counter(center, number) => {
            canvas.fill_ellipse(a.bounds(), color)?;
            let radius = a.counter_radius() as f32;
            let text = canvas.text(&number.to_string(), radius * 1.2)?;
            let at = Point {
                x: center.x - text.width / 2,
                y: center.y - text.height / 2,
            };
            canvas.draw_text(&text, at, readable_on(a.color))
        }
    }
}

pub fn corner(area: Rect) -> Point {
    Point {
        x: area.left,
        y: area.top,
    }
}

fn draw_arrow(canvas: &Canvas, from: Point, to: Point, width: f32, color: Color) -> Result<()> {
    let (tail, tip) = ((from.x as f32, from.y as f32), (to.x as f32, to.y as f32));
    let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
    let length = dx.hypot(dy).max(1.0);
    let (ux, uy) = (dx / length, dy / length);
    // Short arrows get a smaller head, so it never reaches behind the tail.
    let head = (HEAD_BASE + width * HEAD_LENGTH).min(length);
    let half = head * HEAD_HALF_WIDTH / HEAD_LENGTH;
    let neck = (tip.0 - ux * head, tip.1 - uy * head);
    canvas.stroke_path(&[tail, neck], width, color)?;
    canvas.fill_polygon(
        &[
            tip,
            (neck.0 - uy * half, neck.1 + ux * half),
            (neck.0 + uy * half, neck.1 - ux * half),
        ],
        color,
    )
}

/// Black or white, whichever stands out more against `rgb`.
fn readable_on(rgb: u32) -> Color {
    let [b, g, r, _] = rgb.to_le_bytes().map(u32::from);
    let brightness = (r * 299 + g * 587 + b * 114) / 1000;
    Color::new(if brightness > 160 { 0x212121 } else { 0xFFFFFF }, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{png, process};
    use std::rc::Rc;

    const HIDDEN: Rect = Rect {
        left: 20,
        top: 20,
        right: 80,
        bottom: 60,
    };

    /// White, with fine black stripes below `HIDDEN`. `shift` moves the stripes
    /// without changing their average color.
    fn page(shift: i32) -> Rc<Image> {
        let pixels = (0..100 * 80)
            .flat_map(|i| {
                let at = Point {
                    x: i % 100,
                    y: i / 100,
                };
                let dark = HIDDEN.contains(at) && (at.x + shift) % 2 == 0;
                let v = if dark { 0 } else { 255 };
                [v, v, v, 255]
            })
            .collect();
        Rc::new(Image {
            width: 100,
            height: 80,
            pixels,
        })
    }

    fn annotated(image: Rc<Image>, how: Redaction) -> Document {
        let mut document = Document::new(image);
        let shapes = [
            Shape::Highlight(Rect::new(10, 10, 70, 50)),
            Shape::Redact(HIDDEN, how),
            Shape::Text(Rect::new(25, 25, 60, 50), "Ẩn".into()),
            Shape::Arrow(Point { x: 5, y: 5 }, Point { x: 60, y: 40 }),
            Shape::Counter(Point { x: 70, y: 50 }, 3),
        ];
        document.edit(|e| {
            e.annotations.extend(shapes.map(|shape| Annotation {
                shape,
                color: 0xE53935,
                width: 4,
            }))
        });
        document
    }

    #[test]
    fn what_was_redacted_does_not_influence_the_exported_file() {
        process::init_com();
        let graphics = Graphics::new().unwrap();
        for how in [Redaction::Mosaic(77), Redaction::Solid] {
            let export = |shift| {
                let document = annotated(page(shift), how);
                png::encode(&flatten(&graphics, &document).unwrap()).unwrap()
            };
            assert_ne!(page(0), page(1));
            assert_eq!(export(0), export(1));
        }
    }

    #[test]
    fn export_is_cropped_and_shows_the_annotations() {
        process::init_com();
        let graphics = Graphics::new().unwrap();
        let mut document = Document::new(page(0));
        document.edit(|e| {
            e.crop = Rect::new(0, 0, 30, 15);
            e.annotations.push(Annotation {
                shape: Shape::Line(Point { x: 0, y: 5 }, Point { x: 99, y: 5 }),
                color: 0x2F6FED,
                width: 4,
            });
        });
        let image = flatten(&graphics, &document).unwrap();
        assert_eq!((image.width, image.height), (30, 15));
        let color = |x, y| image.hex_color(Point { x, y }).unwrap();
        assert_eq!(color(15, 5), "#2F6FED");
        assert_eq!(color(15, 12), "#FFFFFF");
    }

    #[test]
    fn an_image_without_annotations_is_exported_unchanged() {
        process::init_com();
        let document = Document::new(page(0));
        let image = flatten(&Graphics::new().unwrap(), &document).unwrap();
        assert_eq!(image, *page(0));
    }

    #[test]
    fn numbers_stay_readable_on_light_colors() {
        assert_eq!(readable_on(0xFFFFFF).rgb, 0x212121);
        assert_eq!(readable_on(0xFDD835).rgb, 0x212121);
        assert_eq!(readable_on(0xE53935).rgb, 0xFFFFFF);
    }
}
