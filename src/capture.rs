//! The picture of the screen, with DXGI desktop duplication: it never adds a border as `Windows.Graphics.Capture`
//! may, but the cursor has to be drawn here.

use std::thread;
use std::time::Duration;

use windows::core::{Error, Interface, Owned, Result};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_RESOURCE_MISC_GDI_COMPATIBLE,
    D3D11_TEXTURE2D_DESC,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIOutputDuplication, IDXGISurface1, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, HCURSOR,
    ICONINFO,
};

use crate::gpu::Gpu;
use crate::region::Region;

/// Around the hot spot. Enough to notice a cursor that enters or leaves the region.
const CURSOR_REACH: i32 = 128;

pub struct Duplication {
    gpu: Gpu,
    /// `None` while Windows shows something no app can capture, such as the lock screen.
    duplication: Option<IDXGIOutputDuplication>,
    /// Measured from the corner of the desktop, as the cursor is.
    region: Region,
    monitor: Region,
    /// The region without the cursor, to redraw it when only the mouse moved.
    clean: ID3D11Texture2D,
    /// Where GDI draws the cursor, because it cannot do it on the buffers of a modern window.
    canvas: ID3D11Texture2D,
    has_picture: bool,
    cursor_was_inside: bool,
}

impl Duplication {
    /// Both `region` and `monitor` are measured from the corner of the desktop.
    pub fn new(gpu: Gpu, monitor: Region, region: Region) -> Result<Self> {
        let duplication = unsafe { gpu.output.DuplicateOutput(&gpu.device)? };
        let rotation = unsafe { duplication.GetDesc() }.Rotation;
        // shortcut: the picture comes unrotated, turn it when a vertical monitor has to be supported.
        if ![DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_MODE_ROTATION_IDENTITY].contains(&rotation) {
            return Err(Error::new(E_NOTIMPL, "rotated monitors are not supported"));
        }
        let description = D3D11_TEXTURE2D_DESC {
            Width: region.width as u32,
            Height: region.height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        Ok(Self {
            duplication: Some(duplication),
            clean: gpu.texture(&description)?,
            canvas: gpu.texture(&D3D11_TEXTURE2D_DESC {
                MiscFlags: D3D11_RESOURCE_MISC_GDI_COMPATIBLE.0 as u32,
                ..description
            })?,
            gpu,
            region,
            monitor,
            has_picture: false,
            cursor_was_inside: false,
        })
    }

    /// Waits up to `timeout` for a change and copies it to `target`. False if there was none.
    pub fn copy_next(&mut self, target: &ID3D11Texture2D, timeout: Duration) -> Result<bool> {
        let Some(duplication) = self.duplication.clone() else {
            // Windows refuses until the user is back on the desktop.
            thread::sleep(timeout);
            self.duplication = unsafe { self.gpu.output.DuplicateOutput(&self.gpu.device) }.ok();
            return Ok(false);
        };
        let (picture, mouse) = match self.acquire(&duplication, timeout) {
            Ok(changes) => changes,
            Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
            Err(error) if error.code() == DXGI_ERROR_ACCESS_LOST => {
                self.duplication = None;
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        self.has_picture |= picture;
        // A cursor that cannot be read is no reason to stop sharing.
        let cursor = Cursor::read(self.region).unwrap_or_default();
        let mouse = mouse && (cursor.is_some() || self.cursor_was_inside);
        if !self.has_picture || !(picture || mouse) {
            return Ok(false);
        }
        self.cursor_was_inside = cursor.is_some();
        self.draw(cursor, target)?;
        Ok(true)
    }

    /// Updates `clean` and says whether the picture and the mouse changed.
    fn acquire(
        &mut self,
        duplication: &IDXGIOutputDuplication,
        timeout: Duration,
    ) -> Result<(bool, bool)> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        unsafe {
            duplication.AcquireNextFrame(timeout.as_millis() as u32, &mut info, &mut resource)?;
        }
        let picture = info.LastPresentTime != 0;
        let copied = match resource {
            Some(resource) if picture => resource.cast().map(|desktop| {
                let area = self.region.relative_to(self.monitor);
                self.gpu.crop(&desktop, area, &self.clean);
            }),
            _ => Ok(()),
        };
        // Windows gives no more frames until this one is returned, even after an error.
        unsafe { duplication.ReleaseFrame()? };
        copied?;
        Ok((picture, info.LastMouseUpdateTime != 0))
    }

    fn draw(&self, cursor: Option<Cursor>, target: &ID3D11Texture2D) -> Result<()> {
        let context = &self.gpu.context;
        let Some(cursor) = cursor else {
            unsafe { context.CopyResource(target, &self.clean) };
            return Ok(());
        };
        unsafe {
            context.CopyResource(&self.canvas, &self.clean);
            let surface: IDXGISurface1 = self.canvas.cast()?;
            let canvas = surface.GetDC(false)?;
            let drawn = DrawIconEx(
                canvas,
                cursor.x - self.region.x,
                cursor.y - self.region.y,
                cursor.handle.into(),
                0,
                0,
                0,
                None,
                DI_NORMAL,
            );
            surface.ReleaseDC(None)?;
            drawn?;
            context.CopyResource(target, &self.canvas);
        }
        Ok(())
    }
}

/// The corner of the cursor picture, measured from the corner of the desktop.
struct Cursor {
    handle: HCURSOR,
    x: i32,
    y: i32,
}

impl Cursor {
    /// `None` if it is hidden or away from `region`.
    fn read(region: Region) -> Result<Option<Self>> {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetCursorInfo(&mut info)? };
        let at = info.ptScreenPos;
        let near = (region.x - CURSOR_REACH..region.right() + CURSOR_REACH).contains(&at.x)
            && (region.y - CURSOR_REACH..region.bottom() + CURSOR_REACH).contains(&at.y);
        if info.flags != CURSOR_SHOWING || !near {
            return Ok(None);
        }
        let mut icon = ICONINFO::default();
        unsafe {
            GetIconInfo(info.hCursor.into(), &mut icon)?;
            // Windows hands over copies of both pictures: dropping them here frees them.
            drop((Owned::new(icon.hbmMask), Owned::new(icon.hbmColor)));
        }
        Ok(Some(Self {
            handle: info.hCursor,
            x: at.x - icon.xHotspot as i32,
            y: at.y - icon.yHotspot as i32,
        }))
    }
}
