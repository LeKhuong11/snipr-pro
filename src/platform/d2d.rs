//! A small safe drawing layer over Direct2D and DirectWrite.
//! One drawing unit is one physical pixel.

use std::cell::RefCell;
use std::ops::Range;

use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{BOOL, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::window::WindowRef;
use crate::geometry::{Point, Rect};
use crate::image::Image;

const DPI: f32 = 96.0;

/// The largest texture or window every graphics card of the last decade can show.
pub const MAX_SIDE: i32 = 16384;

#[derive(Clone, Copy)]
pub struct Color {
    pub rgb: u32,
    pub alpha: f32,
}

impl Color {
    pub const fn new(rgb: u32, alpha: f32) -> Self {
        Self { rgb, alpha }
    }
}

impl From<Color> for D2D1_COLOR_F {
    fn from(c: Color) -> Self {
        let channel = |shift: u32| ((c.rgb >> shift) & 0xFF) as f32 / 255.0;
        Self {
            r: channel(16),
            g: channel(8),
            b: channel(0),
            a: c.alpha,
        }
    }
}

fn rect_f(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left as f32,
        top: r.top as f32,
        right: r.right as f32,
        bottom: r.bottom as f32,
    }
}

/// Shared factories; create once and keep.
pub struct Graphics {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
}

impl Graphics {
    pub fn new() -> Result<Self> {
        // SAFETY: plain factory creation; used from the main thread only.
        unsafe {
            Ok(Self {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            })
        }
    }

    pub fn canvas(&self, window: WindowRef, width: i32, height: i32) -> Result<Canvas> {
        self.new_canvas(window, width, height, D2D1_ALPHA_MODE_IGNORE)
    }

    /// For `Kind::Popup` windows: what is not painted stays see-through.
    pub fn transparent_canvas(&self, window: WindowRef, width: i32, height: i32) -> Result<Canvas> {
        self.new_canvas(window, width, height, D2D1_ALPHA_MODE_PREMULTIPLIED)
    }

    fn new_canvas(
        &self,
        window: WindowRef,
        width: i32,
        height: i32,
        alpha: D2D1_ALPHA_MODE,
    ) -> Result<Canvas> {
        // SAFETY: both property structs live through the call.
        let target = unsafe {
            self.d2d.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: bgra(alpha),
                    dpiX: DPI,
                    dpiY: DPI,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: window.0,
                    pixelSize: D2D_SIZE_U {
                        width: width as u32,
                        height: height as u32,
                    },
                    presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                },
            )?
        };
        self.wrap((*target).clone(), Some(target))
    }

    fn wrap(
        &self,
        target: ID2D1RenderTarget,
        window: Option<ID2D1HwndRenderTarget>,
    ) -> Result<Canvas> {
        // SAFETY: the properties live through the call.
        let round = unsafe {
            self.d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?
        };
        Ok(Canvas {
            target,
            window,
            d2d: self.d2d.clone(),
            dwrite: self.dwrite.clone(),
            round,
            clip_layer: RefCell::new(None),
        })
    }

    /// Returns a copy of `image` with something drawn on top.
    pub fn draw_on(
        &self,
        image: &Image,
        draw: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<Image> {
        let (width, height) = (image.width as u32, image.height as u32);
        // SAFETY: COM was initialized by `process::init`. Every buffer matches the
        // size and stride given with it.
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                image.stride() as u32,
                &image.pixels,
            )?;
            let target = self.d2d.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: bgra(D2D1_ALPHA_MODE_PREMULTIPLIED),
                    dpiX: DPI,
                    dpiY: DPI,
                    ..Default::default()
                },
            )?;
            // ClearType has colored edges, which show when the image is scaled.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let canvas = self.wrap(target, None)?;
            canvas.begin();
            let drawn = draw(&canvas);
            let frame = canvas.end();
            drawn?;
            if let Frame::DeviceLost = frame? {
                return Err(D2DERR_RECREATE_TARGET.into());
            }
            let mut pixels = vec![0; image.pixels.len()];
            bitmap.CopyPixels(std::ptr::null(), image.stride() as u32, &mut pixels)?;
            Ok(Image {
                width: image.width,
                height: image.height,
                pixels,
            })
        }
    }

    pub fn text(&self, text: &str, size: f32) -> Result<Text> {
        layout(&self.dwrite, text, size, f32::MAX)
    }

    /// Text that continues on the next line instead of getting wider than `width`.
    pub fn wrapped_text(&self, text: &str, size: f32, width: i32) -> Result<Text> {
        layout(&self.dwrite, text, size, width as f32)
    }
}

