//! Chooses which part of a monitor to share: one of its zones, or a region dragged by hand.

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::SystemServices::MK_SHIFT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_DELETE, VK_ESCAPE, VK_LEFT, VK_NUMPAD1,
    VK_NUMPAD3, VK_RETURN, VK_RIGHT, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, LoadCursorW, SetCursor, SetForegroundWindow, ShowWindow,
    IDC_ARROW, IDC_CROSS, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETCURSOR,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

use crate::canvas::{px, Canvas, Graphics, Paint};
use crate::monitor::Monitor;
use crate::region::Region;
use crate::session;
use crate::text;
use crate::theme::{Theme, DANGER, DIM};
use crate::window::{self, exclude_from_capture, Handler, Window};

const CLASS: PCWSTR = w!("PickyZoneSelector");

pub struct Selector {
    window: Window<Picker>,
}

impl Selector {
    /// Covers `monitor` and takes the keyboard. `owner` gets `session::CHOSEN`, `CANCELLED` or `STOP`, once.
    /// `current` starts highlighted.
    pub fn open(
        graphics: &Graphics,
        theme: Theme,
        owner: HWND,
        monitor: Monitor,
        current: Option<Region>,
        sharing: bool,
    ) -> Result<Self> {
        let previous = unsafe { GetForegroundWindow() };
        let bounds = monitor.bounds;
        let zones = Region::zones(bounds);
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
        let window = Window::open(CLASS, style, bounds, |window| {
            if let Err(error) = exclude_from_capture(window) {
                eprintln!("the others can see the selector: {error}");
            }
            let strings = text::strings();
            let help = if sharing {
                format!("{} · {}", strings.selector_help, strings.stop_help)
            } else {
                strings.selector_help.to_string()
            };
            let picker = Picker {
                window,
                owner,
                monitor,
                canvas: graphics.canvas(window, bounds.width, bounds.height)?,
                theme,
                previous,
                sharing,
                // The middle one of three, or the only one.
                highlighted: current.unwrap_or(zones[zones.len() / 2]),
                card: Card::new(graphics, monitor, zones.len(), &help)?,
                help,
                zones,
                drag: None,
                hovered: None,
                pressed: None,
                choice: None,
                done: false,
            };
            picker.draw()?;
            if theme.animations {
                picker.canvas.fade(0.0, 1.0)?;
            }
            Ok(picker)
        })?;
        unsafe {
            let _ = ShowWindow(window.handle(), SW_SHOW);
            if !SetForegroundWindow(window.handle()).as_bool() {
                eprintln!("the selector opened without the keyboard");
            }
        }
        Ok(Self { window })
    }

    pub fn handle(&self) -> HWND {
        self.window.handle()
    }

    pub fn monitor(&self) -> Monitor {
        self.window.handler().borrow().monitor
    }

    pub fn choice(&self) -> Option<Region> {
        self.window.handler().borrow().choice
    }

    /// False if there is nothing to wait for before dropping it.
    pub fn fade_out(&self) -> bool {
        let mut picker = self.window.handler().borrow_mut();
        picker.retire();
        picker.theme.animations
            && picker
                .canvas
                .fade(1.0, 0.0)
                .map_err(|error| eprintln!("could not fade out: {error}"))
                .is_ok()
    }
}

struct Picker {
    window: HWND,
    owner: HWND,
    monitor: Monitor,
    canvas: Canvas,
    theme: Theme,
    /// Who had the keyboard, to give it back.
    previous: HWND,
    sharing: bool,
    /// On the screen, as `highlighted` and `drag`.
    zones: Vec<Region>,
    highlighted: Region,
    drag: Option<Drag>,
    card: Card,
    help: String,
    /// The zone buttons under the pointer and being clicked.
    hovered: Option<usize>,
    pressed: Option<usize>,
    choice: Option<Region>,
    /// Once it has answered, it ignores the user.
    done: bool,
}

struct Drag {
    from: (i32, i32),
    to: (i32, i32),
    /// `None` until the pointer moves.
    region: Option<Region>,
}

/// Where the parts of the card are, inside the window.
struct Card {
    area: Region,
    buttons: Vec<Region>,
    help: Region,
}

