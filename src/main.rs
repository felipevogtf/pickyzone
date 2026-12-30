#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;

use pickyzone::{app, autostart, instance_name, panel, session};
use windows::core::{Owned, Result};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

fn main() -> Result<()> {
    // Otherwise Windows scales the sizes and the text gets blurry.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };

    let is_session = env::args().any(|argument| argument == session::ARGUMENT);
    let is_settings = env::args().any(|argument| argument == panel::ARGUMENT);
    let name = if is_session {
        instance_name("Local\\PickyZoneSession")
    } else if is_settings {
        instance_name("Local\\PickyZoneSettings")
    } else {
        instance_name("Local\\PickyZone")
    };
    // One of each at most.
    let _only_one = unsafe { Owned::new(CreateMutexW(None, false, &name)?) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Running the program again is asking for the selector, or for the settings.
        if is_settings {
            panel::activate_running();
        // Another copy may start with Windows too: that is not asking for anything.
        } else if !is_session && !autostart::is_starting() {
            app::activate_running();
        }
        return Ok(());
    }
    if is_session {
        session::run()
    } else if is_settings {
        panel::run()
    } else {
        app::run()
    }
}
