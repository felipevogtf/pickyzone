//! The process that shares. It ends when the sharing does, and with it goes all the graphics memory.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, KillTimer, PostMessageW,
    PostQuitMessage, SetTimer, WM_APP, WM_CLOSE, WM_DISPLAYCHANGE, WM_HOTKEY, WM_TIMER,
};

use crate::canvas::{px, Graphics, FADE_MILLISECONDS};
use crate::frame::Frame;
use crate::mirror;
use crate::monitor::Monitor;
use crate::pill::Pill;
use crate::region::Region;
use crate::selector::Selector;
use crate::sharing::Sharing;
use crate::theme::{Color, Theme, PAUSED};
use crate::window;

/// Starts this program as a session.
pub const ARGUMENT: &str = "--session";

const CLASS: PCWSTR = w!("ShareZoneSession");
const PAUSE_SHORTCUT: i32 = 1;
const FADE_TIMER: usize = 1;

/// Opens the selector, or closes it. `mirror::ENDED` is `WM_APP` itself.
pub const WAKE: u32 = WM_APP + 1;
/// The selector has a region. Its `LPARAM`, and that of `CANCELLED`, says which selector.
pub const CHOSEN: u32 = WM_APP + 2;
pub const CANCELLED: u32 = WM_APP + 3;
pub const STOP: u32 = WM_APP + 4;
pub const PAUSE: u32 = WM_APP + 5;
/// `WM_DISPLAYCHANGE` is sent, maybe in the middle of another window's message: handled from the queue instead.
const DISPLAYS_CHANGED: u32 = WM_APP + 6;

struct Session {
    window: HWND,
    theme: Theme,
    graphics: Graphics,
    selector: Option<Selector>,
    /// One that already answered, on its way out.
    fading: Option<Selector>,
    frame: Option<Frame>,
    pill: Option<Pill>,
    sharing: Option<Sharing>,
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
        let mut session = Session {
            window,
            theme: Theme::current(),
            graphics: Graphics::new()?,
            selector: None,
            fading: None,
            frame: None,
            pill: None,
            sharing: None,
        };
        session.open_selector()?;
        Ok(session)
    })
}

/// Only while sharing, so other apps can use it the rest of the time.
fn register_shortcut(window: HWND) {
    let modifiers = MOD_WIN | MOD_SHIFT | MOD_NOREPEAT;
    if let Err(error) =
        unsafe { RegisterHotKey(Some(window), PAUSE_SHORTCUT, modifiers, b'X'.into()) }
    {
        eprintln!("another app uses Win + Shift + X: {error}");
    }
}

fn quit() {
    unsafe { PostQuitMessage(0) };
}

impl Session {
    /// On the monitor under the pointer.
    fn open_selector(&mut self) -> Result<()> {
        self.fading = None;
        let monitor = Monitor::under_cursor()?;
        let current = self
            .sharing
            .as_ref()
            .filter(|sharing| sharing.monitor().bounds == monitor.bounds)
            .map(Sharing::region);
        self.selector = Some(Selector::open(
            &self.graphics,
            self.theme,
            self.window,
            monitor,
            current,
            self.sharing.is_some(),
        )?);
        Ok(())
    }

    fn close_selector(&mut self) {
        let Some(selector) = self.selector.take() else {
            return;
        };
        if selector.fade_out()
            && unsafe { SetTimer(Some(self.window), FADE_TIMER, FADE_MILLISECONDS, None) } != 0
        {
            self.fading = Some(selector);
        } else {
            drop(selector);
            self.selector_gone();
        }
    }

    /// With nothing shared and nothing to choose, there is nothing left to do.
    fn selector_gone(&mut self) {
        // Fails when no fade was running.
        let _ = unsafe { KillTimer(Some(self.window), FADE_TIMER) };
        self.fading = None;
        if self.sharing.is_none() && self.selector.is_none() {
            quit();
        }
    }

    fn is_selector(&self, window: LPARAM) -> bool {
        self.selector
            .as_ref()
            .is_some_and(|selector| selector.handle().0 as isize == window.0)
    }

    fn share_chosen(&mut self) {
        let Some(selector) = &self.selector else {
            return;
        };
        let Some(region) = selector.choice() else {
            return;
        };
        let monitor = selector.monitor();
        let first = self.sharing.is_none();
        match self.share(monitor, region) {
            Ok(()) => self.decorate(first),
            Err(error) => eprintln!("could not share the zone: {error}"),
        }
        self.close_selector();
    }

    fn share(&mut self, monitor: Monitor, region: Region) -> Result<()> {
        match &mut self.sharing {
            Some(sharing) => sharing.show(monitor, region),
            None => {
                self.sharing = Some(Sharing::start(self.window, monitor, region)?);
                register_shortcut(self.window);
                Ok(())
            }
        }
    }

    /// Puts the border and the buttons around what is shared now. With `hint`, they say which window to share.
    fn decorate(&mut self, hint: bool) {
        // The old ones go first, so there are never two.
        self.frame = None;
        self.pill = None;
        let Some(sharing) = &self.sharing else {
            return;
        };
        let (monitor, region, paused) = (sharing.monitor(), sharing.region(), sharing.paused());
        self.frame = Frame::open(region, px(3.0, monitor.scale()), self.border_color(paused))
            .map_err(|error| eprintln!("could not show the border: {error}"))
            .ok();
        self.pill = Pill::open(
            &self.graphics,
            self.theme,
            self.window,
            monitor,
            region,
            paused,
            hint,
        )
        .map_err(|error| eprintln!("could not show the buttons: {error}"))
        .ok();
    }

    fn border_color(&self, paused: bool) -> Color {
        if paused {
            PAUSED
        } else {
            self.theme.accent
        }
    }

    fn toggle_pause(&mut self) {
        let Some(sharing) = &mut self.sharing else {
            return;
        };
        sharing.toggle_pause();
        let paused = sharing.paused();
        if let Some(frame) = &self.frame {
            frame.set_color(self.border_color(paused));
        }
        if let Some(pill) = &self.pill {
            pill.set_paused(paused);
        }
    }

    fn displays_changed(&mut self) {
        // The monitor the selector covers may not be the same anymore.
        self.close_selector();
        let Some(sharing) = &self.sharing else {
            return;
        };
        match sharing.stay_outside() {
            Ok(true) => self.decorate(false),
            Ok(false) => quit(),
            Err(error) => eprintln!("could not move the shared window: {error}"),
        }
    }
}

impl window::Handler for Session {
    fn handle(&mut self, message: u32, _: WPARAM, lparam: LPARAM) -> bool {
        match message {
            WM_HOTKEY | PAUSE => self.toggle_pause(),
            WAKE if self.selector.is_some() => self.close_selector(),
            WAKE => {
                if let Err(error) = self.open_selector() {
                    eprintln!("could not open the selector: {error}");
                    self.selector_gone();
                }
            }
            CHOSEN if self.is_selector(lparam) => self.share_chosen(),
            CANCELLED if self.is_selector(lparam) => self.close_selector(),
            WM_TIMER => self.selector_gone(),
            STOP | WM_CLOSE | mirror::ENDED => quit(),
            WM_DISPLAYCHANGE => window::notify(self.window, DISPLAYS_CHANGED, self.window),
            DISPLAYS_CHANGED => self.displays_changed(),
            _ => return false,
        }
        true
    }
}