impl Card {
    fn new(graphics: &Graphics, monitor: Monitor, count: usize, help: &str) -> Result<Self> {
        let scale = monitor.scale();
        let padding = px(16.0, scale);
        let spacing = px(8.0, scale);
        let (width, height) = (px(128.0, scale), px(120.0, scale));
        let row = count as i32 * (width + spacing) - spacing;
        let help_width = graphics.measure(help, 12.0 * scale)?.0;
        let help_height = px(20.0, scale);
        let below = px(12.0, scale);
        let inner = row.max(help_width);
        let area = Region {
            x: (monitor.bounds.width - inner) / 2 - padding,
            y: px(48.0, scale),
            width: inner + 2 * padding,
            height: height + below + help_height + 2 * padding,
        };
        let buttons = (0..count as i32)
            .map(|index| Region {
                x: area.x + (area.width - row) / 2 + index * (width + spacing),
                y: area.y + padding,
                width,
                height,
            })
            .collect();
        Ok(Self {
            area,
            buttons,
            help: Region {
                y: area.y + padding + height + below,
                height: help_height,
                ..area
            },
        })
    }
}

impl Picker {
    fn draw(&self) -> Result<()> {
        let scale = self.monitor.scale();
        let origin = self.monitor.bounds;
        let all = Region {
            x: 0,
            y: 0,
            ..origin
        };
        let dragged = self.drag.as_ref().and_then(|drag| drag.region);
        let shown = dragged.unwrap_or(self.highlighted).relative_to(origin);
        // Red: letting go now would share nothing.
        let border = if shown.is_shareable() {
            self.theme.accent
        } else {
            DANGER
        };
        self.canvas.draw(|paint| {
            paint.fill(all, 0.0, DIM);
            paint.clear(shown);
            paint.stroke(shown, 0.0, 2.0 * scale, border);
            if let Some(region) = dragged {
                self.draw_size(paint, region)?;
            }
            self.draw_card(paint, dragged.is_none())
        })
    }

    /// The size of what is being dragged, below its right corner, or inside it when there is no room.
    fn draw_size(&self, paint: &Paint, region: Region) -> Result<()> {
        let scale = self.monitor.scale();
        let monitor = self.monitor.bounds;
        let region = region.relative_to(monitor);
        let size = 13.0 * scale;
        let mut text = format!("{} × {}", region.width, region.height);
        if !region.is_shareable() {
            text = format!("{text} · {}", text::strings().too_small);
        }
        let (text_width, text_height) = self.canvas.measure(&text, size)?;
        let width = text_width + px(20.0, scale);
        let height = text_height + px(10.0, scale);
        let gap = px(8.0, scale);
        let below = region.bottom() + gap;
        let label = Region {
            x: (region.right() - width).min(monitor.width - width).max(0),
            y: if below + height <= monitor.height {
                below
            } else {
                (region.bottom() - height - gap).max(0)
            },
            width,
            height,
        };
        paint.fill(label, 4.0 * scale, self.theme.card);
        paint.stroke(label, 4.0 * scale, scale, self.theme.stroke);
        paint.text(&text, label, size, self.theme.text)
    }

    fn draw_card(&self, paint: &Paint, mark: bool) -> Result<()> {
        let theme = &self.theme;
        let strings = text::strings();
        let scale = self.monitor.scale();
        let radius = 8.0 * scale;
        paint.fill(self.card.area, radius, theme.card);
        paint.stroke(self.card.area, radius, scale, theme.stroke);
        for (index, (&button, &zone)) in self.card.buttons.iter().zip(&self.zones).enumerate() {
            if self.hovered == Some(index) {
                paint.fill(button, 4.0 * scale, theme.hover);
            }
            if mark && zone == self.highlighted {
                paint.stroke(button, 4.0 * scale, 2.0 * scale, theme.highlight);
            } else {
                paint.stroke(button, 4.0 * scale, scale, theme.stroke);
            }
            self.draw_monitor(paint, button, zone);
            let name = match self.zones.len() {
                1 if zone == self.monitor.bounds => strings.whole_screen,
                1 => strings.widescreen_zone,
                _ => strings.zones[index],
            };
            let line = |top: f32, height: f32| Region {
                y: button.y + px(top, scale),
                height: px(height, scale),
                ..button
            };
            paint.text(name, line(66.0, 22.0), 14.0 * scale, theme.text)?;
            let key = Region {
                x: button.x + (button.width - px(20.0, scale)) / 2,
                width: px(20.0, scale),
                ..line(92.0, 20.0)
            };
            paint.stroke(key, 4.0 * scale, scale, theme.stroke);
            paint.text(&(index + 1).to_string(), key, 12.0 * scale, theme.muted)?;
        }
        paint.text(&self.help, self.card.help, 12.0 * scale, theme.muted)
    }

