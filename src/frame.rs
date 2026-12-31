//! The border around the shared region. Only who shares sees it.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, InvalidateRect, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, SetLayeredWindowAttributes, ShowWindow, LWA_ALPHA, SW_SHOWNOACTIVATE, WM_CLOSE,
    WM_ERASEBKGND, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};

use crate::region::Region;
use crate::theme::{colorref, Color};
use crate::window::{self, exclude_from_capture, Handler, Window};

const CLASS: PCWSTR = w!("PickyZoneFrame");

/// Four thin windows, so the middle of the region stays free for the mouse.
pub struct Frame {
    strips: Vec<Window<Strip>>,
    thickness: i32,
}

impl Frame {
    pub fn open(region: Region, thickness: i32, color: Color) -> Result<Self> {
        // Layered and transparent together let clicks through to what is behind.
        let style =
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let color = colorref(color);
        let strips = region
            .edges(thickness)
            .into_iter()
            .map(|edge| {
                let strip = Window::open(CLASS, style, edge, |window| {
                    exclude_from_capture(window)?;
                    unsafe {
                        SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
                    }
                    Ok(Strip { window, color })
                })?;
                let _ = unsafe { ShowWindow(strip.handle(), SW_SHOWNOACTIVATE) };
                Ok(strip)
            })
            .collect::<Result<_>>()?;
        Ok(Self { strips, thickness })
    }

    /// Around `region`, which has the size of the first one.
    pub fn move_to(&self, region: Region) {
        for (strip, edge) in self.strips.iter().zip(region.edges(self.thickness)) {
            window::move_to(strip.handle(), edge);
        }
    }

    pub fn set_color(&self, color: Color) {
        for strip in &self.strips {
            strip.handler().borrow_mut().color = colorref(color);
            let _ = unsafe { InvalidateRect(Some(strip.handle()), None, true) };
        }
    }
}

struct Strip {
    window: HWND,
    color: COLORREF,
}

impl Handler for Strip {
    fn handle(&mut self, message: u32, wparam: WPARAM, _: LPARAM) -> bool {
        match message {
            WM_ERASEBKGND => unsafe {
                let mut area = RECT::default();
                if let Err(error) = GetClientRect(self.window, &mut area) {
                    eprintln!("could not paint the border: {error}");
                }
                let brush = CreateSolidBrush(self.color);
                FillRect(HDC(wparam.0 as _), &area, brush);
                let _ = DeleteObject(brush.into());
                true
            },
            // It goes away with the sharing, not on its own.
            WM_CLOSE => true,
            _ => false,
        }
    }
}
