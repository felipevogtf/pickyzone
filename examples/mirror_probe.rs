//! Shares a fixed zone, to try each way of capturing and each place for the window in real calls.
//!
//! `cargo run --release --example mirror_probe -- [duplication|graphics] [behind|outside|edge] [left|center|right] [seconds]`

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use std::{env, io, thread};

use sharezone::capture::{Duplication, GraphicsCapture};
use sharezone::gpu::Gpu;
use sharezone::mirror::Mirror;
use sharezone::monitor::Monitor;
use sharezone::region::{Region, Zone};
use sharezone::share;
use windows::core::Result;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, GetSystemMetrics, PostThreadMessageW, MSG, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_QUIT,
};

fn main() -> Result<()> {
    let options: Vec<String> = env::args().skip(1).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    let seconds = options.iter().find_map(|option| option.parse::<u64>().ok());
    let graphics = has("graphics");

    // Otherwise Windows scales the sizes and the text gets blurry.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let monitor = Monitor::under_cursor()?;
    let zone = if has("left") {
        Zone::Left
    } else if has("right") {
        Zone::Right
    } else {
        Zone::Center
    };
    let region = Region::widescreen(monitor.bounds, zone);
    let place = place(region, has("outside"), has("edge"));

    let gpu = Gpu::for_monitor(monitor.handle)?;
    let hdr =
        unsafe { gpu.output.GetDesc1()? }.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    println!("zone {region:?}\nwindow {place:?}\nHDR {hdr}\nPress Enter to stop.");

    let mirror = Mirror::open(place)?;
    let screen = mirror.screen(&gpu, region)?;
    let stop = AtomicBool::new(false);
    let main_thread = unsafe { GetCurrentThreadId() };
    let monitor_handle = monitor.handle.0 as isize;
    thread::spawn(move || {
        // Without a console there is no Enter to wait for.
        if io::stdin()
            .read_line(&mut String::new())
            .is_ok_and(|read| read > 0)
        {
            quit(main_thread);
        }
    });
    if let Some(seconds) = seconds {
        thread::spawn(move || {
            thread::sleep(std::time::Duration::from_secs(seconds));
            quit(main_thread);
        });
    }

    let start = Instant::now();
    let shown = thread::scope(|scope| {
        let sharing = scope.spawn(|| {
            let shown = if graphics {
                let handle = HMONITOR(monitor_handle as _);
                let area = region.relative_to(monitor.bounds);
                GraphicsCapture::of_monitor(gpu.clone(), handle, area)
                    .and_then(|mut source| share::run(&mut source, &screen, &stop))
            } else {
                Duplication::new(gpu.clone(), monitor.bounds, region)
                    .and_then(|mut source| share::run(&mut source, &screen, &stop))
            };
            quit(main_thread);
            shown
        });
        run_messages();
        stop.store(true, Ordering::Relaxed);
        sharing.join().expect("the sharing thread panicked")
    })?;
    let elapsed = start.elapsed().as_secs_f64();
    println!("{shown} frames, {:.1} per second", shown as f64 / elapsed);
    Ok(())
}

fn place(region: Region, outside: bool, edge: bool) -> Region {
    let (x, y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if outside {
        Region {
            x: x + width + 100,
            y,
            ..region
        }
    } else if edge {
        // One pixel stays on the desktop, in the corner.
        Region {
            x: x + width - 1,
            y: y + height - 1,
            ..region
        }
    } else {
        region
    }
}

fn run_messages() {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&message) };
    }
}

fn quit(thread: u32) {
    // It fails when the program is already closing.
    let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
}
