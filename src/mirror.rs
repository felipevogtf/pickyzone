//! The window people share in their call.

use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, PostQuitMessage, RegisterClassW, SetWindowPos,
    HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, WINDOWPOS, WM_DESTROY,
    WM_WINDOWPOSCHANGING, WNDCLASSW, WS_EX_APPWINDOW, WS_POPUP,
};

use crate::gpu::Gpu;
use crate::region::Region;

pub const TITLE: PCWSTR = w!("Zona compartida");
const CLASS: PCWSTR = w!("ShareZoneMirror");

/// Lives on the thread that made it, which has to run its messages.
pub struct Mirror {
    window: HWND,
}

impl Mirror {
    /// `at` is where the window goes and its size, which has to be that of the shared region.
    pub fn open(at: Region) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            // The second time it fails because the class is there, and creating the window tells any other problem.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            });
            // Call apps only list windows that look like those of an app: visible and with a title.
            let window = CreateWindowExW(
                WS_EX_APPWINDOW,
                CLASS,
                TITLE,
                WS_POPUP,
                at.x,
                at.y,
                at.width,
                at.height,
                None,
                None,
                Some(instance),
                None,
            )?;
            let mirror = Self { window };
            let corners = DWMWCP_DONOTROUND;
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corners).cast(),
                size_of_val(&corners) as u32,
            )?;
            SetWindowPos(
                window,
                Some(HWND_BOTTOM),
                at.x,
                at.y,
                at.width,
                at.height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            )?;
            Ok(mirror)
        }
    }

    pub fn screen(&self, gpu: &Gpu, size: Region) -> Result<Screen> {
        unsafe {
            let factory: IDXGIFactory2 = gpu
                .device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(
                &gpu.device,
                self.window,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.width as u32,
                    Height: size.height as u32,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    ..Default::default()
                },
                None,
                None,
            )?;
            Ok(Screen {
                buffer: chain.GetBuffer(0)?,
                chain,
            })
        }
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        // It fails when the user closed it already.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Call apps bring the window they share to the front, where it would cover the shared region.
        WM_WINDOWPOSCHANGING => {
            let position = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            position.hwndInsertAfter = HWND_BOTTOM;
            position.flags &= !SWP_NOZORDER;
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// What the window shows. Unlike the window, it can go to another thread.
pub struct Screen {
    chain: IDXGISwapChain1,
    buffer: ID3D11Texture2D,
}

impl Screen {
    pub fn buffer(&self) -> &ID3D11Texture2D {
        &self.buffer
    }

    /// Without waiting for the monitor: whoever draws sets the pace.
    pub fn show(&self) -> Result<()> {
        unsafe { self.chain.Present(0, DXGI_PRESENT(0)) }.ok()
    }
}
