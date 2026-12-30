//! Hidden windows that receive the messages of a process.

use std::cell::RefCell;

use windows::core::{Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowLongPtrW,
    RegisterClassW, SetWindowLongPtrW, GWLP_USERDATA, MSG, WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
};

pub trait Handler {
    /// False to let Windows do what it does with that message.
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool;
}

/// Opens a hidden window of `class` and gives its messages to what `start` makes, until `PostQuitMessage`.
pub fn run<H: Handler>(class: PCWSTR, start: impl FnOnce(HWND) -> Result<H>) -> Result<()> {
    let window = open::<H>(class)?;
    let handler = RefCell::new(start(window)?);
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, &raw const handler as isize) };
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&message) };
    }
    // The handler is about to go away, and the window may still get messages.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
    Ok(())
}

/// Not a message-only window: those are not told when the monitors change.
fn open<H: Handler>(class: PCWSTR) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message::<H>),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            class,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

extern "system" fn on_message<H: Handler>(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handler = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const RefCell<H>;
    // It is taken when a message arrives in the middle of another one.
    let handled = unsafe { handler.as_ref() }
        .and_then(|handler| handler.try_borrow_mut().ok())
        .is_some_and(|mut handler| handler.handle(message, wparam, lparam));
    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
}
