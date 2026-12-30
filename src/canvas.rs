//! Transparent drawing on a window: Direct2D on a swap chain that DirectComposition blends with what is behind.
//! The processor draws it: waking up a graphics card can take 0.2 s, ten times longer than everything else.
//! All sizes are physical pixels.

use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::{E_POINTER, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Device, ID2D1DeviceContext, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup, IDCompositionTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use crate::region::Region;
use crate::theme::Color;

const FONT: PCWSTR = w!("Segoe UI Variable Text");
const ICONS: PCWSTR = w!("Segoe Fluent Icons");
const FADE_SECONDS: f32 = 0.12;
pub const FADE_MILLISECONDS: u32 = (FADE_SECONDS * 1000.0) as u32;

/// How a line of text is set.
#[derive(Clone, Copy)]
struct Style {
    alignment: DWRITE_TEXT_ALIGNMENT,
    weight: DWRITE_FONT_WEIGHT,
}

const CENTERED: Style = Style {
    alignment: DWRITE_TEXT_ALIGNMENT_CENTER,
    weight: DWRITE_FONT_WEIGHT_NORMAL,
};
const LEFT: Style = Style {
    alignment: DWRITE_TEXT_ALIGNMENT_LEADING,
    ..CENTERED
};
const RIGHT: Style = Style {
    alignment: DWRITE_TEXT_ALIGNMENT_TRAILING,
    ..CENTERED
};

/// A size in DIPs, in the pixels of a monitor with that scale.
pub fn px(dips: f32, scale: f32) -> i32 {
    (dips * scale).round() as i32
}

/// What every canvas of a thread shares.
#[derive(Clone)]
pub struct Graphics {
    device: ID3D11Device,
    direct2d: ID2D1Device,
    write: IDWriteFactory,
    composition: IDCompositionDevice,
}

impl Graphics {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device: ID3D11Device = device.ok_or(E_POINTER)?;
            let dxgi: IDXGIDevice = device.cast()?;
            Ok(Self {
                direct2d: D2D1CreateDevice(&dxgi, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                composition: DCompositionCreateDevice(&dxgi)?,
                device,
            })
        }
    }

    /// For a window of that size, made with `WS_EX_NOREDIRECTIONBITMAP`.
    pub fn canvas(&self, window: HWND, width: i32, height: i32) -> Result<Canvas> {
        unsafe {
            let factory: IDXGIFactory2 = self
                .device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .GetParent()?;
            let chain = factory.CreateSwapChainForComposition(
                &self.device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: width as u32,
                    Height: height as u32,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let context = self
                .direct2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let buffer: IDXGISurface = chain.GetBuffer(0)?;
            let bitmap = context.CreateBitmapFromDxgiSurface(
                &buffer,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            context.SetTarget(&bitmap);
            // ClearType needs something opaque behind.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let opacity = self.composition.CreateEffectGroup()?;
            let visual = self.composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            visual.SetEffect(&opacity)?;
            let target = self.composition.CreateTargetForHwnd(window, true)?;
            target.SetRoot(&visual)?;
            self.composition.Commit()?;
            Ok(Canvas {
                graphics: self.clone(),
                context,
                chain,
                opacity,
                _target: target,
            })
        }
    }

    /// Width and height of one line of text.
    pub fn measure(&self, text: &str, size: f32) -> Result<(i32, i32)> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let format = self.format(FONT, size, CENTERED)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            self.write
                .CreateTextLayout(&text, &format, 10_000.0, 1_000.0)?
                .GetMetrics(&mut metrics)?;
        }
        Ok((metrics.width.ceil() as i32, metrics.height.ceil() as i32))
    }

    /// One line, cut with an ellipsis if it does not fit.
    fn format(&self, font: PCWSTR, size: f32, style: Style) -> Result<IDWriteTextFormat> {
        unsafe {
            let format = self.write.CreateTextFormat(
                font,
                None,
                style.weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )?;
            format.SetTextAlignment(style.alignment)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            let ellipsis = self.write.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&trimming, &ellipsis)?;
            Ok(format)
        }
    }
}

pub struct Canvas {
    graphics: Graphics,
    context: ID2D1DeviceContext,
    chain: IDXGISwapChain1,
    opacity: IDCompositionEffectGroup,
    _target: IDCompositionTarget,
}

