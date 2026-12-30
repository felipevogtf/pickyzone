//! The settings panel, a flyout by the tray. It runs in a process of its own, that ends when it closes.

use std::cell::RefCell;
use std::mem;

use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, TME_LEAVE, TRACKMOUSEEVENT,
    VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu,
    GetForegroundWindow, KillTimer, PostMessageW, PostQuitMessage, SetForegroundWindow, SetTimer,
    SetWindowTextW, SetWindowsHookExW, ShowWindow, TrackPopupMenuEx, UnhookWindowsHookEx, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, MF_BYCOMMAND, MF_STRING, SW_SHOW, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, WA_INACTIVE, WH_KEYBOARD_LL, WM_ACTIVATE,
    WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_TIMER, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use crate::canvas::{px, Canvas, Graphics, Paint};
use crate::monitor::Monitor;
use crate::region::Region;
use crate::settings::{self, Language, Shortcut};
use crate::text;
use crate::theme::Theme;
use crate::window::{self, Handler, Window};
use crate::{app, autostart, instance_name};

/// Starts this program as the settings panel.
pub const ARGUMENT: &str = "--settings";

const CLASS: &str = "PickyZoneSettings";

/// The panel was opened again.
const SHOW: u32 = WM_APP + 1;
/// The keys typed while recording: the modifiers in `WPARAM`, the key in `LPARAM`. Esc alone cancels.
const RECORDED: u32 = WM_APP + 2;
/// The keys that were kept from Windows are up again.
const RELEASED: u32 = WM_APP + 3;

/// Without a key for this long, the keyboard is let go.
const RECORDING_TIMER: usize = 1;
const RECORDING_MILLISECONDS: u32 = 10_000;

/// For `RegisterHotKey`, only to know whether another app has the keys.
const PROBE: i32 = 1;

/// What can be changed, from top to bottom.
const ZONE: usize = 0;
const PAUSE: usize = 1;
const AUTOSTART: usize = 2;
const LANGUAGE: usize = 3;
const ITEMS: usize = 4;

const LANGUAGES: [Language; 3] = [Language::Automatic, Language::Spanish, Language::English];

// In DIPs.
const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 324.0;
const MARGIN: f32 = 16.0;
/// Between the panel and the edges of the work area.
const GAP: f32 = 12.0;
/// From the left of a row to its label.
const LABEL: f32 = 50.0;

pub fn run() -> Result<()> {
    let monitor = Monitor::under_cursor()?;
    let panel = open(monitor)?;
    unsafe {
        let _ = ShowWindow(panel.handle(), SW_SHOW);
        if !SetForegroundWindow(panel.handle()).as_bool() {
            eprintln!("the settings opened without the keyboard");
        }
    }
    window::pump();
    Ok(())
}

/// Asks the panel that is already open to come to the front.
pub fn activate_running() {
    if !window::post_to(CLASS, SHOW) {
        eprintln!("could not reach the settings that are open");
    }
}

/// Hidden, at the bottom right of `monitor`. Closing it posts `WM_QUIT`.
fn open(monitor: Monitor) -> Result<Window<Panel>> {
    let (theme, scale) = (Theme::current(), monitor.scale());
    let area = monitor.work_area()?;
    let layout = Layout::new(scale);
    let bounds = Region {
        x: area.x + area.width - layout.width - px(GAP, scale),
        y: area.y + area.height - layout.height - px(GAP, scale),
        width: layout.width,
        height: layout.height,
    };
    let graphics = Graphics::new()?;
    let class = instance_name(CLASS);
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
    Window::open(PCWSTR(class.as_ptr()), style, bounds, |window| {
        round_corners(window, theme.dark);
        let panel = Panel {
            window,
            canvas: graphics.canvas(window, bounds.width, bounds.height)?,
            theme,
            scale,
            layout,
            zone: settings::zone_shortcut(),
            pause: settings::pause_shortcut(),
            autostart: autostart::is_enabled(),
            language: settings::language(),
            focus: None,
            hovered: None,
            pressed: None,
            recording: None,
            hook: None,
            problem: None,
            wants_menu: false,
        };
        panel.set_title();
        panel.draw()?;
        Ok(panel)
    })
}

fn round_corners(window: HWND, dark: bool) {
    let set = |attribute, value: i32| unsafe {
        DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), 4)
    };
    // Without them it is only less pretty.
    let _ = set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
    let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark.into());
}

/// Where everything goes, inside the window.
struct Layout {
    width: i32,
    height: i32,
    cards: [Region; 2],
    rows: [Region; ITEMS],
    /// What is clicked and gets the focus: the control, or the whole row for the language.
    targets: [Region; ITEMS],
}

