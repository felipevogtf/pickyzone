//! The graphics device. Capture, crop and window share one, so the picture never goes through the CPU.

use windows::core::{Interface, Result};
use windows::Win32::Foundation::{E_POINTER, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_MODE_ROTATION, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1, DXGI_ERROR_NOT_FOUND,
};
use windows::Win32::Graphics::Gdi::HMONITOR;

use crate::region::Region;

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// The monitor, as the graphics card sees it.
    pub output: IDXGIOutput1,
}

impl Gpu {
    /// On the card that draws `monitor`: another one could not capture it without copies between them.
    pub fn for_monitor(monitor: HMONITOR) -> Result<Self> {
        let (adapter, output) = find_output(monitor)?;
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        Ok(Self {
            device: device.ok_or(E_POINTER)?,
            context: context.ok_or(E_POINTER)?,
            output,
        })
    }

    pub fn texture(&self, description: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(description, None, Some(&mut texture))?
        };
        Ok(texture.ok_or(E_POINTER)?)
    }

    /// Frees now what was dropped, instead of when there is something else to draw.
    pub fn flush(&self) {
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }

    /// Copies `region` of `from` to the corner of `to`.
    pub fn crop(&self, from: &ID3D11Texture2D, region: Region, to: &ID3D11Texture2D) {
        let area = D3D11_BOX {
            left: region.x as u32,
            top: region.y as u32,
            front: 0,
            right: region.right() as u32,
            bottom: region.bottom() as u32,
            back: 1,
        };
        unsafe {
            self.context
                .CopySubresourceRegion(to, 0, 0, 0, 0, from, 0, Some(&area));
        }
    }
}

/// Whether it can be captured: a turned monitor cannot.
pub fn can_capture(monitor: HMONITOR) -> Result<bool> {
    let (_, output) = find_output(monitor)?;
    Ok(!is_rotated(unsafe { output.GetDesc()? }.Rotation))
}

pub fn is_rotated(rotation: DXGI_MODE_ROTATION) -> bool {
    ![DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_MODE_ROTATION_IDENTITY].contains(&rotation)
}

fn find_output(monitor: HMONITOR) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    let adapters = (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok());
    for adapter in adapters {
        let outputs = (0..).map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok());
        for output in outputs {
            if unsafe { output.GetDesc()? }.Monitor == monitor {
                return Ok((adapter, output.cast()?));
            }
        }
    }
    Err(DXGI_ERROR_NOT_FOUND.into())
}