impl Canvas {
    /// Width and height of one line of text.
    pub fn measure(&self, text: &str, size: f32) -> Result<(i32, i32)> {
        self.graphics.measure(text, size)
    }

    /// Replaces what the window shows with what `paint` draws over nothing.
    pub fn draw(&self, paint: impl FnOnce(&Paint) -> Result<()>) -> Result<()> {
        unsafe {
            let brush = self
                .context
                .CreateSolidColorBrush(&Color::default(), None)?;
            self.context.BeginDraw();
            self.context.Clear(None);
            let painted = paint(&Paint {
                canvas: self,
                brush,
            });
            self.context.EndDraw(None, None)?;
            painted?;
            self.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    /// Goes from one opacity to another without this process drawing anything.
    pub fn fade(&self, from: f32, to: f32) -> Result<()> {
        unsafe {
            let animation = self.graphics.composition.CreateAnimation()?;
            animation.AddCubic(0.0, from, (to - from) / FADE_SECONDS, 0.0, 0.0)?;
            animation.End(FADE_SECONDS.into(), to)?;
            self.opacity.SetOpacity(&animation)?;
            self.graphics.composition.Commit()
        }
    }
}

/// What can be drawn while a canvas is being painted.
pub struct Paint<'a> {
    canvas: &'a Canvas,
    brush: ID2D1SolidColorBrush,
}

impl Paint<'_> {
    /// Makes `area` see-through again.
    pub fn clear(&self, area: Region) {
        let context = &self.canvas.context;
        unsafe {
            context.PushAxisAlignedClip(&rect(area), D2D1_ANTIALIAS_MODE_ALIASED);
            context.Clear(None);
            context.PopAxisAlignedClip();
        }
    }

    pub fn fill(&self, area: Region, radius: f32, color: Color) {
        let shape = D2D1_ROUNDED_RECT {
            rect: rect(area),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.brush.SetColor(&color);
            self.canvas
                .context
                .FillRoundedRectangle(&shape, &self.brush);
        }
    }

    /// An outline just inside `area`.
    pub fn stroke(&self, area: Region, radius: f32, width: f32, color: Color) {
        let mut inside = rect(area);
        inside.left += width / 2.0;
        inside.top += width / 2.0;
        inside.right -= width / 2.0;
        inside.bottom -= width / 2.0;
        let shape = D2D1_ROUNDED_RECT {
            rect: inside,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.brush.SetColor(&color);
            self.canvas
                .context
                .DrawRoundedRectangle(&shape, &self.brush, width, None);
        }
    }

    /// One line in the middle of `area`.
    pub fn text(&self, text: &str, area: Region, size: f32, color: Color) -> Result<()> {
        self.line(FONT, text, area, size, color, CENTERED)
    }

    /// One line from the left edge of `area`.
    pub fn text_left(&self, text: &str, area: Region, size: f32, color: Color) -> Result<()> {
        self.line(FONT, text, area, size, color, LEFT)
    }

    /// One line up to the right edge of `area`.
    pub fn text_right(&self, text: &str, area: Region, size: f32, color: Color) -> Result<()> {
        self.line(FONT, text, area, size, color, RIGHT)
    }

    /// Like `text_left`, in semibold.
    pub fn title(&self, text: &str, area: Region, size: f32, color: Color) -> Result<()> {
        let style = Style {
            weight: DWRITE_FONT_WEIGHT_SEMI_BOLD,
            ..LEFT
        };
        self.line(FONT, text, area, size, color, style)
    }

    pub fn icon(&self, glyph: &str, area: Region, size: f32, color: Color) -> Result<()> {
        self.line(ICONS, glyph, area, size, color, CENTERED)
    }

    fn line(
        &self,
        font: PCWSTR,
        text: &str,
        area: Region,
        size: f32,
        color: Color,
        style: Style,
    ) -> Result<()> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let format = self.canvas.graphics.format(font, size, style)?;
        unsafe {
            self.brush.SetColor(&color);
            self.canvas.context.DrawText(
                &text,
                &format,
                &rect(area),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }
}

fn rect(area: Region) -> D2D_RECT_F {
    D2D_RECT_F {
        left: area.x as f32,
        top: area.y as f32,
        right: area.right() as f32,
        bottom: area.bottom() as f32,
    }
}
