//! The window people share in their call.

use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW, LoadIconW,
    PostMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, GWLP_USERDATA, HWND_BOTTOM,
    SM_CXVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WINDOWPOS, WM_APP, WM_CLOSE, WM_WINDOWPOSCHANGING, WNDCLASSW, WS_EX_APPWINDOW,
    WS_POPUP,
};

use crate::gpu::Gpu;
use crate::region::Region;
use crate::text;

const CLASS: PCWSTR = w!("PickyZoneMirror");

const GAP: i32 = 100;

/// The id `build.rs` gives the icon.
pub const ICON_RESOURCE: PCWSTR = PCWSTR(1 as _);

/// What `owner` gets when the shared window is no longer of use. `WPARAM` is 1 if something failed.
pub const ENDED: u32 = WM_APP;

/// Lives on the thread that made it, which has to run its messages.
pub struct Mirror {
    window: HWND,
}

impl Mirror {
    /// With the size of `region`. `owner` gets `ENDED` if the user closes it.
    pub fn open(owner: HWND, region: Region) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            // The second time it fails because the class is there, and creating the window tells any other problem.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                lpszClassName: CLASS,
                // For the taskbar and the pickers of call apps. The examples are built without it.
                hIcon: LoadIconW(Some(instance), ICON_RESOURCE).unwrap_or_default(),
                ..Default::default()
            });
            // Call apps only list windows that look like those of an app: visible and with a title.
            let window = CreateWindowExW(
                WS_EX_APPWINDOW,
                CLASS,
                &HSTRING::from(text::strings().shared_window),
                WS_POPUP,
                0,
                0,
                0,
                0,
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
            SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize);
            mirror.fit(region)?;
            Ok(mirror)
        }
    }

    pub fn window(&self) -> HWND {
        self.window
    }

    /// Right of every monitor: call apps capture it there, and it never shows up in the shared region.
    pub fn fit(&self, region: Region) -> Result<()> {
        unsafe {
            let desktop_right =
                GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN);
            SetWindowPos(
                self.window,
                Some(HWND_BOTTOM),
                desktop_right + GAP,
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                region.width,
                region.height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            )
        }
    }
}

pub fn notify_end(owner: HWND, failed: bool) {
    if let Err(error) =
        unsafe { PostMessageW(Some(owner), ENDED, WPARAM(failed.into()), LPARAM(0)) }
    {
        eprintln!("could not tell that the sharing ended: {error}");
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        if let Err(error) = unsafe { DestroyWindow(self.window) } {
            eprintln!("could not close the shared window: {error}");
        }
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
        // Its owner closes it, once nothing is being copied to it.
        WM_CLOSE => {
            let owner = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) };
            notify_end(HWND(owner as _), false);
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
    pub fn new(gpu: &Gpu, window: HWND, size: Region) -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory2 = gpu
                .device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(
                &gpu.device,
                window,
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
            // Alt + Enter would put it full screen, over the shared region.
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER)?;
            Ok(Self {
                buffer: chain.GetBuffer(0)?,
                chain,
            })
        }
    }

    pub fn buffer(&self) -> &ID3D11Texture2D {
        &self.buffer
    }

    /// Without waiting for the monitor: whoever draws sets the pace.
    pub fn show(&self) -> Result<()> {
        unsafe { self.chain.Present(0, DXGI_PRESENT(0)) }.ok()
    }
}
