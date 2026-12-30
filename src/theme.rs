//! The colors and the motion Windows is set to.

use windows::core::{w, Result, BOOL};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};
use windows::UI::ViewManagement::{UIColorType, UISettings};

pub type Color = D2D1_COLOR_F;

pub const WHITE: Color = rgb(0xff, 0xff, 0xff);
const WINDOWS_BLUE: Color = rgb(0x00, 0x78, 0xd4);
/// For a gray accent, from black to white, over a light card and over a dark one: always readable.
const DARK_GRAY: Color = rgb(0x46, 0x46, 0x46);
const LIGHT_GRAY: Color = rgb(0xce, 0xce, 0xce);
/// The border while paused.
pub const PAUSED: Color = rgb(0x9a, 0x9a, 0x9a);
pub const DANGER: Color = rgb(0xc4, 0x2b, 0x1c);
pub const DANGER_PRESSED: Color = rgb(0xa1, 0x22, 0x16);
/// Over the screen, around the zone being chosen.
pub const DIM: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.45,
};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Behind the cards of a window of its own.
    pub background: Color,
    /// What goes over `highlight`.
    pub on_highlight: Color,
    /// For what went wrong, over `card`.
    pub critical: Color,
    /// For what goes over the screen: never gray.
    pub accent: Color,
    /// The accent for what goes over `card`.
    pub highlight: Color,
    pub card: Color,
    pub hover: Color,
    pub pressed: Color,
    pub stroke: Color,
    pub text: Color,
    pub muted: Color,
    pub animations: bool,
}

impl Theme {
    pub fn current() -> Self {
        Self::new(!apps_use_light_theme())
    }

    /// With the accent of Windows, in light or dark.
    fn new(dark: bool) -> Self {
        let system = system_color(UIColorType::Accent).unwrap_or_else(|error| {
            eprintln!("could not read the accent color: {error}");
            WINDOWS_BLUE
        });
        // Over the screen a gray accent gets lost, and looks like the pause.
        let (accent, dark_accent, light_accent) = if is_gray(system) {
            (WINDOWS_BLUE, DARK_GRAY, LIGHT_GRAY)
        } else {
            let light = system_color(UIColorType::AccentLight2).unwrap_or(system);
            (system, system, light)
        };
        let animations = client_area_animations();
        if dark {
            Self {
                dark,
                background: rgb(0x20, 0x20, 0x20),
                on_highlight: rgb(0x00, 0x00, 0x00),
                critical: rgb(0xff, 0x99, 0xa4),
                accent,
                highlight: light_accent,
                card: rgb(0x2c, 0x2c, 0x2c),
                hover: rgb(0x3a, 0x3a, 0x3a),
                pressed: rgb(0x33, 0x33, 0x33),
                stroke: Color { a: 0.12, ..WHITE },
                text: WHITE,
                muted: rgb(0xc8, 0xc8, 0xc8),
                animations,
            }
        } else {
            Self {
                dark,
                background: rgb(0xee, 0xee, 0xee),
                on_highlight: WHITE,
                critical: DANGER,
                accent,
                highlight: dark_accent,
                card: rgb(0xf9, 0xf9, 0xf9),
                hover: rgb(0xec, 0xec, 0xec),
                pressed: rgb(0xe2, 0xe2, 0xe2),
                stroke: Color { a: 0.15, ..DIM },
                text: rgb(0x1b, 0x1b, 0x1b),
                muted: rgb(0x5d, 0x5d, 0x5d),
                animations,
            }
        }
    }
}

const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color {
        r: red as f32 / 255.0,
        g: green as f32 / 255.0,
        b: blue as f32 / 255.0,
        a: 1.0,
    }
}

fn is_gray(color: Color) -> bool {
    let channels = [color.r, color.g, color.b];
    let most = channels.into_iter().fold(0.0, f32::max);
    let least = channels.into_iter().fold(1.0, f32::min);
    most - least < 0.15
}

/// As GDI wants it.
pub fn colorref(color: Color) -> COLORREF {
    let byte = |channel: f32| (channel * 255.0).round() as u8;
    COLORREF(u32::from_le_bytes([
        byte(color.r),
        byte(color.g),
        byte(color.b),
        0,
    ]))
}

fn system_color(which: UIColorType) -> Result<Color> {
    let color = UISettings::new()?.GetColorValue(which)?;
    Ok(rgb(color.R, color.G, color.B))
}

/// Light when the setting cannot be read, as Windows does.
fn apps_use_light_theme() -> bool {
    let mut light = 1u32;
    let mut size = size_of_val(&light) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_err() || light != 0
}

fn client_area_animations() -> bool {
    let mut enabled = BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || enabled.as_bool()
}
