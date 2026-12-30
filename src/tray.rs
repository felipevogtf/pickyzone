//! The icon next to the clock: its menu and its notifications.

use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP,
    NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NINF_KEY, NIN_SELECT,
    NOTIFYICONDATAW, NOTIFYICONDATAW_0, NOTIFYICON_VERSION_4, NOTIFY_ICON_DATA_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu, GetSystemMetrics, LoadImageW,
    PostMessageW, SetForegroundWindow, TrackPopupMenuEx, HICON, HMENU, IMAGE_ICON, LR_SHARED,
    MF_BYCOMMAND, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, SM_CXSMICON, SM_CYSMICON,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CONTEXTMENU, WM_NULL,
};

use crate::mirror::ICON_RESOURCE;
use crate::settings::Shortcut;
use crate::text;

/// What the window gets when the user does something with the icon.
pub const CALLBACK: u32 = WM_APP + 1;

const ID: u32 = 1;

/// The ids in the menu. Zero means that nothing was chosen.
const CHOOSE_ZONE: usize = 1;
const TOGGLE_AUTOSTART: usize = 2;
const EXIT: usize = 3;
/// And the two after it, in the order of `Shortcut::ALL`.
const FIRST_SHORTCUT: usize = 10;

pub enum Event {
    Click,
    Menu(POINT),
}

pub enum Command {
    ChooseZone,
    Use(Shortcut),
    ToggleAutostart,
    Exit,
}

/// Removed when dropped.
pub struct Tray {
    window: HWND,
    icon: HICON,
}

impl Tray {
    pub fn new(window: HWND) -> Self {
        let icon = small_icon().unwrap_or_else(|error| {
            eprintln!("could not load the icon: {error}");
            HICON::default()
        });
        Self { window, icon }
    }

    /// False when the taskbar is not there yet, or is too busy to answer, as it may be when Windows starts.
    pub fn add(&self) -> bool {
        let mut data = self.data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        data.uCallbackMessage = CALLBACK;
        data.hIcon = self.icon;
        copy(&mut data.szTip, "PickyZone");
        data.Anonymous = NOTIFYICONDATAW_0 {
            uVersion: NOTIFYICON_VERSION_4,
        };
        unsafe {
            // It cannot be added twice, and it may be there even after a failure.
            (Shell_NotifyIconW(NIM_ADD, &data).as_bool()
                || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool())
                && Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
        }
    }

    pub fn notify(&self, message: &str) {
        let mut data = self.data(NIF_INFO | NIF_SHOWTIP);
        data.dwInfoFlags = NIIF_RESPECT_QUIET_TIME;
        copy(&mut data.szInfoTitle, "PickyZone");
        copy(&mut data.szInfo, message);
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            eprintln!("could not show a notification: {message}");
        }
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: ID,
            uFlags: flags,
            ..Default::default()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let data = self.data(NOTIFY_ICON_DATA_FLAGS(0));
        if !unsafe { Shell_NotifyIconW(NIM_DELETE, &data) }.as_bool() {
            eprintln!("could not remove the icon from the tray");
        }
    }
}

/// What a `CALLBACK` message says, with `NOTIFYICON_VERSION_4`.
pub fn event(wparam: WPARAM, lparam: LPARAM) -> Option<Event> {
    const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
    match u32::from(lparam.0 as u16) {
        NIN_SELECT | KEY_SELECT => Some(Event::Click),
        WM_CONTEXTMENU => Some(Event::Menu(POINT {
            x: i32::from(wparam.0 as i16),
            y: i32::from((wparam.0 >> 16) as i16),
        })),
        _ => None,
    }
}

/// Shows the menu at `at` and waits. `None` if it was closed without choosing.
pub fn menu(window: HWND, at: POINT, shortcut: Shortcut, autostart: bool) -> Option<Command> {
    let menu = build(shortcut, autostart)
        .map_err(|error| eprintln!("could not make the menu: {error}"))
        .ok()?;
    let chosen = unsafe {
        // Without this the menu stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenuEx(menu, flags.0, at.x, at.y, window, None).0 as usize;
        // And without this the next one may close at once.
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        if let Err(error) = DestroyMenu(menu) {
            eprintln!("could not free the menu: {error}");
        }
        chosen
    };
    match chosen {
        CHOOSE_ZONE => Some(Command::ChooseZone),
        TOGGLE_AUTOSTART => Some(Command::ToggleAutostart),
        EXIT => Some(Command::Exit),
        _ => Shortcut::ALL
            .get(chosen.checked_sub(FIRST_SHORTCUT)?)
            .map(|&shortcut| Command::Use(shortcut)),
    }
}

fn build(shortcut: Shortcut, autostart: bool) -> Result<HMENU> {
    let strings = text::strings();
    unsafe {
        let shortcuts = CreatePopupMenu()?;
        for (index, option) in Shortcut::ALL.into_iter().enumerate() {
            let name = HSTRING::from(option.name());
            AppendMenuW(shortcuts, MF_STRING, FIRST_SHORTCUT + index, &name)?;
        }
        CheckMenuRadioItem(
            shortcuts,
            FIRST_SHORTCUT as u32,
            (FIRST_SHORTCUT + Shortcut::ALL.len() - 1) as u32,
            (FIRST_SHORTCUT + shortcut as usize) as u32,
            MF_BYCOMMAND.0,
        )?;

        let menu = CreatePopupMenu()?;
        // What goes after the tab is shown at the right, as the keys that do the same.
        let choose = format!("{}\t{}", strings.choose_zone, shortcut.zone_keys());
        AppendMenuW(menu, MF_STRING, CHOOSE_ZONE, &HSTRING::from(choose))?;
        let name = HSTRING::from(strings.shortcut);
        AppendMenuW(menu, MF_POPUP, shortcuts.0 as usize, &name)?;
        let checked = if autostart { MF_CHECKED } else { MF_STRING };
        let name = HSTRING::from(strings.start_with_windows);
        AppendMenuW(menu, checked, TOGGLE_AUTOSTART, &name)?;
        AppendMenuW(menu, MF_SEPARATOR, 0, w!(""))?;
        AppendMenuW(menu, MF_STRING, EXIT, &HSTRING::from(strings.exit))?;
        Ok(menu)
    }
}

/// The icon of the program, in the size the tray uses.
fn small_icon() -> Result<HICON> {
    let resource: PCWSTR = ICON_RESOURCE;
    unsafe {
        let icon = LoadImageW(
            Some(GetModuleHandleW(None)?.into()),
            resource,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            // Windows frees it.
            LR_SHARED,
        )?;
        Ok(HICON(icon.0))
    }
}

/// Into a fixed array of the shell, cut if needed, ending in zero.
fn copy(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    for (slot, unit) in target.iter_mut().zip(text.encode_utf16().take(room)) {
        *slot = unit;
    }
}