impl Layout {
    fn new(scale: f32) -> Self {
        let at = |x: f32, y: f32, width: f32, height: f32| Region {
            x: px(x, scale),
            y: px(y, scale),
            width: px(width, scale),
            height: px(height, scale),
        };
        let card = WIDTH - 2.0 * MARGIN;
        // Where controls end.
        let end = WIDTH - 2.0 * MARGIN;
        let row = |y: f32, height: f32| at(MARGIN, y, card, height);
        Self {
            width: px(WIDTH, scale),
            height: px(HEIGHT, scale),
            cards: [row(52.0, 120.0), row(180.0, 104.0)],
            rows: [
                row(52.0, 60.0),
                row(112.0, 60.0),
                row(180.0, 52.0),
                row(232.0, 52.0),
            ],
            targets: [
                at(end - 96.0, 66.0, 96.0, 32.0),
                at(end - 96.0, 126.0, 96.0, 32.0),
                at(end - 40.0, 196.0, 40.0, 20.0),
                at(MARGIN + 4.0, 236.0, card - 8.0, 44.0),
            ],
        }
    }

    fn item_at(&self, point: (i32, i32)) -> Option<usize> {
        self.targets.iter().position(|area| area.contains(point))
    }
}

/// The item after `focus`, or before it going `back`, going around.
fn next_focus(focus: Option<usize>, back: bool) -> usize {
    match (focus, back) {
        (None, false) => 0,
        (None, true) => ITEMS - 1,
        (Some(item), false) => (item + 1) % ITEMS,
        (Some(item), true) => (item + ITEMS - 1) % ITEMS,
    }
}

/// Why a combination was not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Problem {
    NeedsModifier,
    Everyday,
    UsedByOtherAction,
    UsedByOtherApp,
}

/// What to do with `typed` for an action: `Ok(None)` when it has it already.
fn judge(
    typed: Option<Shortcut>,
    current: Shortcut,
    other: Shortcut,
) -> std::result::Result<Option<Shortcut>, Problem> {
    match typed {
        None => Err(Problem::NeedsModifier),
        Some(shortcut) if shortcut == current => Ok(None),
        Some(shortcut) if shortcut == other => Err(Problem::UsedByOtherAction),
        Some(shortcut) if shortcut.is_everyday() => Err(Problem::Everyday),
        Some(shortcut) => Ok(Some(shortcut)),
    }
}

/// What is typed while recording: events in, whether to keep each from Windows and what was recorded out.
struct Recorder {
    held: [bool; 256],
    /// Those of `held` that Windows did not see going down, so it must not see them going up either.
    swallowed: [bool; 256],
    done: bool,
}

impl Recorder {
    /// `held_before` are the keys that were already down.
    fn new(held_before: impl Iterator<Item = VIRTUAL_KEY>) -> Self {
        let mut held = [false; 256];
        for key in held_before {
            // Events name the left or the right one: these would never go up.
            if ![VK_SHIFT, VK_CONTROL, VK_MENU].contains(&key) {
                held[usize::from(key.0 as u8)] = true;
            }
        }
        Self {
            held,
            swallowed: [false; 256],
            done: false,
        }
    }

    /// Whether to swallow the event, and the combination it completes.
    fn key(
        &mut self,
        key: VIRTUAL_KEY,
        down: bool,
    ) -> (bool, Option<(HOT_KEY_MODIFIERS, VIRTUAL_KEY)>) {
        let index = usize::from(key.0 as u8);
        if !down {
            self.held[index] = false;
            return (mem::take(&mut self.swallowed[index]), None);
        }
        // Held keys repeat.
        if mem::replace(&mut self.held[index], true) {
            return (self.swallowed[index], None);
        }
        if self.done {
            return (false, None);
        }
        self.swallowed[index] = true;
        if modifier(key).is_some() {
            return (true, None);
        }
        self.done = true;
        let modifiers = (0..=u8::MAX)
            .filter(|&code| self.held[usize::from(code)])
            .filter_map(|code| modifier(VIRTUAL_KEY(code.into())))
            .fold(HOT_KEY_MODIFIERS(0), |all, one| all | one);
        (true, Some((modifiers, key)))
    }

    /// Windows saw it going down after all, so it has to see it going up.
    fn let_through(&mut self, key: VIRTUAL_KEY) {
        self.swallowed[usize::from(key.0 as u8)] = false;
    }

    /// Nothing else to keep from Windows.
    fn is_over(&self) -> bool {
        self.done && !self.swallowed.contains(&true)
    }
}

