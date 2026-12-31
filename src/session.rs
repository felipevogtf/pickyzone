//! The process that shares. It ends when the sharing does, and with it goes all the graphics memory.

use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, PostQuitMessage, SetTimer, WM_APP, WM_CLOSE, WM_DISPLAYCHANGE, WM_HOTKEY, WM_TIMER,
};

use crate::canvas::{px, Graphics, FADE_MILLISECONDS};
use crate::frame::Frame;
use crate::gpu::can_capture;
use crate::mirror;
use crate::monitor::Monitor;
use crate::pill::Pill;
use crate::region::Region;
use crate::selector::Selector;
use crate::settings::{self, Shortcut};
use crate::sharing::Sharing;
use crate::theme::{Color, Theme, PAUSED};
use crate::{app, instance_name, text, window};

/// Starts this program as a session.
pub const ARGUMENT: &str = "--session";

const CLASS: &str = "PickyZoneSession";
const PAUSE_SHORTCUT: i32 = 1;
/// Only while the zone is being moved: its buttons never have the keyboard.
const CANCEL_MOVE: i32 = 2;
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
const SETTINGS_CHANGED: u32 = WM_APP + 7;
/// The move button is held, and `Pill::offset` says how far it went. The `LPARAM` of these three says which pill.
pub const MOVING: u32 = WM_APP + 8;
pub const MOVED: u32 = WM_APP + 9;
pub const MOVE_CANCELLED: u32 = WM_APP + 10;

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
    /// Where the zone would go now, while it is being moved.
    moving: Option<Region>,
    /// The one for the pause. `None` while it does not work.
    pause_shortcut: Option<Shortcut>,
}

/// Tells the open session that the shortcut was pressed. False if there is none.
pub fn wake() -> bool {
    window::post_to(CLASS, WAKE)
}

/// Asks the open session to end. False if there is none.
pub fn close() -> bool {
    window::post_to(CLASS, WM_CLOSE)
}

pub fn settings_changed() {
    window::post_to(CLASS, SETTINGS_CHANGED);
}

pub fn is_open() -> bool {
    window::find(CLASS).is_some()
}

pub fn run() -> Result<()> {
    let class = instance_name(CLASS);
    let ran = window::run(PCWSTR(class.as_ptr()), |window| {
        let mut session = Session {
            window,
            theme: Theme::current(),
            graphics: Graphics::new()?,
            selector: None,
            fading: None,
            frame: None,
            pill: None,
            sharing: None,
            moving: None,
            pause_shortcut: None,
        };
        session.open_selector()?;
        Ok(session)
    });
    if ran.is_err() {
        app::report(app::SHARE_FAILED);
    }
    ran
}

