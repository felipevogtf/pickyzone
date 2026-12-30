//! What stays in memory: a hidden window waiting for the shortcut.
//!
//! Sharing happens in another process, `session`, because graphics drivers keep about 100 MB until the process
//! that used them ends.

use std::env;
use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::DETACHED_PROCESS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, WM_HOTKEY};

use crate::{session, window};

const CLASS: PCWSTR = w!("ShareZone");
const SHARE: i32 = 1;

struct App;

pub fn run() -> Result<()> {
    window::run(CLASS, |window| {
        register_shortcut(window);
        Ok(App)
    })
}

fn register_shortcut(window: HWND) {
    let modifiers = MOD_WIN | MOD_SHIFT | MOD_NOREPEAT;
    if let Err(error) = unsafe { RegisterHotKey(Some(window), SHARE, modifiers, b'Z'.into()) } {
        eprintln!("another app uses Win + Shift + Z: {error}");
    }
}

impl window::Handler for App {
    fn handle(&mut self, message: u32, _: WPARAM, _: LPARAM) -> bool {
        if message != WM_HOTKEY {
            return false;
        }
        if !session::wake() {
            if let Err(error) = open_session() {
                eprintln!("could not start sharing: {error}");
            }
        }
        true
    }
}

fn open_session() -> std::io::Result<()> {
    let session = Command::new(env::current_exe()?)
        .arg(session::ARGUMENT)
        .creation_flags(DETACHED_PROCESS.0)
        .spawn()?;
    // Windows only lets it take the keyboard with the permission of whoever got the shortcut.
    if let Err(error) = unsafe { AllowSetForegroundWindow(session.id()) } {
        eprintln!("the session may open without the keyboard: {error}");
    }
    Ok(())
}
