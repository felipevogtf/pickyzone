//! Copies one part of the screen into an ordinary window that any call app can share.

pub mod app;
pub mod autostart;
pub mod canvas;
pub mod capture;
pub mod frame;
pub mod gpu;
pub mod mirror;
pub mod monitor;
pub mod panel;
pub mod pill;
pub mod region;
pub mod selector;
pub mod session;
pub mod settings;
pub mod sharing;
pub mod text;
pub mod theme;
pub mod tray;
pub mod window;

/// The name of something only one copy of the program may own. Debug builds append `PICKYZONE_INSTANCE` to it,
/// to run beside the installed copy.
pub fn instance_name(base: &str) -> windows::core::HSTRING {
    #[cfg(debug_assertions)]
    if let Ok(suffix) = std::env::var("PICKYZONE_INSTANCE") {
        return format!("{base}{suffix}").into();
    }
    base.into()
}