    /// A small drawing of the monitor with `zone` filled in.
    fn draw_monitor(&self, paint: &Paint, button: Region, zone: Region) {
        let scale = self.monitor.scale();
        let monitor = self.monitor.bounds;
        let (room_width, room_height) = (button.width - px(24.0, scale), px(48.0, scale));
        let shrink = (room_width as f32 / monitor.width as f32)
            .min(room_height as f32 / monitor.height as f32);
        let small = |length: i32| (length as f32 * shrink).round() as i32;
        let drawing = Region {
            x: button.x + (button.width - small(monitor.width)) / 2,
            y: button.y + px(12.0, scale) + (room_height - small(monitor.height)) / 2,
            width: small(monitor.width),
            height: small(monitor.height),
        };
        let zone = zone.relative_to(monitor);
        let filled = Region {
            x: drawing.x + small(zone.x),
            y: drawing.y + small(zone.y),
            width: small(zone.width),
            height: small(zone.height),
        };
        paint.fill(filled, 2.0 * scale, self.theme.highlight);
        paint.stroke(drawing, 2.0 * scale, scale, self.theme.muted);
    }

    fn redraw(&self) {
        if let Err(error) = self.draw() {
            eprintln!("could not draw the selector: {error}");
        }
    }

    /// Where the pointer is, on the screen. While dragging it may be outside the monitor.
    fn point(&self, lparam: LPARAM) -> (i32, i32) {
        let x = i32::from(lparam.0 as i16);
        let y = i32::from((lparam.0 >> 16) as i16);
        (self.monitor.bounds.x + x, self.monitor.bounds.y + y)
    }

    /// `point` measured from the corner of the window, as the card is.
    fn inside(&self, (x, y): (i32, i32)) -> (i32, i32) {
        (x - self.monitor.bounds.x, y - self.monitor.bounds.y)
    }

    fn button_at(&self, point: (i32, i32)) -> Option<usize> {
        let point = self.inside(point);
        self.card
            .buttons
            .iter()
            .position(|button| button.contains(point))
    }

