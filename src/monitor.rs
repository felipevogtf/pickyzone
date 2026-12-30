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

impl Monitor {
    pub fn under_cursor() -> Result<Self> {
        let mut cursor = POINT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let handle = unsafe {
            GetCursorPos(&mut cursor)?;
            let handle = MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY);
            GetMonitorInfoW(handle, &mut info).ok()?;
            handle
        };
        let area = info.rcMonitor;
        Ok(Self {
            handle,
            bounds: Region {
                x: area.left,
                y: area.top,
                width: area.right - area.left,
                height: area.bottom - area.top,
            },
        })
    }
}
