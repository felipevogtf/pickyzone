//! The monitor to share from.

use windows::core::Result;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::region::Region;

#[derive(Debug, Clone, Copy)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub bounds: Region,
}

// The handle only names the monitor: any thread can use it.
unsafe impl Send for Monitor {}

impl Monitor {
    pub fn under_cursor() -> Result<Self> {
        let mut cursor = POINT::default();
        let handle = unsafe {
            GetCursorPos(&mut cursor)?;
            MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY)
        };
        Ok(Self {
            handle,
            bounds: bounds(handle)?,
        })
    }

    /// What the taskbar and docked windows leave free.
    pub fn work_area(self) -> Result<Region> {
        Ok(region(info(self.handle)?.rcWork))
    }

    /// Physical pixels per DIP, as set for this monitor.
    pub fn scale(self) -> f32 {
        let (mut dpi, mut same) = (96, 96);
        if let Err(error) =
            unsafe { GetDpiForMonitor(self.handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) }
        {
            eprintln!("could not read the scale of the monitor: {error}");
        }
        dpi as f32 / 96.0
    }

    /// False once it is unplugged, or has another size or place.
    pub fn is_current(self) -> bool {
        bounds(self.handle).is_ok_and(|now| now == self.bounds)
    }
}

fn bounds(handle: HMONITOR) -> Result<Region> {
    Ok(region(info(handle)?.rcMonitor))
}

fn info(handle: HMONITOR) -> Result<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(handle, &mut info).ok()? };
    Ok(info)
}

fn region(area: RECT) -> Region {
    Region {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    }
}