    fn highlight(&mut self, region: Region) {
        if region != self.highlighted {
            self.highlighted = region;
            self.redraw();
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let digit = match key.0 {
            0x31..=0x33 => Some(usize::from(key.0 - 0x31)),
            code if (VK_NUMPAD1.0..=VK_NUMPAD3.0).contains(&code) => {
                Some(usize::from(code - VK_NUMPAD1.0))
            }
            _ => None,
        };
        if let Some(&zone) = digit.and_then(|index| self.zones.get(index)) {
            return self.choose(zone);
        }
        match key {
            VK_ESCAPE if self.drag.is_some() => {
                self.drag = None;
                self.release_capture();
                self.redraw();
            }
            VK_ESCAPE => self.finish(session::CANCELLED),
            VK_RETURN => self.choose(self.highlighted),
            VK_DELETE if self.sharing => self.finish(session::STOP),
            VK_LEFT | VK_RIGHT => {
                let last = self.zones.len() - 1;
                let at = self.zones.iter().position(|&zone| zone == self.highlighted);
                let next = match (at, key == VK_LEFT) {
                    (Some(index), true) => index.saturating_sub(1),
                    (Some(index), false) => (index + 1).min(last),
                    (None, true) => 0,
                    (None, false) => last,
                };
                self.highlight(self.zones[next]);
            }
            _ => {}
        }
    }

    fn press(&mut self, point: (i32, i32)) {
        self.pressed = self.button_at(point);
        if self.pressed.is_none() && !self.card.area.contains(self.inside(point)) {
            self.drag = Some(Drag {
                from: point,
                to: point,
                region: None,
            });
        }
        unsafe { SetCapture(self.window) };
    }

    fn pointer_moved(&mut self, point: (i32, i32), shift: bool) {
        let bounds = self.monitor.bounds;
        if let Some(drag) = &mut self.drag {
            drag.to = point;
            // A click alone draws nothing.
            if drag.region.is_none() && point == drag.from {
                return;
            }
            let region = Some(Region::dragged(bounds, drag.from, point, shift));
            if region != drag.region {
                drag.region = region;
                self.redraw();
            }
            return;
        }
        let hovered = self.button_at(point);
        if hovered != self.hovered {
            self.hovered = hovered;
            if let Some(index) = hovered {
                self.highlighted = self.zones[index];
            }
            self.redraw();
        }
    }

    fn release(&mut self, point: (i32, i32), shift: bool) {
        self.release_capture();
        let pressed = self.pressed.take();
        if let Some(drag) = self.drag.take() {
            if drag.region.is_some() || point != drag.from {
                let region = Region::dragged(self.monitor.bounds, drag.from, point, shift);
                if region.is_shareable() {
                    return self.choose(region);
                }
                self.redraw();
            }
        } else if let Some(index) = pressed.filter(|_| pressed == self.button_at(point)) {
            self.choose(self.zones[index]);
        }
    }

    fn release_capture(&self) {
        if unsafe { GetCapture() } == self.window {
            if let Err(error) = unsafe { ReleaseCapture() } {
                eprintln!("could not release the mouse: {error}");
            }
        }
    }

    fn choose(&mut self, region: Region) {
        self.choice = Some(region);
        self.highlighted = region;
        self.drag = None;
        // What stays on screen while it fades out.
        self.redraw();
        self.finish(session::CHOSEN);
    }

    fn finish(&mut self, message: u32) {
        if !self.done {
            self.retire();
            window::notify(self.owner, message, self.window);
        }
    }

    /// Stops listening to the user, and gives the keyboard back.
    fn retire(&mut self) {
        self.done = true;
        self.release_capture();
        // If the user already went somewhere else, they stay there.
        if unsafe { GetForegroundWindow() } == self.window && !self.previous.is_invalid() {
            let _ = unsafe { SetForegroundWindow(self.previous) };
        }
    }

    fn set_cursor(&self) {
        let mut at = POINT::default();
        let over_card = unsafe { GetCursorPos(&mut at) }.is_ok()
            && self.card.area.contains(self.inside((at.x, at.y)));
        let shape = if over_card { IDC_ARROW } else { IDC_CROSS };
        match unsafe { LoadCursorW(None, shape) } {
            Ok(cursor) => {
                unsafe { SetCursor(Some(cursor)) };
            }
            Err(error) => eprintln!("could not change the pointer: {error}"),
        }
    }
}

impl Handler for Picker {
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
        let shift = wparam.0 & MK_SHIFT.0 as usize != 0;
        match message {
            WM_SETCURSOR => self.set_cursor(),
            // Windows gives it the keyboard on this message too.
            WM_ACTIVATE => {
                if wparam.0 as u16 == WA_INACTIVE as u16 {
                    self.finish(session::CANCELLED);
                }
                return false;
            }
            WM_CLOSE => self.finish(session::CANCELLED),
            _ if self.done => return false,
            // Shift changes the zone even with the pointer still.
            WM_KEYDOWN | WM_KEYUP if wparam.0 == usize::from(VK_SHIFT.0) => {
                if let Some(to) = self.drag.as_ref().map(|drag| drag.to) {
                    self.pointer_moved(to, message == WM_KEYDOWN);
                }
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wparam.0 as u16)),
            WM_MOUSEMOVE => self.pointer_moved(self.point(lparam), shift),
            WM_LBUTTONDOWN => self.press(self.point(lparam)),
            WM_LBUTTONUP => self.release(self.point(lparam), shift),
            WM_CAPTURECHANGED => {
                self.pressed = None;
                if self.drag.take().is_some() {
                    self.redraw();
                }
            }
            _ => return false,
        }
        true
    }
}
