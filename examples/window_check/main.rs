//! Shares a zone and captures its window as a call app would, to check that it follows the screen.
//!
//! It shows a small square that changes color, and only reads the pixel in the middle of it.

mod graphics_capture;

use std::ops::RangeInclusive;
use std::thread;
use std::time::{Duration, Instant};

use graphics_capture::GraphicsCapture;
use pickyzone::gpu::Gpu;
use pickyzone::monitor::Monitor;
use pickyzone::region::{Region, Zone};
use pickyzone::sharing::Sharing;
use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, PeekMessageW, SetWindowPos, MSG, PM_REMOVE, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};

const SIDE: i32 = 160;
const STEP: Duration = Duration::from_millis(150);

fn main() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let monitor = Monitor::under_cursor()?;
    let zone = Region::widescreen(monitor.bounds, Zone::Center);
    let square = Region {
        x: zone.x + (zone.width - SIDE) / 2,
        y: zone.y + 40,
        width: SIDE,
        height: SIDE,
    };
    let marker = open_marker(square)?;
    println!("before: {} MB", private_megabytes()?);

    // While another thread prepares the graphics, this one may already be closing the window.
    for cycle in 0..20 {
        let sharing = Sharing::start(marker, monitor, zone)?;
        paint(marker, [0, 0, 0]);
        thread::sleep(Duration::from_millis(cycle * 20));
        drop(sharing);
        if cycle % 5 == 4 {
            println!("after {} cycles: {} MB", cycle + 1, private_megabytes()?);
        }
    }

    let mut sharing = Sharing::start(marker, monitor, zone)?;
    let mut check = Check::new(marker, monitor, &sharing, zone, square)?;
    check.count("sharing", 1..=20)?;
    sharing.toggle_pause();
    check.count("paused, none expected", 21..=25)?;
    sharing.toggle_pause();
    check.count("resumed", 26..=30)?;
    // The square stays inside the zone, and so does the pixel that is read if the zone moves with it.
    sharing.hold();
    check.count("held to move it, none expected", 31..=35)?;
    let moved = zone.moved(monitor.bounds, (-300, 0));
    let square = place(marker, square.moved(monitor.bounds, (-300, 0)))?;
    check.count("square moved, still held, none expected", 1..=5)?;
    sharing.release(moved);
    check.count("moved, in the same window", 6..=15)?;
    sharing.toggle_pause();
    sharing.hold();
    let square = place(marker, square.moved(monitor.bounds, (300, 0)))?;
    sharing.release(zone);
    check.count("moved while paused, none expected", 16..=20)?;
    sharing.toggle_pause();
    check.count("resumed after moving it", 21..=30)?;
    // Another size, and the square in another place of it.
    let smaller = Region {
        x: zone.x + 200,
        y: zone.y,
        width: 1920,
        height: 1080,
    };
    drop(check);
    sharing.show(monitor, smaller)?;
    let mut check = Check::new(marker, monitor, &sharing, smaller, square)?;
    check.count("another zone", 31..=40)?;
    println!("sharing: {} MB", private_megabytes()?);
    drop(check);
    drop(sharing);
    println!("stopped: {} MB", private_megabytes()?);
    Ok(())
}

struct Check {
    marker: HWND,
    gpu: Gpu,
    call: GraphicsCapture,
    target: ID3D11Texture2D,
}

impl Check {
    fn new(
        marker: HWND,
        monitor: Monitor,
        sharing: &Sharing,
        zone: Region,
        square: Region,
    ) -> Result<Self> {
        let gpu = Gpu::for_monitor(monitor.handle)?;
        let pixel = Region {
            x: square.x - zone.x + SIDE / 2,
            y: square.y - zone.y + SIDE / 2,
            width: 1,
            height: 1,
        };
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
        Ok(Self {
            marker,
            call: GraphicsCapture::of_window(gpu.clone(), sharing.window(), pixel)?,
            gpu,
            target,
        })
    }

    /// Paints one color per step and counts those that reach the call.
    fn count(&mut self, name: &str, steps: RangeInclusive<u8>) -> Result<()> {
        let total = steps.len();
        let mut delays = Vec::new();
        // Lets the last command take effect.
        paint(self.marker, [0, 0, 0]);
        thread::sleep(STEP * 2);
        for step in steps {
            // Green tells the step. Red and blue tell the square from anything else.
            let color = [200, step * 6, 90];
            paint(self.marker, color);
            let start = Instant::now();
            let mut arrived = false;
            while start.elapsed() < STEP {
                if self
                    .call
                    .copy_next(&self.target, Duration::from_millis(5))?
                    && !arrived
                    && read(&self.gpu, &self.target)? == color
                {
                    arrived = true;
                    delays.push(start.elapsed().as_millis());
                }
            }
        }
        delays.sort_unstable();
        println!(
            "{name}: {} of {total} changes, median delay {:?} ms",
            delays.len(),
            delays.get(delays.len() / 2)
        );
        Ok(())
    }
}

fn private_megabytes() -> Result<usize> {
    let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of_val(&memory) as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut memory).cast(), size)? };
    Ok(memory.PrivateUsage / (1024 * 1024))
}

fn place(marker: HWND, at: Region) -> Result<Region> {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(marker, None, at.x, at.y, 0, 0, flags)? };
    Ok(at)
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
