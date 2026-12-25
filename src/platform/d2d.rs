//! A small safe drawing layer over Direct2D and DirectWrite.
//! One drawing unit is one physical pixel.

use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::window::WindowRef;
use crate::geometry::{Point, Rect};
use crate::image::Image;

const DPI: f32 = 96.0;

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
        Ok(Canvas {
            target,
            dwrite: self.dwrite.clone(),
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

pub enum Frame {
    Shown,
    /// The graphics device was lost: create the canvas and textures again.
    DeviceLost,
}

pub struct Canvas {
    target: ID2D1HwndRenderTarget,
    dwrite: IDWriteFactory,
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
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: see the note on this impl.
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )?;
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, f32::MAX, f32::MAX)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(Text {
                layout,
                width: metrics.width.ceil() as i32,
                height: metrics.height.ceil() as i32,
            })
        }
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

    /// Moves everything drawn from now on `dx` pixels to the right.
    pub fn shift_right(&self, dx: i32) {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .SetTransform(&Matrix3x2::translation(dx as f32, 0.0))
        };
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

    /// Fills a circle with the texture magnified `zoom` times, so that the pixel
    /// `focus` sits in the middle.
    pub fn draw_magnified(
        &self,
        texture: &Texture,
        focus: Point,
        center: Point,
        radius: i32,
        zoom: i32,
    ) -> Result<()> {
        let zoom = zoom as f32;
        let shift = |center: i32, focus: i32| center as f32 - (focus as f32 + 0.5) * zoom;
        // SAFETY: see the note on this impl.
        unsafe {
            let brush = self.target.CreateBitmapBrush(
                &texture.0,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES {
                    interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    ..Default::default()
                }),
                Some(&D2D1_BRUSH_PROPERTIES {
                    opacity: 1.0,
                    transform: Matrix3x2 {
                        m11: zoom,
                        m12: 0.0,
                        m21: 0.0,
                        m22: zoom,
                        m31: shift(center.x, focus.x),
                        m32: shift(center.y, focus.y),
                    },
                }),
            )?;
            self.target.FillEllipse(&circle(center, radius), &brush);
        }
        Ok(())
    }

    pub fn fill(&self, area: Rect, color: Color) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .FillRectangle(&rect_f(area), &self.brush(color)?)
        };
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

    pub fn outline_circle(
        &self,
        center: Point,
        radius: i32,
        width: f32,
        color: Color,
    ) -> Result<()> {
        // SAFETY: see the note on this impl.
        unsafe {
            self.target
                .DrawEllipse(&circle(center, radius), &self.brush(color)?, width, None)
        };
        Ok(())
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

fn circle(center: Point, radius: i32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: vector(center),
        radiusX: radius as f32,
        radiusY: radius as f32,
    }
}
