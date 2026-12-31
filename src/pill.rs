//! The buttons next to the shared region, and the line of text that explains them. Only who shares sees them.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, ShowWindow, SW_SHOWNOACTIVATE, WM_CAPTURECHANGED, WM_CLOSE,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_TIMER, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use crate::canvas::{px, Canvas, Graphics};
use crate::monitor::Monitor;
use crate::region::Region;
use crate::session;
use crate::settings::{self, Shortcut};
use crate::text;
use crate::theme::{Color, Theme, DANGER, DANGER_PRESSED, WHITE};
use crate::window::{self, exclude_from_capture, Handler, Window};

const CLASS: PCWSTR = w!("PickyZonePill");
const LABEL_CLASS: PCWSTR = w!("PickyZoneLabel");

// In DIPs.
const BUTTON: f32 = 40.0;
const PADDING: f32 = 4.0;
const SPACING: f32 = 2.0;
/// Between the pill and the region, and between a label and what it explains.
const GAP: f32 = 8.0;

/// The buttons, from top to bottom.
const PAUSE: usize = 0;
const CHANGE_ZONE: usize = 1;
const MOVE: usize = 2;
const STOP: usize = 3;

const HINT_TIMER: usize = 1;
const HINT_MILLISECONDS: u32 = 6000;

pub struct Pill {
    window: Window<Buttons>,
}

impl Pill {
    /// Next to `region`. `owner` gets the messages of `session` when a button is clicked. The label of the
    /// pause names its keys only if they work.
    pub fn open(
        graphics: &Graphics,
        theme: Theme,
        owner: HWND,
        monitor: Monitor,
        region: Region,
        paused: bool,
        pause_shortcut: Option<Shortcut>,
    ) -> Result<Self> {
        let scale = monitor.scale();
        let button = px(BUTTON, scale);
        let padding = px(PADDING, scale);
        let spacing = px(SPACING, scale);
        let width = button + 2 * padding;
        let height = 4 * button + 3 * spacing + 2 * padding;
        let bounds = region.beside(monitor.bounds, width, height, px(GAP, scale));
        let buttons = [PAUSE, CHANGE_ZONE, MOVE, STOP].map(|index| Region {
            x: padding,
            y: padding + index as i32 * (button + spacing),
            width: button,
            height: button,
        });
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let window = Window::open(CLASS, style, bounds, |window| {
            exclude_from_capture(window)?;
            let pill = Buttons {
                window,
                owner,
                graphics: graphics.clone(),
                canvas: graphics.canvas(window, bounds.width, bounds.height)?,
                theme,
                monitor,
                bounds,
                buttons,
                paused,
                movable: (region.width, region.height)
                    != (monitor.bounds.width, monitor.bounds.height),
                hovered: None,
                pressed: None,
                grabbed: (0, 0),
                offset: (0, 0),
                label: None,
                pause_shortcut,
            };
            pill.draw()?;
            Ok(pill)
        })?;
        let _ = unsafe { ShowWindow(window.handle(), SW_SHOWNOACTIVATE) };
        Ok(Self { window })
    }

    pub fn handle(&self) -> HWND {
        self.window.handle()
    }

    /// How far the move button has been dragged.
    pub fn offset(&self) -> (i32, i32) {
        self.window.handler().borrow().offset
    }