fn layout(dwrite: &IDWriteFactory, text: &str, size: f32, max_width: f32) -> Result<Text> {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: every pointer argument outlives its call.
    unsafe {
        let format = dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )?;
        let layout = dwrite.CreateTextLayout(&utf16, &format, max_width, f32::MAX)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        Ok(Text {
            layout,
            width: metrics.widthIncludingTrailingWhitespace.ceil() as i32,
            height: metrics.height.ceil() as i32,
        })
    }
}

fn bgra(alpha: D2D1_ALPHA_MODE) -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: alpha,
    }
}

/// An image uploaded to the graphics card, tied to the canvas that made it.
pub struct Texture(ID2D1Bitmap);

/// Laid-out text with its size in pixels.
pub struct Text {
    layout: IDWriteTextLayout,
    pub width: i32,
    pub height: i32,
}

impl Text {
    /// Where the cursor goes before the UTF-16 unit at `offset`: a thin box
    /// relative to the text's top-left corner.
    pub fn cursor(&self, offset: usize) -> Rect {
        let (mut x, mut y) = (0.0, 0.0);
        let mut line = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: every out pointer is valid.
        let _ = unsafe {
            self.layout
                .HitTestTextPosition(offset as u32, false, &mut x, &mut y, &mut line)
        };
        let (x, y) = (x.round() as i32, y.round() as i32);
        Rect::new(x, y, x, y + line.height.round() as i32)
    }

    /// The UTF-16 offset nearest to a point relative to the text's corner.
    pub fn offset_at(&self, p: Point) -> usize {
        let (mut trailing, mut inside) = (BOOL::default(), BOOL::default());
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: every out pointer is valid.
        let _ = unsafe {
            self.layout
                .HitTestPoint(p.x as f32, p.y as f32, &mut trailing, &mut inside, &mut hit)
        };
        let after = if trailing.as_bool() { hit.length } else { 0 };
        (hit.textPosition + after) as usize
    }

    /// Boxes around the given UTF-16 range, one or more per line.
    pub fn selection(&self, range: Range<usize>) -> Vec<Rect> {
        let (start, length) = (range.start as u32, range.len() as u32);
        let mut count = 0;
        // SAFETY: the first call only counts; the second fills that many entries.
        unsafe {
            let _ = self
                .layout
                .HitTestTextRange(start, length, 0.0, 0.0, None, &mut count);
            let mut boxes = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
            let _ =
                self.layout
                    .HitTestTextRange(start, length, 0.0, 0.0, Some(&mut boxes), &mut count);
            boxes
                .iter()
                .map(|b| {
                    Rect::new(
                        b.left as i32,
                        b.top as i32,
                        (b.left + b.width).ceil() as i32,
                        (b.top + b.height).ceil() as i32,
                    )
                })
                .collect()
        }
    }
}

pub enum Frame {
    Shown,
    /// The graphics device was lost: create the canvas and textures again.
    DeviceLost,
}

pub struct Canvas {
    target: ID2D1RenderTarget,
    /// The same target when it draws into a window.
    window: Option<ID2D1HwndRenderTarget>,
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    round: ID2D1StrokeStyle,
    clip_layer: RefCell<Option<ID2D1Layer>>,
}