fn modifier(key: VIRTUAL_KEY) -> Option<HOT_KEY_MODIFIERS> {
    match key {
        VK_LWIN | VK_RWIN => Some(MOD_WIN),
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => Some(MOD_CONTROL),
        VK_MENU | VK_LMENU | VK_RMENU => Some(MOD_ALT),
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => Some(MOD_SHIFT),
        _ => None,
    }
}

thread_local! {
    /// For the hook, which gets nothing else: who records, and what so far.
    static LISTENING: RefCell<Option<(HWND, Recorder)>> = const { RefCell::new(None) };
}

/// The keyboard of the whole system goes through `on_key` while this lives: the shortcuts of the program would
/// fire otherwise, and Win would open the Start menu.
struct Hook(HHOOK);

impl Hook {
    fn set(panel: HWND) -> Result<Self> {
        let held = (1..=254)
            .filter(|&code| unsafe { GetAsyncKeyState(code) } < 0)
            .map(|code| VIRTUAL_KEY(code as u16));
        LISTENING.set(Some((panel, Recorder::new(held))));
        let instance = unsafe { GetModuleHandleW(None)? }.into();
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(instance), 0)? };
        Ok(Self(hook))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        LISTENING.set(None);
        if let Err(error) = unsafe { UnhookWindowsHookEx(self.0) } {
            eprintln!("could not let go of the keyboard: {error}");
        }
    }
}

