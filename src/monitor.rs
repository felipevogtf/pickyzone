//! The monitor to share from.

use windows::core::Result;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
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

    /// False once it is unplugged, or has another size or place.
    pub fn is_current(self) -> bool {
        bounds(self.handle).is_ok_and(|now| now == self.bounds)
    }
}

fn bounds(handle: HMONITOR) -> Result<Region> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(handle, &mut info).ok()? };
    let area = info.rcMonitor;
    Ok(Region {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    })
}
