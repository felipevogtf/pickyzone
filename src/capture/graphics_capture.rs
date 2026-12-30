//! `Windows.Graphics.Capture`. Draws the cursor by itself, but Windows may add a yellow border.

use std::time::Duration;

use windows::core::{factory, Interface, Owned, Result};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
    GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
use windows::Win32::Foundation::{HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use super::Source;
use crate::gpu::Gpu;
use crate::region::Region;
use crate::share::FRAME_INTERVAL;

pub struct GraphicsCapture {
    gpu: Gpu,
    region: Region,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    arrived: Owned<HANDLE>,
}

impl GraphicsCapture {
    /// `region` is measured from the corner of the monitor.
    pub fn of_monitor(gpu: Gpu, monitor: HMONITOR, region: Region) -> Result<Self> {
        let items = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        Self::start(gpu, unsafe { items.CreateForMonitor(monitor)? }, region)
    }

    /// `region` is measured from the corner of the window.
    pub fn of_window(gpu: Gpu, window: HWND, region: Region) -> Result<Self> {
        let items = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        Self::start(gpu, unsafe { items.CreateForWindow(window)? }, region)
    }

    fn start(gpu: Gpu, item: GraphicsCaptureItem, region: Region) -> Result<Self> {
        let device: IDirect3DDevice = unsafe {
            CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?
        };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            item.Size()?,
        )?;
        let arrived = unsafe { Owned::new(CreateEventW(None, false, false, None)?) };
        // A handle is a pointer, which Rust does not send to other threads.
        let signal = arrived.0 as isize;
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| unsafe {
            SetEvent(HANDLE(signal as _))
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        if let Err(error) = hide_border(&session) {
            eprintln!("the yellow border stays: {error}");
        }
        // Only from Windows 11 24H2. Before it, frames that come too soon are dropped in `copy_next`.
        if let Err(error) = session.SetMinUpdateInterval(FRAME_INTERVAL.into()) {
            eprintln!("Windows does not limit the frame rate: {error}");
        }
        session.StartCapture()?;
        Ok(Self {
            gpu,
            region,
            pool,
            session,
            arrived,
        })
    }
}

fn hide_border(session: &GraphicsCaptureSession) -> Result<()> {
    let access =
        GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)?.join()?;
    if access != AppCapabilityAccessStatus::Allowed {
        eprintln!("Windows did not allow capturing without a border: {access:?}");
    }
    session.SetIsBorderRequired(false)
}

impl Source for GraphicsCapture {
    fn copy_next(&mut self, target: &ID3D11Texture2D, timeout: Duration) -> Result<bool> {
        let wait = unsafe { WaitForSingleObject(*self.arrived, timeout.as_millis() as u32) };
        if wait != WAIT_OBJECT_0 {
            return Ok(false);
        }
        // Only the last one matters. An empty pool comes back as an error.
        let Some(frame) = std::iter::from_fn(|| self.pool.TryGetNextFrame().ok()).last() else {
            return Ok(false);
        };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let picture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        self.gpu.crop(&picture, self.region, target);
        frame.Close()?;
        Ok(true)
    }
}

impl Drop for GraphicsCapture {
    /// The pool goes first, so no frame can signal the event once its handle is closed.
    fn drop(&mut self) {
        for closed in [self.pool.Close(), self.session.Close()] {
            if let Err(error) = closed {
                eprintln!("could not stop the capture: {error}");
            }
        }
    }
}
