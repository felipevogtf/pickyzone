//! Where the picture of the screen comes from.

mod duplication;
mod graphics_capture;

use std::time::Duration;

use windows::core::Result;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

pub use duplication::Duplication;
pub use graphics_capture::GraphicsCapture;

pub trait Source {
    /// Waits up to `timeout` for a change and copies it to `target`. False if there was none.
    fn copy_next(&mut self, target: &ID3D11Texture2D, timeout: Duration) -> Result<bool>;
}
