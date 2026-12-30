//! Captures the shared window as a call app would, and checks that it follows the screen.
//!
//! Run it while `mirror_probe` shares the zone in the center. It shows a small square that changes
//! color there, and only reads the pixel in the middle of it.

use std::collections::HashSet;
use std::thread;
use std::time::{Duration, Instant};

use sharezone::capture::{GraphicsCapture, Source};
use sharezone::gpu::Gpu;
use sharezone::mirror;
use sharezone::monitor::Monitor;
use sharezone::region::{Region, Zone};
use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, FindWindowW, PeekMessageW, MSG, PM_REMOVE, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const SIDE: i32 = 160;
const STEPS: u8 = 40;
const STEP: Duration = Duration::from_millis(150);

fn main() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let monitor = Monitor::under_cursor()?;
    let zone = Region::widescreen(monitor.bounds, Zone::Center);
    let shared = unsafe { FindWindowW(None, mirror::TITLE)? };
    let square = Region {
        x: zone.x + (zone.width - SIDE) / 2,
        y: zone.y + 40,
        width: SIDE,
        height: SIDE,
    };
    let marker = open_marker(square)?;
    let pixel = Region {
        x: square.x - zone.x + SIDE / 2,
        y: square.y - zone.y + SIDE / 2,
        width: 1,
        height: 1,
    };

    let gpu = Gpu::for_monitor(monitor.handle)?;
    let target = gpu.texture(&D3D11_TEXTURE2D_DESC {
        Width: 1,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    })?;
    let mut call = GraphicsCapture::of_window(gpu.clone(), shared, pixel)?;

    let mut seen = HashSet::new();
    let mut delays = Vec::new();
    for step in 1..=STEPS {
        // Green tells the step. Red and blue tell the square from anything else.
        let color = [200, step * 6, 90];
        paint(marker, color);
        let start = Instant::now();
        while start.elapsed() < STEP {
            if call.copy_next(&target, Duration::from_millis(5))?
                && read(&gpu, &target)? == color
                && seen.insert(step)
            {
                delays.push(start.elapsed().as_millis());
            }
        }
    }
    delays.sort_unstable();
    println!("{} of {STEPS} changes reached the call", seen.len());
    if let (Some(median), Some(worst)) = (delays.get(delays.len() / 2), delays.last()) {
        println!("delay: median {median} ms, worst {worst} ms");
    }
    thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn open_marker(at: Region) -> Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            None,
            WS_POPUP | WS_VISIBLE,
            at.x,
            at.y,
            at.width,
            at.height,
            None,
            None,
            None,
            None,
        )
    }
}

fn paint(marker: HWND, [red, green, blue]: [u8; 3]) {
    let area = RECT {
        left: 0,
        top: 0,
        right: SIDE,
        bottom: SIDE,
    };
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
        let brush = CreateSolidBrush(COLORREF(u32::from_le_bytes([red, green, blue, 0])));
        let canvas = GetDC(Some(marker));
        FillRect(canvas, &area, brush);
        ReleaseDC(Some(marker), canvas);
        let _ = DeleteObject(brush.into());
    }
}

/// Red, green and blue.
fn read(gpu: &Gpu, pixel: &ID3D11Texture2D) -> Result<[u8; 3]> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe {
        gpu.context
            .Map(pixel, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let [blue, green, red, _] = *mapped.pData.cast::<[u8; 4]>();
        gpu.context.Unmap(pixel, 0);
        Ok([red, green, blue])
    }
}
