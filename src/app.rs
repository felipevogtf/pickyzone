//! What stays in memory: a hidden window waiting for the shortcut, and the icon in the tray.
//!
//! Sharing happens in another process, `session`, because graphics drivers keep about 100 MB until the process
//! that used them ends.

use std::cell::RefCell;
use std::env;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Threading::DETACHED_PROCESS;
use windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, KillTimer, PostQuitMessage, RegisterWindowMessageW, SetTimer, WM_APP,
    WM_CLOSE, WM_HOTKEY, WM_TIMER,
};

use crate::settings::{self, Shortcut};
use crate::tray::{self, Tray};
use crate::window::Deferred;
use crate::{autostart, instance_name, panel, session, text, window};

const CLASS: &str = "PickyZone";

/// Another copy was started. `tray::CALLBACK` is `WM_APP + 1`.
const ACTIVATE: u32 = WM_APP + 2;
/// What a session may `report`.
pub const SHARE_FAILED: u32 = WM_APP + 3;
pub const PAUSE_TAKEN: u32 = WM_APP + 4;
pub const ROTATED: u32 = WM_APP + 5;
pub const MONITOR_CHANGED: u32 = WM_APP + 6;
/// The settings were saved and have to be read again.
pub const SETTINGS_CHANGED: u32 = WM_APP + 7;

const TRAY_TIMER: usize = 1;
const TRAY_MILLISECONDS: u32 = 2000;
const SESSION_TIMER: usize = 2;
const SESSION_MILLISECONDS: u32 = 30;

/// Far more than a session takes to open its window or to end.
const SESSION_PATIENCE: Duration = Duration::from_secs(5);

/// A double click on the icon, or Enter on it, can arrive as two clicks: the second would close the selector.
const REPEATED_CLICK: Duration = Duration::from_millis(500);

struct App {
    window: HWND,
    /// `None` once it is leaving.
    tray: Option<Tray>,
    /// Explorer sends it when it starts again, without the icons it had.
    taskbar_created: u32,
    shortcut: Shortcut,
    /// False while another app has the keys.
    registered: bool,
    /// Where the menu was asked for.
    menu_at: Option<POINT>,
    clicked: Option<Instant>,
    /// The last one opened, and when it was found without a window: starting or ending.
    session: Option<Child>,
    waiting_since: Option<Instant>,
}

pub fn run() -> Result<()> {
    let class = instance_name(CLASS);
    window::run(PCWSTR(class.as_ptr()), |window| {
        let mut app = App {
            window,
            tray: Some(Tray::new(window)),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            shortcut: settings::zone_shortcut(),
            registered: false,
            menu_at: None,
            clicked: None,
            session: None,
            waiting_since: None,
        };
        app.add_icon();
        app.start();
        Ok(app)
    })
}

/// Asks the copy that is already running to open the selector.
pub fn activate_running() {
    if !window::post_to(CLASS, ACTIVATE) {
        eprintln!("could not reach the copy that is running");
    }
}

/// Tells the user, through the icon, what happened to the session.
pub fn report(problem: u32) {
    window::post_to(CLASS, problem);
}

/// Tells the resident, and the session if there is one, that the settings changed.
pub fn settings_changed() {
    window::post_to(CLASS, SETTINGS_CHANGED);
    session::settings_changed();
}

impl App {
    fn start(&mut self) {
        let strings = text::strings();
        let keys = self.shortcut.name();
        self.registered = self.register(self.shortcut);
        if !self.registered {
            self.notify(&strings.shortcut_taken.replace("{keys}", &keys));
        } else if !settings::welcome_shown() {
            self.notify(&strings.welcome.replace("{keys}", &keys));
            settings::set_welcome_shown();
        }
    }

    /// Each shortcut has an id of its own, so the new one can be taken before the old one is let go.
    fn register(&self, shortcut: Shortcut) -> bool {
        shortcut
            .register(self.window, id(shortcut))
            .map_err(|error| eprintln!("another app uses {}: {error}", shortcut.name()))
            .is_ok()
    }

    fn read_settings(&mut self) {
        text::reload();
        self.change_shortcut(settings::zone_shortcut());
    }

    fn change_shortcut(&mut self, shortcut: Shortcut) {
        if shortcut == self.shortcut && self.registered {
            return;
        }
        if !self.register(shortcut) {
            let strings = text::strings();
            let message = if self.registered {
                strings.shortcut_kept
            } else {
                strings.shortcut_taken
            };
            self.notify(
                &message
                    .replace("{keys}", &shortcut.name())
                    .replace("{old}", &self.shortcut.name()),
            );
            if self.registered {
                settings::set_zone_shortcut(self.shortcut);
            } else {
                self.shortcut = shortcut;
            }
            return;
        }
        if self.registered {
            if let Err(error) = unsafe { UnregisterHotKey(Some(self.window), id(self.shortcut)) } {
                eprintln!("could not release the old shortcut: {error}");
            }
        }
        self.shortcut = shortcut;
        self.registered = true;
    }

    fn notify(&self, message: &str) {
        if let Some(tray) = &self.tray {
            tray.notify(message);
        }
    }

    fn add_icon(&self) {
        let added = self.tray.as_ref().is_none_or(Tray::add);
        if added {
            self.stop_timer(TRAY_TIMER);
        } else {
            self.start_timer(TRAY_TIMER, TRAY_MILLISECONDS);
        }
    }