    /// Says for a while which window to share.
    pub fn show_hint(&self) {
        let mut pill = self.window.handler().borrow_mut();
        let bounds = pill.bounds;
        pill.show_label(bounds, text::strings().share_hint);
        if unsafe { SetTimer(Some(pill.window), HINT_TIMER, HINT_MILLISECONDS, None) } == 0 {
            eprintln!("the hint will stay until the pointer visits the buttons");
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let mut pill = self.window.handler().borrow_mut();
        pill.paused = paused;
        if pill.hovered == Some(PAUSE) {
            pill.explain(PAUSE);
        }
        pill.redraw();
    }
}

struct Buttons {
    window: HWND,
    owner: HWND,
    graphics: Graphics,
    canvas: Canvas,
    theme: Theme,
    monitor: Monitor,
    /// On the screen.
    bounds: Region,
    /// Inside the window.
    buttons: [Region; 4],
    paused: bool,
    /// False when the region fills the monitor: there is nowhere to move it.
    movable: bool,
    hovered: Option<usize>,
    pressed: Option<usize>,
    /// Where the pointer took the move button, inside the window, and how far it went since.
    grabbed: (i32, i32),
    offset: (i32, i32),
    label: Option<Label>,
    pause_shortcut: Option<Shortcut>,
}

impl Buttons {
    fn draw(&self) -> Result<()> {
        let theme = &self.theme;
        let scale = self.monitor.scale();
        let all = Region {
            x: 0,
            y: 0,
            ..self.bounds
        };
        self.canvas.draw(|paint| {
            paint.fill(all, 12.0 * scale, theme.card);
            paint.stroke(all, 12.0 * scale, scale, theme.stroke);
            for (index, &area) in self.buttons.iter().enumerate() {
                let hovered = self.hovered == Some(index);
                let pressed = hovered && self.pressed == Some(index);
                let danger = hovered && index == STOP;
                if hovered {
                    let background = match (danger, pressed) {
                        (true, false) => DANGER,
                        (true, true) => DANGER_PRESSED,
                        (false, false) => theme.hover,
                        (false, true) => theme.pressed,
                    };
                    paint.fill(area, 8.0 * scale, background);
                }
                // Glyphs of Segoe Fluent Icons: pause or play, crop, move, stop.
                let glyph = match index {
                    PAUSE if self.paused => "\u{E768}",
                    PAUSE => "\u{E769}",
                    CHANGE_ZONE => "\u{E7A8}",
                    MOVE => "\u{E7C2}",
                    _ => "\u{E71A}",
                };
                let color = match index {
                    MOVE if !self.movable => Color {
                        a: 0.35,
                        ..theme.text
                    },
                    _ if danger => WHITE,
                    _ => theme.text,
                };
                paint.icon(glyph, area, 16.0 * scale, color)?;
            }
            Ok(())
        })
    }

    fn redraw(&self) {
        if let Err(error) = self.draw() {
            eprintln!("could not draw the buttons: {error}");
        }
    }

    fn button_at(&self, lparam: LPARAM) -> Option<usize> {
        let at = point(lparam);
        self.buttons
            .iter()
            .position(|button| button.contains(at))
            .filter(|&button| button != MOVE || self.movable)
    }

    fn hover(&mut self, button: Option<usize>) {
        if button == self.hovered {
            return;
        }
        self.hovered = button;
        match button {
            Some(index) => self.explain(index),
            None => self.label = None,
        }
        self.redraw();
    }

    fn explain(&mut self, index: usize) {
        let strings = text::strings();
        let (name, keys) = match index {
            PAUSE => (
                if self.paused {
                    strings.resume
                } else {
                    strings.pause
                },
                self.pause_shortcut.map(Shortcut::name),
            ),
            // The other process has it, and may have changed it meanwhile.
            CHANGE_ZONE => (strings.change_zone, Some(settings::zone_shortcut().name())),
            MOVE => (strings.move_zone, None),
            _ => (strings.stop, None),
        };
        let explanation = keys.map_or(name.to_string(), |keys| format!("{name}  {keys}"));
        let button = self.buttons[index];
        let beside = Region {
            y: self.bounds.y + button.y,
            height: button.height,
            ..self.bounds
        };
        self.show_label(beside, &explanation);
    }

    fn show_label(&mut self, anchor: Region, text: &str) {
        // The old one goes first, so there are never two.
        self.label = None;
        self.label = Label::open(&self.graphics, self.theme, self.monitor, anchor, text)
            .map_err(|error| eprintln!("could not show the label: {error}"))
            .ok();
    }

    /// The window follows the pointer, so the button stays under it. The session moves the region.
    fn drag(&mut self, lparam: LPARAM) {
        let at = point(lparam);
        let step = (at.0 - self.grabbed.0, at.1 - self.grabbed.1);
        if step == (0, 0) {
            return;
        }
        self.offset.0 += step.0;
        self.offset.1 += step.1;
        self.bounds.x += step.0;
        self.bounds.y += step.1;
        window::move_to(self.window, self.bounds);
        window::notify(self.owner, session::MOVING, self.window);
    }