/// Windows waits for this on every key of every program, so it only takes note and posts.
extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // What other programs type is none of its business.
        if !event.flags.contains(LLKHF_INJECTED) {
            let key = VIRTUAL_KEY(event.vkCode as u16);
            if swallow(key, !event.flags.contains(LLKHF_UP)) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn swallow(key: VIRTUAL_KEY, down: bool) -> bool {
    LISTENING.with_borrow_mut(|listening| {
        let Some((panel, recorder)) = listening else {
            return false;
        };
        // Never what is typed somewhere else, even before the panel hears that it lost the keyboard.
        if down && unsafe { GetForegroundWindow() } != *panel {
            recorder.let_through(key);
            return false;
        }
        let (swallow, recorded) = recorder.key(key, down);
        let post = |message, wparam, lparam| {
            let posted =
                unsafe { PostMessageW(Some(*panel), message, WPARAM(wparam), LPARAM(lparam)) };
            if let Err(error) = posted {
                eprintln!("could not send a message: {error}");
            }
        };
        if let Some((modifiers, key)) = recorded {
            post(RECORDED, modifiers.0 as usize, key.0 as isize);
        }
        if swallow && !down && recorder.is_over() {
            post(RELEASED, 0, 0);
        }
        if swallow && down {
            start_timer(*panel);
        }
        swallow
    })
}

/// Starts it over if it was running.
fn start_timer(panel: HWND) {
    if unsafe { SetTimer(Some(panel), RECORDING_TIMER, RECORDING_MILLISECONDS, None) } == 0 {
        eprintln!("recording will not time out");
    }
}

struct Panel {
    window: HWND,
    canvas: Canvas,
    theme: Theme,
    scale: f32,
    layout: Layout,
    zone: Shortcut,
    pause: Shortcut,
    autostart: bool,
    language: Language,
    /// `None` until the keyboard is used.
    focus: Option<usize>,
    hovered: Option<usize>,
    pressed: Option<usize>,
    /// The action waiting for its keys.
    recording: Option<usize>,
    /// Outlives `recording` until the keys are up.
    hook: Option<Hook>,
    /// What went wrong with the keys of an action.
    problem: Option<(usize, Problem)>,
    wants_menu: bool,
}

impl Panel {
    fn set_title(&self) {
        let title = HSTRING::from(text::strings().settings_window);
        if let Err(error) = unsafe { SetWindowTextW(self.window, &title) } {
            eprintln!("could not name the settings window: {error}");
        }
    }

    fn draw(&self) -> Result<()> {
        let theme = &self.theme;
        let strings = text::strings();
        let scale = self.scale;
        let all = Region {
            x: 0,
            y: 0,
            width: self.layout.width,
            height: self.layout.height,
        };
        let line = |x: f32, y: f32, width: f32, height: f32| Region {
            x: px(x, scale),
            y: px(y, scale),
            width: px(width, scale),
            height: px(height, scale),
        };
        self.canvas.draw(|paint| {
            paint.fill(all, 8.0 * scale, theme.background);
            paint.stroke(all, 8.0 * scale, scale, theme.stroke);
            let title = line(MARGIN + 4.0, 12.0, WIDTH - 2.0 * MARGIN, 28.0);
            paint.title(strings.settings, title, 18.0 * scale, theme.text)?;
            for card in self.layout.cards {
                paint.fill(card, 8.0 * scale, theme.card);
                paint.stroke(card, 8.0 * scale, scale, theme.stroke);
            }
            for second in [PAUSE, LANGUAGE] {
                let hairline = Region {
                    height: px(1.0, scale).max(1),
                    ..self.layout.rows[second]
                };
                paint.fill(hairline, 0.0, theme.stroke);
            }
            let language = self.layout.targets[LANGUAGE];
            if self.hovered == Some(LANGUAGE) {
                let color = if self.pressed == self.hovered {
                    theme.pressed
                } else {
                    theme.hover
                };
                paint.fill(language, 4.0 * scale, color);
            }
            // Glyphs of Segoe Fluent Icons: crop, pause, power, globe.
            let glyphs = ["\u{E7A8}", "\u{E769}", "\u{E7E8}", "\u{E774}"];
            for (item, glyph) in glyphs.into_iter().enumerate() {
                let row = self.layout.rows[item];
                let icon = Region {
                    x: row.x + px(16.0, scale),
                    width: px(20.0, scale),
                    ..row
                };
                paint.icon(glyph, icon, 16.0 * scale, theme.text)?;
                let area = Region {
                    x: row.x + px(LABEL, scale),
                    width: self.layout.targets[item].x - row.x - px(LABEL + 12.0, scale),
                    ..row
                };
                match item {
                    ZONE | PAUSE => self.draw_shortcut(paint, item, area)?,
                    AUTOSTART => {
                        let label = strings.start_with_windows;
                        paint.text_left(label, area, 14.0 * scale, theme.text)?;
                        self.draw_switch(paint);
                    }
                    _ => {
                        let area = Region {
                            width: px(140.0, scale),
                            ..area
                        };
                        paint.text_left(strings.language, area, 14.0 * scale, theme.text)?;
                        self.draw_language(paint)?;
                    }
                }
            }
            if let Some(item) = self.focus {
                let mut ring = self.layout.targets[item];
                // Around the controls, and inside the row that is its own control.
                if item != LANGUAGE {
                    let out = px(3.0, scale);
                    ring = Region {
                        x: ring.x - out,
                        y: ring.y - out,
                        width: ring.width + 2 * out,
                        height: ring.height + 2 * out,
                    };
                }
                let radius = if item == AUTOSTART {
                    ring.height as f32 / 2.0
                } else {
                    6.0 * scale
                };
                paint.stroke(ring, radius, 2.0 * scale, theme.text);
            }
            let footer = line(0.0, 292.0, WIDTH, 20.0);
            let version = concat!("PickyZone ", env!("CARGO_PKG_VERSION"));
            paint.text(version, footer, 12.0 * scale, theme.muted)
        })
    }

    /// The name of the action, its keys or what is going on with them below, and the button.
    fn draw_shortcut(&self, paint: &Paint, item: usize, area: Region) -> Result<()> {
        let theme = &self.theme;
        let strings = text::strings();
        let scale = self.scale;
        let (name, keys) = if item == ZONE {
            (strings.choose_zone, self.zone)
        } else {
            (strings.pause, self.pause)
        };
        let part = |top: f32, height: f32| Region {
            y: area.y + px(top, scale),
            height: px(height, scale),
            ..area
        };
        paint.text_left(name, part(10.0, 22.0), 14.0 * scale, theme.text)?;
        let below = part(32.0, 18.0);
        let size = 12.0 * scale;
        let recording = self.recording == Some(item);
        match self.problem.filter(|&(of, _)| of == item) {
            _ if recording => {
                paint.text_left(strings.press_keys, below, size, theme.highlight)?;
            }
            Some((_, problem)) => {
                let message = match problem {
                    Problem::NeedsModifier => strings.needs_modifier,
                    Problem::Everyday => strings.everyday,
                    Problem::UsedByOtherAction => strings.used_by_other_action,
                    Problem::UsedByOtherApp => strings.used_by_other_app,
                };
                let warning = Region {
                    width: px(12.0, scale),
                    ..below
                };
                paint.icon("\u{E7BA}", warning, size, theme.critical)?;
                let rest = Region {
                    x: below.x + px(17.0, scale),
                    width: below.width - px(17.0, scale),
                    ..below
                };
                paint.text_left(message, rest, size, theme.critical)?;
            }
            None => paint.text_left(&keys.name(), below, size, theme.muted)?,
        }
        let button = self.layout.targets[item];
        let color = match (self.hovered == Some(item), self.pressed == Some(item)) {
            (true, true) => theme.pressed,
            (true, false) => theme.hover,
            _ => theme.card,
        };
        paint.fill(button, 4.0 * scale, color);
        paint.stroke(button, 4.0 * scale, scale, theme.stroke);
        let label = if recording {
            strings.cancel
        } else {
            strings.change
        };
        paint.text(label, button, 14.0 * scale, theme.text)
    }

    /// As the ones of Windows.
    fn draw_switch(&self, paint: &Paint) {
        let theme = &self.theme;
        let scale = self.scale;
        let track = self.layout.targets[AUTOSTART];
        let radius = track.height as f32 / 2.0;
        let (knob_color, center) = if self.autostart {
            paint.fill(track, radius, theme.highlight);
            (theme.on_highlight, 30.0)
        } else {
            if self.hovered == Some(AUTOSTART) {
                paint.fill(track, radius, theme.hover);
            }
            paint.stroke(track, radius, scale, theme.muted);
            (theme.muted, 10.0)
        };
        // It grows under the pointer.
        let size = px(
            if self.hovered == Some(AUTOSTART) {
                14.0
            } else {
                12.0
            },
            scale,
        );
        let knob = Region {
            x: track.x + px(center, scale) - size / 2,
            y: track.y + (track.height - size) / 2,
            width: size,
            height: size,
        };
        paint.fill(knob, size as f32 / 2.0, knob_color);
    }

    /// The language in use and a chevron, at the right.
    fn draw_language(&self, paint: &Paint) -> Result<()> {
        let theme = &self.theme;
        let scale = self.scale;
        let row = self.layout.rows[LANGUAGE];
        let chevron = Region {
            x: row.right() - px(28.0, scale),
            width: px(12.0, scale),
            ..row
        };
        paint.icon("\u{E70D}", chevron, 12.0 * scale, theme.muted)?;
        let value = Region {
            x: row.x + px(LABEL + 140.0, scale),
            width: chevron.x - row.x - px(LABEL + 148.0, scale),
            ..row
        };
        let name = language_name(self.language);
        paint.text_right(name, value, 14.0 * scale, theme.muted)
    }

    fn redraw(&self) {
        if let Err(error) = self.draw() {
            eprintln!("could not draw the settings: {error}");
        }
    }

    fn close(&mut self) {
        self.stop_recording();
        unsafe { PostQuitMessage(0) };
    }

    fn activate(&mut self, item: usize) {
        self.problem = None;
        if self.recording == Some(item) {
            self.cancel_recording();
            return self.redraw();
        }
        self.stop_recording();
        match item {
            ZONE | PAUSE => self.record(item),
            AUTOSTART => self.toggle_autostart(),
            _ => self.wants_menu = true,
        }
        self.redraw();
    }

    fn record(&mut self, item: usize) {
        match Hook::set(self.window) {
            Ok(hook) => {
                self.hook = Some(hook);
                self.recording = Some(item);
                start_timer(self.window);
            }
            Err(error) => eprintln!("could not listen to the keyboard: {error}"),
        }
    }

    /// Lets go of the keyboard when the keys are up: a Win that is still down would open the Start menu.
    fn cancel_recording(&mut self) {
        self.recording = None;
        let over = LISTENING.with_borrow_mut(|listening| {
            listening.as_mut().is_none_or(|(_, recorder)| {
                recorder.done = true;
                recorder.is_over()
            })
        });
        if over {
            self.stop_recording();
        }
    }

    /// Lets go of the keyboard at once.
    fn stop_recording(&mut self) {
        // Fails when it was not running.
        let _ = unsafe { KillTimer(Some(self.window), RECORDING_TIMER) };
        self.recording = None;
        self.hook = None;
    }

    fn recorded(&mut self, modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) {
        // The hook stays until the keys are up.
        let Some(item) = self.recording.take() else {
            return;
        };
        if modifiers.0 != 0 || key != VK_ESCAPE {
            let typed = Shortcut::new(modifiers, key);
            if let Err(problem) = self.change(item, typed) {
                self.problem = Some((item, problem));
            }
        }
        self.redraw();
    }

    fn change(&mut self, item: usize, typed: Option<Shortcut>) -> std::result::Result<(), Problem> {
        // Read again: the other one may follow this one, when both were the defaults.
        let (zone, pause) = (settings::zone_shortcut(), settings::pause_shortcut());
        let (current, other) = if item == ZONE {
            (zone, pause)
        } else {
            (pause, zone)
        };
        let Some(shortcut) = judge(typed, current, other)? else {
            // It may not be working, if another app had it before.
            app::settings_changed();
            return Ok(());
        };
        if !self.is_free(shortcut) {
            return Err(Problem::UsedByOtherApp);
        }
        if item == ZONE {
            settings::set_zone_shortcut(shortcut);
        } else {
            settings::set_pause_shortcut(shortcut);
        }
        self.zone = settings::zone_shortcut();
        self.pause = settings::pause_shortcut();
        app::settings_changed();
        Ok(())
    }

    fn is_free(&self, shortcut: Shortcut) -> bool {
        if shortcut.register(self.window, PROBE).is_err() {
            return false;
        }
        if let Err(error) = unsafe { UnregisterHotKey(Some(self.window), PROBE) } {
            eprintln!("could not release the shortcut: {error}");
        }
        true
    }

    fn toggle_autostart(&mut self) {
        if let Err(error) = autostart::set(!self.autostart) {
            eprintln!("could not change whether it starts with Windows: {error}");
        }
        self.autostart = autostart::is_enabled();
    }

    fn set_language(&mut self, language: Language) {
        settings::set_language(language);
        text::reload();
        self.language = language;
        self.set_title();
        self.redraw();
        app::settings_changed();
    }

    fn hover(&mut self, item: Option<usize>) {
        if item != self.hovered {
            self.hovered = item;
            self.redraw();
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY, repeated: bool) {
        // A message goes away with whatever the user does next.
        self.problem = None;
        match key {
            VK_ESCAPE if self.recording.is_some() => self.cancel_recording(),
            VK_ESCAPE => return self.close(),
            VK_TAB => {
                let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
                self.focus = Some(next_focus(self.focus, back));
            }
            VK_DOWN => self.focus = Some(next_focus(self.focus, false)),
            VK_UP => self.focus = Some(next_focus(self.focus, true)),
            VK_SPACE | VK_RETURN if !repeated => {
                if let Some(item) = self.focus {
                    return self.activate(item);
                }
            }
            _ => {}
        }
        self.redraw();
    }
}

impl Handler for Panel {
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        let point = (
            i32::from(lparam.0 as i16),
            i32::from((lparam.0 >> 16) as i16),
        );
        match message {
            // A menu of its own does not take the activation.
            WM_ACTIVATE => {
                if wparam.0 as u16 == WA_INACTIVE as u16 {
                    self.close();
                }
                return false;
            }
            SHOW => {
                if !unsafe { SetForegroundWindow(self.window) }.as_bool() {
                    eprintln!("could not bring the settings to the front");
                }
            }
            WM_KEYDOWN => {
                const WAS_DOWN: isize = 1 << 30;
                self.key(VIRTUAL_KEY(wparam.0 as u16), lparam.0 & WAS_DOWN != 0);
            }
            RECORDED => self.recorded(
                HOT_KEY_MODIFIERS(wparam.0 as u32),
                VIRTUAL_KEY(lparam.0 as u16),
            ),
            RELEASED if self.recording.is_none() => self.stop_recording(),
            WM_TIMER => {
                self.stop_recording();
                self.redraw();
            }
            WM_MOUSEMOVE => {
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.window,
                    dwHoverTime: 0,
                };
                if let Err(error) = unsafe { TrackMouseEvent(&mut leave) } {
                    eprintln!("could not follow the pointer: {error}");
                }
                self.hover(self.layout.item_at(point));
            }
            WM_MOUSELEAVE => self.hover(None),
            WM_LBUTTONDOWN => {
                self.focus = None;
                self.problem = None;
                self.pressed = self.layout.item_at(point);
                unsafe { SetCapture(self.window) };
                self.redraw();
            }
            WM_LBUTTONUP => {
                let pressed = self.pressed.take();
                // Fails when the capture is already gone.
                let _ = unsafe { ReleaseCapture() };
                match pressed.filter(|_| pressed == self.layout.item_at(point)) {
                    Some(item) => self.activate(item),
                    None => self.redraw(),
                }
            }
            WM_CAPTURECHANGED => {
                if self.pressed.take().is_some() {
                    self.redraw();
                }
            }
            WM_CLOSE => self.close(),
            _ => return false,
        }
        true
    }

    fn deferred(&mut self) -> Option<window::Deferred<Self>> {
        self.wants_menu
            .then_some(choose_language as window::Deferred<Self>)
    }
}