    fn start_timer(&self, timer: usize, milliseconds: u32) {
        if unsafe { SetTimer(Some(self.window), timer, milliseconds, None) } == 0 {
            eprintln!("could not start a timer");
        }
    }

    fn stop_timer(&self, timer: usize) {
        // Fails when it was not running.
        let _ = unsafe { KillTimer(Some(self.window), timer) };
    }

    fn choose_zone(&mut self) {
        if session::wake() {
            return;
        }
        if self.running_session().is_some() {
            // Only one can run: if this one is ending, the next has to wait.
            self.waiting_since.get_or_insert_with(Instant::now);
            self.start_timer(SESSION_TIMER, SESSION_MILLISECONDS);
            return;
        }
        match open_process(session::ARGUMENT) {
            Ok(session) => self.session = Some(session),
            Err(error) => {
                eprintln!("could not start sharing: {error}");
                self.notify(text::strings().share_failed);
            }
        }
    }

    fn running_session(&mut self) -> Option<&mut Child> {
        self.session
            .as_mut()
            .and_then(|session| matches!(session.try_wait(), Ok(None)).then_some(session))
    }

    /// Until the session without a window opens one, because it was starting, or ends.
    fn wait_for_session(&mut self) {
        let overdue = self
            .waiting_since
            .is_some_and(|since| since.elapsed() > SESSION_PATIENCE);
        let opened = session::is_open();
        if !opened && !overdue && self.running_session().is_some() {
            return;
        }
        self.stop_timer(SESSION_TIMER);
        self.waiting_since = None;
        if !opened {
            self.end_session();
            self.choose_zone();
        }
    }

    /// Only for one without a window, that cannot be asked to close.
    fn end_session(&mut self) {
        if let Some(session) = self.running_session() {
            if let Err(error) = session.kill().and_then(|()| session.wait()) {
                eprintln!("could not end the session: {error}");
            }
        }
    }

    fn clicked_icon(&mut self) {
        let repeated = self
            .clicked
            .is_some_and(|before| before.elapsed() < REPEATED_CLICK);
        self.clicked = Some(Instant::now());
        if !repeated {
            self.choose_zone();
        }
    }

    fn run_command(&mut self, command: tray::Command) {
        match command {
            tray::Command::ChooseZone => self.choose_zone(),
            // Another process too, that ends with the panel.
            tray::Command::Settings => {
                if let Err(error) = open_process(panel::ARGUMENT) {
                    eprintln!("could not open the settings: {error}");
                }
            }
            tray::Command::ToggleAutostart => match autostart::set(!autostart::is_enabled()) {
                Ok(true) => {}
                Ok(false) => {
                    let strings = text::strings();
                    let name = strings.start_with_windows;
                    self.notify(&format!("{name}: {}", strings.turned_off));
                }
                Err(error) => {
                    eprintln!("could not change whether it starts with Windows: {error}");
                }
            },
            tray::Command::Exit => self.exit(),
        }
    }

    fn exit(&mut self) {
        if !session::close() {
            self.end_session();
        }
        // While the window is still there.
        self.tray = None;
        unsafe { PostQuitMessage(0) };
    }
}

/// Outside of any message, because the menu runs its own loop.
fn show_menu(app: &RefCell<App>, window: HWND) {
    let Some((at, shortcut)) = ({
        let mut app = app.borrow_mut();
        app.menu_at.take().map(|at| (at, app.shortcut))
    }) else {
        return;
    };
    if let Some(command) = tray::menu(window, at, shortcut, autostart::is_enabled()) {
        app.borrow_mut().run_command(command);
    }
}

impl window::Handler for App {
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        match message {
            WM_HOTKEY | ACTIVATE => self.choose_zone(),
            tray::CALLBACK => match tray::event(wparam, lparam) {
                Some(tray::Event::Click) => self.clicked_icon(),
                Some(tray::Event::Menu(at)) => self.menu_at = Some(at),
                None => {}
            },
            SHARE_FAILED => self.notify(text::strings().share_failed),
            PAUSE_TAKEN => {
                let keys = settings::pause_shortcut().name();
                self.notify(&text::strings().pause_taken.replace("{keys}", &keys));
            }
            ROTATED => self.notify(text::strings().rotated),
            MONITOR_CHANGED => self.notify(text::strings().monitor_changed),
            SETTINGS_CHANGED => self.read_settings(),
            WM_TIMER if wparam.0 == TRAY_TIMER => self.add_icon(),
            WM_TIMER if wparam.0 == SESSION_TIMER => self.wait_for_session(),
            WM_CLOSE => self.exit(),
            _ if message == self.taskbar_created => self.add_icon(),
            _ => return false,
        }
        true
    }

    fn deferred(&mut self) -> Option<Deferred<Self>> {
        self.menu_at.map(|_| show_menu as Deferred<Self>)
    }
}

/// For `RegisterHotKey`, at most `0xBFFF`: four bits of modifiers and eight of key.
fn id(shortcut: Shortcut) -> i32 {
    (shortcut.modifiers().0 << 8 | u32::from(shortcut.key().0)) as i32
}

/// This program again, as a session or as the settings.
fn open_process(argument: &str) -> std::io::Result<Child> {
    let child = Command::new(env::current_exe()?)
        .arg(argument)
        .creation_flags(DETACHED_PROCESS.0)
        .spawn()?;
    // Windows only lets it take the keyboard with the permission of whoever got the shortcut.
    if let Err(error) = unsafe { AllowSetForegroundWindow(child.id()) } {
        eprintln!("it may open without the keyboard: {error}");
    }
    Ok(child)
}