    fn release(&mut self, button: Option<usize>) {
        let pressed = self.pressed.take();
        // Fails when the capture is already gone.
        let _ = unsafe { ReleaseCapture() };
        if pressed == Some(MOVE) {
            window::notify(self.owner, session::MOVED, self.window);
        } else if let Some(index) = pressed.filter(|_| pressed == button) {
            let message = match index {
                PAUSE => session::PAUSE,
                CHANGE_ZONE => session::WAKE,
                _ => session::STOP,
            };
            if index == CHANGE_ZONE {
                self.hover(None);
            }
            window::notify(self.owner, message, self.window);
        }
        self.redraw();
    }
}

impl Handler for Buttons {
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        match message {
            // Let go where this window could not know, such as the lock screen.
            WM_MOUSEMOVE if self.pressed == Some(MOVE) && wparam.0 & MK_LBUTTON.0 as usize == 0 => {
                self.pressed = None;
                let _ = unsafe { ReleaseCapture() };
                window::notify(self.owner, session::MOVE_CANCELLED, self.window);
            }
            WM_MOUSEMOVE if self.pressed == Some(MOVE) => self.drag(lparam),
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
                self.hover(self.button_at(lparam));
            }
            WM_MOUSELEAVE => self.hover(None),
            WM_LBUTTONDOWN => {
                self.pressed = self.button_at(lparam);
                unsafe { SetCapture(self.window) };
                if self.pressed == Some(MOVE) {
                    self.label = None;
                    self.grabbed = point(lparam);
                    window::notify(self.owner, session::MOVING, self.window);
                }
                self.redraw();
            }
            WM_LBUTTONUP => {
                if self.pressed == Some(MOVE) {
                    self.drag(lparam);
                }
                self.release(self.button_at(lparam));
            }
            WM_CAPTURECHANGED => {
                if self.pressed.take() == Some(MOVE) {
                    window::notify(self.owner, session::MOVE_CANCELLED, self.window);
                }
                self.redraw();
            }
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(self.window), HINT_TIMER) };
                if self.hovered.is_none() {
                    self.label = None;
                }
            }
            // It goes away with the sharing, not on its own.
            WM_CLOSE => {}
            _ => return false,
        }
        true
    }
}

/// Where the pointer is, inside the window.
fn point(lparam: LPARAM) -> (i32, i32) {
    let low = lparam.0 as i16;
    let high = (lparam.0 >> 16) as i16;
    (low.into(), high.into())
}

/// A line of text next to something.
struct Label {
    _window: Window<Picture>,
}

impl Label {
    fn open(
        graphics: &Graphics,
        theme: Theme,
        monitor: Monitor,
        anchor: Region,
        text: &str,
    ) -> Result<Self> {
        let scale = monitor.scale();
        let size = 12.0 * scale;
        let (width, height) = graphics.measure(text, size)?;
        let bounds = anchor.beside(
            monitor.bounds,
            width + 2 * px(10.0, scale),
            height + 2 * px(6.0, scale),
            px(GAP, scale),
        );
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let window = Window::open(LABEL_CLASS, style, bounds, |window| {
            exclude_from_capture(window)?;
            let canvas = graphics.canvas(window, bounds.width, bounds.height)?;
            let all = Region {
                x: 0,
                y: 0,
                ..bounds
            };
            canvas.draw(|paint| {
                paint.fill(all, 4.0 * scale, theme.card);
                paint.stroke(all, 4.0 * scale, scale, theme.stroke);
                paint.text(text, all, size, theme.text)
            })?;
            Ok(Picture { _canvas: canvas })
        })?;
        let _ = unsafe { ShowWindow(window.handle(), SW_SHOWNOACTIVATE) };
        Ok(Self { _window: window })
    }
}

/// A window that only shows what was drawn on it once.
struct Picture {
    _canvas: Canvas,
}

impl Handler for Picture {
    fn handle(&mut self, message: u32, _: WPARAM, _: LPARAM) -> bool {
        message == WM_CLOSE
    }
}
