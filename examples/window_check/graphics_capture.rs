//! Captures a window with `Windows.Graphics.Capture`, as call apps do.

use std::thread;
use std::time::{Duration, Instant};

use sharezone::gpu::Gpu;
use sharezone::region::Region;
use windows::core::{factory, Interface, Result};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

/// Has to be dropped before the window closes: Windows sometimes hangs otherwise.
pub struct GraphicsCapture {
    gpu: Gpu,
    region: Region,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
}

impl GraphicsCapture {
    /// `region` is measured from the corner of the window.
    pub fn of_window(gpu: Gpu, window: HWND, region: Region) -> Result<Self> {
        let items = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { items.CreateForWindow(window)? };
        let device: IDirect3DDevice = unsafe {
            CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?
        };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            item.Size()?,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        session.StartCapture()?;
        Ok(Self {
            gpu,
            region,
            pool,
            session,
        })
    }

    /// Waits up to `timeout` for a change and copies it to `target`. False if there was none.
    pub fn copy_next(&mut self, target: &ID3D11Texture2D, timeout: Duration) -> Result<bool> {
        let start = Instant::now();
        // An empty pool comes back as an error.
        let frame = loop {
            match self.pool.TryGetNextFrame() {
                Ok(frame) => break frame,
                Err(_) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(1)),
                Err(_) => return Ok(false),
            }
        };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let picture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        self.gpu.crop(&picture, self.region, target);
        frame.Close()?;
        Ok(true)
    }
}

impl Drop for GraphicsCapture {
    fn drop(&mut self) {
        for closed in [self.session.Close(), self.pool.Close()] {
            if let Err(error) = closed {
                eprintln!("could not stop the capture: {error}");
            }
        }
    }
}