fn language_name(language: Language) -> &'static str {
    match language {
        Language::Automatic => text::strings().automatic,
        Language::Spanish => "Español",
        Language::English => "English",
    }
}

/// Outside of any message, because the menu runs its own loop.
fn choose_language(panel: &RefCell<Panel>, window: HWND) {
    let Some((at, current)) = ({
        let mut panel = panel.borrow_mut();
        mem::take(&mut panel.wants_menu).then(|| {
            let row = panel.layout.rows[LANGUAGE];
            let mut at = POINT {
                x: row.right() - px(8.0, panel.scale),
                y: row.bottom() - px(8.0, panel.scale),
            };
            // Only fails without a window.
            let _ = unsafe { ClientToScreen(window, &mut at) };
            (at, panel.language)
        })
    }) else {
        return;
    };
    match language_menu(window, at, current) {
        Ok(Some(language)) => panel.borrow_mut().set_language(language),
        Ok(None) => {}
        Err(error) => eprintln!("could not show the languages: {error}"),
    }
}

/// Waits for a choice. `None` if it was closed without one.
fn language_menu(window: HWND, at: POINT, current: Language) -> Result<Option<Language>> {
    unsafe {
        let menu = CreatePopupMenu()?;
        // The ids start at one: zero means that nothing was chosen.
        for (id, language) in (1..).zip(LANGUAGES) {
            let name = HSTRING::from(language_name(language));
            AppendMenuW(menu, MF_STRING, id, &name)?;
        }
        let checked = (1..)
            .zip(LANGUAGES)
            .find(|&(_, language)| language == current)
            .map_or(1, |(id, _)| id);
        CheckMenuRadioItem(menu, 1, LANGUAGES.len() as u32, checked, MF_BYCOMMAND.0)?;
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_RIGHTALIGN;
        let chosen = TrackPopupMenuEx(menu, flags.0, at.x, at.y, window, None).0 as usize;
        DestroyMenu(menu)?;
        Ok(chosen
            .checked_sub(1)
            .and_then(|index| LANGUAGES.get(index).copied()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_K;

    #[test]
    fn everything_fits_in_its_place_at_any_scale() {
        for scale in [1.0, 1.5] {
            let layout = Layout::new(scale);
            assert_eq!(layout.width, px(420.0, scale));
            let inside = |inner: Region, outer: Region| {
                inner.x >= outer.x
                    && inner.y >= outer.y
                    && inner.right() <= outer.right()
                    && inner.bottom() <= outer.bottom()
            };
            let window = Region {
                x: 0,
                y: 0,
                width: layout.width,
                height: layout.height,
            };
            for item in 0..ITEMS {
                let (row, target) = (layout.rows[item], layout.targets[item]);
                assert!(inside(target, row), "{scale} {item}");
                assert!(inside(row, layout.cards[item / 2]), "{scale} {item}");
                assert!(inside(layout.cards[item / 2], window), "{scale} {item}");
                if item > 0 {
                    assert!(layout.rows[item - 1].bottom() <= row.y, "{scale} {item}");
                }
            }
        }
    }

    #[test]
    fn finds_what_is_under_the_pointer() {
        for scale in [1.0, 1.5] {
            let layout = Layout::new(scale);
            for (item, target) in layout.targets.into_iter().enumerate() {
                let middle = (target.x + target.width / 2, target.y + target.height / 2);
                assert_eq!(layout.item_at(middle), Some(item), "{scale}");
                assert_eq!(layout.item_at((target.x, target.y)), Some(item), "{scale}");
            }
            assert_eq!(layout.item_at((0, 0)), None);
            // The label of a shortcut does nothing, the one of the language opens the menu.
            let label = |item: usize| {
                let row = layout.rows[item];
                (row.x + px(LABEL, scale), row.y + row.height / 2)
            };
            assert_eq!(layout.item_at(label(ZONE)), None);
            assert_eq!(layout.item_at(label(LANGUAGE)), Some(LANGUAGE));
        }
    }

    #[test]
    fn the_focus_goes_around_both_ways() {
        let mut focus = None;
        for item in [ZONE, PAUSE, AUTOSTART, LANGUAGE, ZONE] {
            focus = Some(next_focus(focus, false));
            assert_eq!(focus, Some(item));
        }
        assert_eq!(next_focus(focus, true), LANGUAGE);
        assert_eq!(next_focus(None, true), LANGUAGE);
    }

    fn down(recorder: &mut Recorder, key: VIRTUAL_KEY) -> bool {
        let (swallowed, recorded) = recorder.key(key, true);
        assert_eq!(recorded, None, "{key:?}");
        swallowed
    }

    fn up(recorder: &mut Recorder, key: VIRTUAL_KEY) -> bool {
        recorder.key(key, false).0
    }

    fn fresh() -> Recorder {
        Recorder::new(std::iter::empty())
    }

    #[test]
    fn records_win_shift_k_and_keeps_all_of_it_from_windows() {
        let mut recorder = fresh();
        assert!(down(&mut recorder, VK_LWIN));
        assert!(down(&mut recorder, VK_LSHIFT));
        assert_eq!(
            recorder.key(VK_K, true),
            (true, Some((MOD_WIN | MOD_SHIFT, VK_K)))
        );
        // It repeats while held.
        assert!(down(&mut recorder, VK_K));
        assert!(up(&mut recorder, VK_K));
        assert!(up(&mut recorder, VK_LWIN));
        assert!(!recorder.is_over());
        assert!(up(&mut recorder, VK_LSHIFT));
        assert!(recorder.is_over());
    }

    #[test]
    fn takes_modifiers_in_any_order_and_from_either_side() {
        let mut recorder = fresh();
        for key in [VK_RSHIFT, VK_RMENU, VK_RCONTROL, VK_RWIN] {
            assert!(down(&mut recorder, key));
        }
        let all = MOD_WIN | MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        assert_eq!(recorder.key(VK_K, true), (true, Some((all, VK_K))));
    }

    #[test]
    fn forgets_a_modifier_released_before_the_key() {
        let mut recorder = fresh();
        assert!(down(&mut recorder, VK_LCONTROL));
        assert!(down(&mut recorder, VK_LSHIFT));
        assert!(up(&mut recorder, VK_LSHIFT));
        assert_eq!(recorder.key(VK_K, true), (true, Some((MOD_CONTROL, VK_K))));
    }

    #[test]
    fn shift_with_a_key_is_typing_not_a_shortcut() {
        let mut recorder = fresh();
        assert!(down(&mut recorder, VK_LSHIFT));
        let (_, recorded) = recorder.key(VK_K, true);
        let (modifiers, key) = recorded.expect("recorded");
        assert_eq!(Shortcut::new(modifiers, key), None);
    }

    #[test]
    fn escape_alone_has_no_modifiers_and_with_them_is_a_candidate() {
        let mut recorder = fresh();
        let none = HOT_KEY_MODIFIERS(0);
        assert_eq!(
            recorder.key(VK_ESCAPE, true),
            (true, Some((none, VK_ESCAPE)))
        );
        assert!(up(&mut recorder, VK_ESCAPE));
        assert!(recorder.is_over());

        let mut recorder = fresh();
        assert!(down(&mut recorder, VK_LCONTROL));
        assert_eq!(
            recorder.key(VK_ESCAPE, true),
            (true, Some((MOD_CONTROL, VK_ESCAPE)))
        );
    }

    #[test]
    fn leaves_alone_what_was_held_from_before() {
        // As Windows tells it: the generic Shift along with the left one.
        let mut recorder = Recorder::new([VK_RETURN, VK_SHIFT, VK_LSHIFT].into_iter());
        assert!(!down(&mut recorder, VK_RETURN));
        assert!(!up(&mut recorder, VK_RETURN));
        // It is still held, so it counts.
        assert!(down(&mut recorder, VK_LCONTROL));
        assert_eq!(
            recorder.key(VK_K, true),
            (true, Some((MOD_CONTROL | MOD_SHIFT, VK_K)))
        );
        assert!(!up(&mut recorder, VK_LSHIFT));
    }

    #[test]
    fn records_only_once() {
        let mut recorder = fresh();
        assert!(recorder.key(VK_K, true).0);
        assert!(!down(&mut recorder, VK_TAB));
        assert!(!down(&mut recorder, VK_TAB));
        assert!(!up(&mut recorder, VK_TAB));
    }

    #[test]
    fn saves_only_a_new_and_valid_shortcut() {
        let (zone, pause) = (Shortcut::ZONE_DEFAULT, Shortcut::PAUSE_DEFAULT);
        let other = Shortcut::new(MOD_WIN | MOD_ALT, VK_K).expect("valid");
        let copy = Shortcut::new(MOD_CONTROL, VIRTUAL_KEY(b'C'.into())).expect("valid");
        assert_eq!(judge(Some(copy), zone, pause), Err(Problem::Everyday));
        assert_eq!(judge(None, zone, pause), Err(Problem::NeedsModifier));
        assert_eq!(judge(Some(zone), zone, pause), Ok(None));
        assert_eq!(
            judge(Some(pause), zone, pause),
            Err(Problem::UsedByOtherAction)
        );
        assert_eq!(judge(Some(other), zone, pause), Ok(Some(other)));
    }
}