/// Only while sharing, so other apps can use it the rest of the time. `None` if one of them has it.
fn register_pause(window: HWND) -> Option<Shortcut> {
    let shortcut = settings::pause_shortcut();
    if let Err(error) = shortcut.register(window, PAUSE_SHORTCUT) {
        eprintln!("another app uses {}: {error}", shortcut.name());
        app::report(app::PAUSE_TAKEN);
        return None;
    }
    Some(shortcut)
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
        let highlighted = match self.sharing {
            Some(_) => current,
            None => settings::last_region(monitor.bounds),
        };
        self.selector = Some(Selector::open(
            &self.graphics,
            self.theme,
            self.window,
            monitor,
            highlighted,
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
        self.end_move(false);
        let first = self.sharing.is_none();
        // Asked before touching what is shared, so the call goes on.
        if can_capture(monitor.handle).is_ok_and(|can| !can) {
            app::report(app::ROTATED);
            self.close_selector();
            return;
        }
        settings::set_last_region(region, monitor.bounds);
        match self.share(monitor, region) {
            Ok(()) => self.decorate(first),
            Err(error) => {
                eprintln!("could not share the zone: {error}");
                app::report(app::SHARE_FAILED);
            }
        }
        self.close_selector();
    }

    fn share(&mut self, monitor: Monitor, region: Region) -> Result<()> {
        match &mut self.sharing {
            Some(sharing) => sharing.show(monitor, region),
            None => {
                self.sharing = Some(Sharing::start(self.window, monitor, region)?);
                self.pause_shortcut = register_pause(self.window);
                Ok(())
            }
        }
    }

    /// Puts the border and the buttons around what is shared now. When it has just `started`, and only the first
    /// time ever, they say which window to share.
    fn decorate(&mut self, started: bool) {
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
            self.pause_shortcut,
        )
        .map_err(|error| eprintln!("could not show the buttons: {error}"))
        .ok();
        if let Some(pill) = &self.pill {
            if started && !settings::hint_shown() {
                pill.show_hint();
                settings::set_hint_shown();
            }
        }
    }

    fn is_pill(&self, window: LPARAM) -> bool {
        self.pill
            .as_ref()
            .is_some_and(|pill| pill.handle().0 as isize == window.0)
    }

    fn move_zone(&mut self) {
        let (Some(sharing), Some(pill)) = (&mut self.sharing, &self.pill) else {
            return;
        };
        if self.moving.is_none() {
            sharing.hold();
            if let Err(error) = unsafe {
                RegisterHotKey(
                    Some(self.window),
                    CANCEL_MOVE,
                    MOD_NOREPEAT,
                    VK_ESCAPE.0.into(),
                )
            } {
                eprintln!("Esc will not cancel the move: {error}");
            }
        }
        let region = sharing
            .region()
            .moved(sharing.monitor().bounds, pill.offset());
        if let Some(frame) = &self.frame {
            frame.move_to(region);
        }
        self.moving = Some(region);
    }

    /// Shares the zone where it was left, or where it was before moving it.
    fn end_move(&mut self, keep: bool) {
        let (Some(region), Some(sharing)) = (self.moving.take(), &mut self.sharing) else {
            return;
        };
        // Fails when it was not registered.
        let _ = unsafe { UnregisterHotKey(Some(self.window), CANCEL_MOVE) };
        if keep {
            settings::set_last_region(region, sharing.monitor().bounds);
            sharing.release(region);
        } else {
            sharing.release(sharing.region());
        }
        self.decorate(false);
    }

    fn read_settings(&mut self) {
        self.end_move(false);
        text::reload();
        if self.sharing.is_none() {
            return;
        }
        if self.pause_shortcut != Some(settings::pause_shortcut()) {
            // Fails when it was not registered.
            let _ = unsafe { UnregisterHotKey(Some(self.window), PAUSE_SHORTCUT) };
            self.pause_shortcut = register_pause(self.window);
        }
        // The labels of the buttons say both.
        self.decorate(false);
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
        self.end_move(false);
        let Some(sharing) = &self.sharing else {
            return;
        };
        match sharing.stay_outside() {
            Ok(true) => self.decorate(false),
            Ok(false) => {
                app::report(app::MONITOR_CHANGED);
                quit();
            }
            Err(error) => eprintln!("could not move the shared window: {error}"),
        }
    }
}

impl window::Handler for Session {
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        match message {
            WM_HOTKEY if wparam.0 as i32 == CANCEL_MOVE => self.end_move(false),
            WM_HOTKEY | PAUSE => self.toggle_pause(),
            WAKE if self.selector.is_some() => self.close_selector(),
            WAKE => {
                self.end_move(false);
                if let Err(error) = self.open_selector() {
                    eprintln!("could not open the selector: {error}");
                    self.selector_gone();
                }
            }
            CHOSEN if self.is_selector(lparam) => self.share_chosen(),
            CANCELLED if self.is_selector(lparam) => self.close_selector(),
            MOVING if self.is_pill(lparam) => self.move_zone(),
            MOVED if self.is_pill(lparam) => self.end_move(true),
            MOVE_CANCELLED if self.is_pill(lparam) => self.end_move(false),
            WM_TIMER => self.selector_gone(),
            mirror::ENDED => {
                if wparam.0 != 0 {
                    app::report(app::SHARE_FAILED);
                }
                quit();
            }
            STOP | WM_CLOSE => quit(),
            WM_DISPLAYCHANGE => window::notify(self.window, DISPLAYS_CHANGED, self.window),
            DISPLAYS_CHANGED => self.displays_changed(),
            SETTINGS_CHANGED => self.read_settings(),
            _ => return false,
        }
        true
    }
}
