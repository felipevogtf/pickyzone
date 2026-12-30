#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;

use sharezone::{app, session};
use windows::core::{w, Owned, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

fn main() -> Result<()> {
    // Otherwise Windows scales the sizes and the text gets blurry.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };

    let is_session = env::args().any(|argument| argument == session::ARGUMENT);
    let name = if is_session {
        w!("Local\\ShareZoneSession")
    } else {
        w!("Local\\ShareZone")
    };
    // One of each at most.
    let _only_one = unsafe { Owned::new(CreateMutexW(None, false, name)?) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }
    if is_session {
        session::run()
    } else {
        app::run()
    }
}