// SAFETY (all blocks below): the interfaces are valid for the life of `self`, every
// pointer argument refers to a value that outlives the call, and drawing errors are
// reported by EndDraw.
impl Canvas {
    pub fn texture(&self, image: &Image) -> Result<Texture> {
        let size = D2D_SIZE_U {
            width: image.width as u32,
            height: image.height as u32,
        };
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: bgra(D2D1_ALPHA_MODE_IGNORE),
            dpiX: DPI,
            dpiY: DPI,
        };
        // SAFETY: `pixels` holds height * stride bytes.
        let bitmap = unsafe {
            self.target.CreateBitmap(
                size,
                Some(image.pixels.as_ptr().cast()),
                image.stride() as u32,
                &properties,
            )?
        };
        Ok(Texture(bitmap))
    }

    pub fn text(&self, text: &str, size: f32) -> Result<Text> {
        layout(&self.dwrite, text, size, f32::MAX)
    }

    pub fn begin(&self) {
        // SAFETY: see the note on this impl.
        unsafe { self.target.BeginDraw() };
    }

    /// Makes the whole canvas see-through again.
    pub fn clear(&self) {
        // SAFETY: see the note on this impl.
        unsafe { self.target.Clear(None) };
    }

    /// Scales everything drawn from now on by `zoom`, then moves it by `x`, `y`.
    pub fn place(&self, zoom: f32, x: f32, y: f32) {
        let transform = Matrix3x2 {
            m11: zoom,
            m12: 0.0,
            m21: 0.0,
            m22: zoom,
            m31: x,
            m32: y,
        };
        // SAFETY: see the note on this impl.
        unsafe { self.target.SetTransform(&transform) };
    }

    /// Hides whatever is drawn outside `area` until `unclip`.
    pub fn clip(&self, area: Rect) {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .PushAxisAlignedClip(&rect_f(area), D2D1_ANTIALIAS_MODE_ALIASED)
        };
    }

    pub fn unclip(&self) {
        // SAFETY: see the note on this impl.
        unsafe { self.target.PopAxisAlignedClip() };
    }

    pub fn with_rounded_clip(
        &self,
        area: Rect,
        radius: f32,
        draw: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let radius = radius.min(area.width().min(area.height()) as f32 / 2.0);
        // SAFETY: the geometry and layer belong to this canvas's factory and
        // target, and the mask stays alive until the layer has been popped.
        unsafe {
            let geometry = self
                .d2d
                .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                    rect: rect_f(area),
                    radiusX: radius,
                    radiusY: radius,
                })?
                .cast::<ID2D1Geometry>()?;
            let mut cached = self.clip_layer.borrow_mut();
            let layer = match &*cached {
                Some(layer) => layer,
                None => cached.insert(self.target.CreateLayer(None)?),
            };
            let mut parameters = D2D1_LAYER_PARAMETERS {
                contentBounds: rect_f(area),
                geometricMask: std::mem::ManuallyDrop::new(Some(geometry)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                ..Default::default()
            };
            self.target.PushLayer(&parameters, layer);
            let result = draw();
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
            result
        }
    }

    /// Call when the window changed size.
    pub fn resize(&self, width: i32, height: i32) -> Result<()> {
        let size = D2D_SIZE_U {
            width: width as u32,
            height: height as u32,
        };
        match &self.window {
            // SAFETY: see the note on this impl.
            Some(window) => unsafe { window.Resize(&size) },
            None => Ok(()),
        }
    }

    pub fn end(&self) -> Result<Frame> {
        // SAFETY: see the note on this impl.
        match unsafe { self.target.EndDraw(None, None) } {
            Ok(()) => Ok(Frame::Shown),
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => Ok(Frame::DeviceLost),
            Err(e) => Err(e),
        }
    }

    fn brush(&self, color: Color) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: see the note on this impl.
        unsafe { self.target.CreateSolidColorBrush(&color.into(), None) }
    }

    /// Draws `area` of the texture at the same place on the canvas.
    pub fn draw(&self, texture: &Texture, area: Rect) {
        let area = rect_f(area);
        // SAFETY: see the note on this impl.
        unsafe {
            self.target.DrawBitmap(
                &texture.0,
                Some(&area),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&area),
            );
        }
    }

    /// Draws the whole texture scaled into `area`.
    pub fn draw_scaled(&self, texture: &Texture, area: Rect) {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target.DrawBitmap(
                &texture.0,
                Some(&rect_f(area)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    pub fn fill(&self, area: Rect, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .FillRectangle(&rect_f(area), &self.brush(color)?)
        };
        Ok(())
    }

    /// Fills `area` with copies of `tile`, starting at its top-left corner.
    pub fn fill_tiled(&self, area: Rect, tile: &Texture) -> Result<()> {
        let extend = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: D2D1_EXTEND_MODE_WRAP,
            extendModeY: D2D1_EXTEND_MODE_WRAP,
            interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        };
        let start = D2D1_BRUSH_PROPERTIES {
            opacity: 1.0,
            transform: Matrix3x2::translation(area.left as f32, area.top as f32),
        };
        // SAFETY: both property structs live through the call.
        unsafe {
            let brush = self
                .target
                .CreateBitmapBrush(&tile.0, Some(&extend), Some(&start))?;
            self.target.FillRectangle(&rect_f(area), &brush);
        }
        Ok(())
    }

    pub fn fill_gradient(&self, area: Rect, radius: f32, stops: &[(f32, u32)]) -> Result<()> {
        let stops: Vec<_> = stops
            .iter()
            .map(|&(position, rgb)| D2D1_GRADIENT_STOP {
                position,
                color: Color::new(rgb, 1.0).into(),
            })
            .collect();
        let start = vector(Point {
            x: area.left,
            y: area.top,
        });
        let length = (area.width() + area.height()) as f32 / 2.0;
        // SAFETY: the stops and the brush properties live through their calls.
        unsafe {
            let stops = self.target.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: start,
                    endPoint: Vector2 {
                        x: start.x + length,
                        y: start.y + length,
                    },
                },
                None,
                &stops,
            )?;
            self.target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: rect_f(area),
                    radiusX: radius,
                    radiusY: radius,
                },
                &brush,
            );
        }
        Ok(())
    }

    pub fn fill_rounded(&self, area: Rect, radius: f32, color: Color) -> Result<()> {
        let shape = D2D1_ROUNDED_RECT {
            rect: rect_f(area),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .FillRoundedRectangle(&shape, &self.brush(color)?)
        };
        Ok(())
    }

    /// Outlines `area` just outside its edge, so no captured pixel is covered.
    pub fn outline(&self, area: Rect, width: f32, color: Color) -> Result<()> {
        let half = width / 2.0;
        let mut edge = rect_f(area);
        edge.left -= half;
        edge.top -= half;
        edge.right += half;
        edge.bottom += half;
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .DrawRectangle(&edge, &self.brush(color)?, width, None)
        };
        Ok(())
    }

    pub fn line(&self, from: Point, to: Point, width: f32, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .DrawLine(vector(from), vector(to), &self.brush(color)?, width, None)
        };
        Ok(())
    }

    pub fn fill_ellipse(&self, area: Rect, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .FillEllipse(&ellipse_in(area), &self.brush(color)?)
        };
        Ok(())
    }

    /// An ellipse whose stroke is centered on the edge of `area`.
    pub fn stroke_ellipse(&self, area: Rect, width: f32, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .DrawEllipse(&ellipse_in(area), &self.brush(color)?, width, None)
        };
        Ok(())
    }

    /// A box whose stroke is centered on the edge of `area`.
    pub fn stroke_rounded(&self, area: Rect, radius: f32, width: f32, color: Color) -> Result<()> {
        let shape = D2D1_ROUNDED_RECT {
            rect: rect_f(area),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .DrawRoundedRectangle(&shape, &self.brush(color)?, width, None)
        };
        Ok(())
    }

    /// Straight lines through `points`, with round ends and corners.
    pub fn stroke_path(&self, points: &[(f32, f32)], width: f32, color: Color) -> Result<()> {
        let path = self.path(points, false, |sink, rest| {
            // SAFETY: see the note on this impl.
            unsafe { sink.AddLines(rest) }
        })?;
        self.stroke(&path, width, color)
    }

    /// A smooth curve that follows `points`: it passes through the middle of
    /// each pair and bends at the points themselves.
    pub fn stroke_smooth(&self, points: &[Point], width: f32, color: Color) -> Result<()> {
        let points: Vec<_> = points.iter().map(|p| (p.x as f32, p.y as f32)).collect();
        let path = self.path(&points, false, |sink, rest| {
            for (i, &bend) in rest.iter().enumerate() {
                let end = rest.get(i + 1).map_or(bend, |next| Vector2 {
                    x: (bend.x + next.x) / 2.0,
                    y: (bend.y + next.y) / 2.0,
                });
                let curve = D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: bend,
                    point2: end,
                };
                // SAFETY: see the note on this impl.
                unsafe { sink.AddQuadraticBezier(&curve) };
            }
        })?;
        self.stroke(&path, width, color)
    }

    pub fn fill_polygon(&self, points: &[(f32, f32)], color: Color) -> Result<()> {
        let path = self.path(points, true, |sink, rest| {
            // SAFETY: see the note on this impl.
            unsafe { sink.AddLines(rest) }
        })?;
        // SAFETY: see the note on this impl.
        unsafe { self.target.FillGeometry(&path, &self.brush(color)?, None) };
        Ok(())
    }

    fn stroke(&self, path: &ID2D1PathGeometry, width: f32, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .DrawGeometry(path, &self.brush(color)?, width, &self.round)
        };
        Ok(())
    }

    /// `add` gets every point after the first. A single point becomes a dot.
    fn path(
        &self,
        points: &[(f32, f32)],
        filled: bool,
        add: impl FnOnce(&ID2D1GeometrySink, &[Vector2]),
    ) -> Result<ID2D1PathGeometry> {
        let points: Vec<_> = points.iter().map(|&(x, y)| Vector2 { x, y }).collect();
        let first = points.first().copied().unwrap_or_default();
        let rest = match points.get(1..) {
            Some(rest) if !rest.is_empty() => rest,
            _ => &[first],
        };
        let (begin, end) = if filled {
            (D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED)
        } else {
            (D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN)
        };
        // SAFETY: see the note on this impl.
        unsafe {
            let path = self.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(first, begin);
            add(&sink, rest);
            sink.EndFigure(end);
            sink.Close()?;
            Ok(path)
        }
    }

    pub fn draw_text(&self, text: &Text, at: Point, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target.DrawTextLayout(
                vector(at),
                &text.layout,
                &self.brush(color)?,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            )
        };
        Ok(())
    }
}

fn vector(p: Point) -> Vector2 {
    Vector2 {
        x: p.x as f32,
        y: p.y as f32,
    }
}

fn ellipse_in(area: Rect) -> D2D1_ELLIPSE {
    let (radius_x, radius_y) = (area.width() as f32 / 2.0, area.height() as f32 / 2.0);
    D2D1_ELLIPSE {
        point: Vector2 {
            x: area.left as f32 + radius_x,
            y: area.top as f32 + radius_y,
        },
        radiusX: radius_x,
        radiusY: radius_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redact;

    #[test]
    fn a_tiled_mosaic_looks_like_the_exported_one() {
        crate::platform::process::init_com();
        let mut exported = Image {
            width: 70,
            height: 50,
            pixels: vec![255; 70 * 50 * 4],
        };
        let area = Rect::new(7, 3, 52, 41);
        let shown = Graphics::new()
            .unwrap()
            .draw_on(&exported, |canvas| {
                canvas.fill_tiled(area, &canvas.texture(&redact::mosaic_tile())?)
            })
            .unwrap();
        redact::mosaic(&mut exported, area);
        assert!(shown == exported);
    }
}
