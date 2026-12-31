//! Windows that give their messages to a handler, and what they all need.

use std::cell::RefCell;

use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowW, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId, LoadCursorW,
    PostMessageW, RegisterClassW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
    GWLP_USERDATA, IDC_ARROW, MSG, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    WDA_EXCLUDEFROMCAPTURE, WINDOW_EX_STYLE, WM_CLOSE, WM_DISPLAYCHANGE, WNDCLASSW, WS_POPUP,
};

use crate::instance_name;
use crate::region::Region;

pub trait Handler {
    /// False to let Windows do what it does with that message.
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool;

    /// Asked after each message, and run with the handler free: for what runs its own message loop, such as a
    /// menu, without losing what arrives meanwhile.
    fn deferred(&mut self) -> Option<Deferred<Self>> {
        None
    }
}

pub type Deferred<H> = fn(&RefCell<H>, HWND);

/// A window and its handler, closed when dropped. Never drop it from inside its own handler.
pub struct Window<H: Handler> {
    // Fields drop in this order: the window stops using the handler before it goes away.
    handle: Handle,
    handler: Box<RefCell<H>>,
}

impl<H: Handler> Window<H> {
    /// Hidden, without a frame, at `bounds`. Each handler type needs a class of its own.
    pub fn open(
        class: PCWSTR,
        style: WINDOW_EX_STYLE,
        bounds: Region,
        start: impl FnOnce(HWND) -> Result<H>,
    ) -> Result<Self> {
        let handle = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            // The second time it fails because the class is there, and creating the window tells any other problem.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message::<H>),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class,
                ..Default::default()
            });
            Handle(CreateWindowExW(
                style,
                class,
                // Without a title, or call apps would offer it among the windows to share.
                None,
                WS_POPUP,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                None,
                None,
                Some(instance),
                None,
            )?)
        };
        let handler = Box::new(RefCell::new(start(handle.0)?));
        unsafe { SetWindowLongPtrW(handle.0, GWLP_USERDATA, &raw const *handler as isize) };
        Ok(Self { handle, handler })
    }

    pub fn handle(&self) -> HWND {
        self.handle.0
    }

    pub fn handler(&self) -> &RefCell<H> {
        &self.handler
    }
}

struct Handle(HWND);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            // The handler is about to go away, and the window may still get messages.
            SetWindowLongPtrW(self.0, GWLP_USERDATA, 0);
            if let Err(error) = DestroyWindow(self.0) {
                eprintln!("could not close a window: {error}");
            }
        }
    }
}

/// Opens a hidden window of `class` and gives its messages to what `start` makes, until `PostQuitMessage`.
/// Not a message-only window: those are not told when the monitors change.
pub fn run<H: Handler>(class: PCWSTR, start: impl FnOnce(HWND) -> Result<H>) -> Result<()> {
    let nowhere = Region {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };
    let _window = Window::open(class, WINDOW_EX_STYLE::default(), nowhere, start)?;
    pump();
    Ok(())
}

/// Gives the windows of this thread their messages, until `PostQuitMessage`.
pub fn pump() {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&message) };
    }
}

/// Keeps its size, its place among the others and the keyboard where it was.
pub fn move_to(window: HWND, at: Region) {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    if let Err(error) = unsafe { SetWindowPos(window, None, at.x, at.y, 0, 0, flags) } {
        eprintln!("could not move a window: {error}");
    }
}

/// Tells `owner` something about the window `from`, without waiting for it to listen.
pub fn notify(owner: HWND, message: u32, from: HWND) {
    let from = LPARAM(from.0 as isize);
    if let Err(error) = unsafe { PostMessageW(Some(owner), message, WPARAM(0), from) } {
        eprintln!("could not send a message: {error}");
    }
}

/// The window of another process of this program.
pub fn find(class: &str) -> Option<HWND> {
    unsafe { FindWindowW(&instance_name(class), None) }.ok()
}

/// Posts `message` to the window of another process of this program, letting it take the keyboard. False if
/// there is none.
pub fn post_to(class: &str, message: u32) -> bool {
    let Some(window) = find(class) else {
        return false;
    };
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        // Fails when this process may not take the keyboard either.
        let _ = AllowSetForegroundWindow(process);
        PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)).is_ok()
    }
}

/// Only who shares sees `window`: it is left out of every capture of the screen.
pub fn exclude_from_capture(window: HWND) -> Result<()> {
    // So that screenshots can check how it looks.
    #[cfg(debug_assertions)]
    if std::env::var_os("PICKYZONE_VISIBLE").is_some_and(|value| value == "1") {
        return Ok(());
    }
    unsafe { SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE) }
}

extern "system" fn on_message<H: Handler>(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handler = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const RefCell<H>;
    // It is taken when a message arrives in the middle of another one.
    let handled = match unsafe { handler.as_ref() }.map(|cell| (cell, cell.try_borrow_mut())) {
        Some((cell, Ok(mut handler))) => {
            let handled = handler.handle(message, wparam, lparam);
            let deferred = handler.deferred();
            drop(handler);
            if let Some(run) = deferred {
                run(cell, window);
            }
            handled
        }
        // These are not sent again, so they wait for their turn.
        Some((_, Err(_))) if matches!(message, WM_CLOSE | WM_DISPLAYCHANGE) => unsafe {
            PostMessageW(Some(window), message, wparam, lparam).is_ok()
        },
        _ => false,
    };
    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
}
