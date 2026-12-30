//! The process that shares. It ends when the sharing does, and with it goes all the graphics memory.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, PostQuitMessage,
    WM_APP, WM_CLOSE, WM_DISPLAYCHANGE, WM_HOTKEY,
};

use crate::mirror;
use crate::monitor::Monitor;
use crate::region::{Region, Zone};
use crate::sharing::Sharing;
use crate::window;

/// Starts this program as a session.
pub const ARGUMENT: &str = "--session";

const CLASS: PCWSTR = w!("ShareZoneSession");
const PAUSE: i32 = 1;

/// The shortcut was pressed again.
const WAKE: u32 = WM_APP + 1;

struct Session {
    sharing: Sharing,
}

/// Tells the open session that the shortcut was pressed. False if there is none.
pub fn wake() -> bool {
    unsafe {
        let Ok(session) = FindWindowW(CLASS, None) else {
            return false;
        };
        let mut process = 0;
        GetWindowThreadProcessId(session, Some(&mut process));
        if let Err(error) = AllowSetForegroundWindow(process) {
            eprintln!("the session may stay without the keyboard: {error}");
        }
        PostMessageW(Some(session), WAKE, WPARAM(0), LPARAM(0)).is_ok()
    }
}

pub fn run() -> Result<()> {
    window::run(CLASS, |window| {
        register_shortcut(window);
        // shortcut: always the center zone, until there is a selector (phase 2 of the plan).
        let monitor = Monitor::under_cursor()?;
        let region = Region::widescreen(monitor.bounds, Zone::Center);
        Ok(Session {
            sharing: Sharing::start(window, monitor, region)?,
        })
    })
}

/// Only while sharing, so other apps can use it the rest of the time.
fn register_shortcut(window: HWND) {
    let modifiers = MOD_WIN | MOD_SHIFT | MOD_NOREPEAT;
    if let Err(error) = unsafe { RegisterHotKey(Some(window), PAUSE, modifiers, b'X'.into()) } {
        eprintln!("another app uses Win + Shift + X: {error}");
    }
}

impl window::Handler for Session {
    fn handle(&mut self, message: u32, _: WPARAM, _: LPARAM) -> bool {
        match message {
            WM_HOTKEY => self.sharing.toggle_pause(),
            WAKE | WM_CLOSE | mirror::ENDED => unsafe { PostQuitMessage(0) },
            WM_DISPLAYCHANGE => match self.sharing.stay_outside() {
                Ok(true) => {}
                Ok(false) => unsafe { PostQuitMessage(0) },
                Err(error) => eprintln!("could not move the shared window: {error}"),
            },
            _ => return false,
        }
        true
    }
}
