//! What is remembered between runs, in the registry. Whatever is missing or makes no sense means the default.

use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_BINARY, REG_DWORD,
    REG_ROUTINE_FLAGS, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyNameTextW, GetKeyboardLayout, MapVirtualKeyExW, MapVirtualKeyW, RegisterHotKey,
    ToUnicodeEx, HOT_KEY_MODIFIERS, MAPVK_VK_TO_VSC, MAPVK_VK_TO_VSC_EX, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_BROWSER_BACK, VK_CONTROL,
    VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END, VK_F1, VK_F24, VK_F4, VK_HOME, VK_INSERT,
    VK_LAUNCH_APP2, VK_LCONTROL, VK_LEFT, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK,
    VK_PAUSE, VK_PRIOR, VK_RIGHT, VK_RMENU, VK_RWIN, VK_SHIFT, VK_SNAPSHOT, VK_UP,
};

use crate::instance_name;
use crate::region::Region;

const KEY: &str = "Software\\PickyZone";
const ZONE_SHORTCUT: &str = "ZoneShortcut";
const PAUSE_SHORTCUT: &str = "PauseShortcut";
const LANGUAGE: &str = "Language";
const LAST_REGION: &str = "LastRegion";
const HINT_SHOWN: &str = "HintShown";
const WELCOME_SHOWN: &str = "WelcomeShown";

/// The region and then the bounds of its monitor, as little-endian `i32`.
const REGION_BYTES: usize = 32;

/// A global shortcut that is safe to register: see `new`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    modifiers: HOT_KEY_MODIFIERS,
    key: VIRTUAL_KEY,
}

impl Shortcut {
    pub const ZONE_DEFAULT: Shortcut = Shortcut::win_shift(b'Z');
    pub const PAUSE_DEFAULT: Shortcut = Shortcut::win_shift(b'X');

    const fn win_shift(key: u8) -> Self {
        Self {
            modifiers: HOT_KEY_MODIFIERS(MOD_WIN.0 | MOD_SHIFT.0),
            key: VIRTUAL_KEY(key as u16),
        }
    }

    /// `None` without Ctrl, Alt or Win (Shift alone would swallow typing), with other bits in `modifiers`, or
    /// with a `key` that is a modifier, a mouse button or not a key.
    pub fn new(modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) -> Option<Self> {
        let strong = MOD_CONTROL.0 | MOD_ALT.0 | MOD_WIN.0;
        let known = strong | MOD_SHIFT.0;
        let is_modifier = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].contains(&key)
            || (VK_LSHIFT.0..=VK_RMENU.0).contains(&key.0);
        let valid = modifiers.0 & !known == 0
            && modifiers.0 & strong != 0
            && (VK_BACK.0..=0xFE).contains(&key.0)
            && !is_modifier;
        valid.then_some(Self { modifiers, key })
    }

    pub fn modifiers(self) -> HOT_KEY_MODIFIERS {
        self.modifiers
    }

    pub fn key(self) -> VIRTUAL_KEY {
        self.key
    }

    /// Fails if another app, or another window of this one, has it.
    pub fn register(self, window: HWND, id: i32) -> Result<()> {
        let modifiers = self.modifiers | MOD_NOREPEAT;
        unsafe { RegisterHotKey(Some(window), id, modifiers, self.key.0.into()) }
    }

    /// Whether taking it from every app would get in the way: copying, closing a window or writing a letter.
    pub fn is_everyday(self) -> bool {
        let function = (VK_F1.0..=VK_F24.0).contains(&self.key.0);
        let one = self.modifiers == MOD_CONTROL || self.modifiers == MOD_ALT;
        one && (!function || self.key == VK_F4) || self.writes()
    }

    /// AltGr is Ctrl and Alt for Windows: in many layouts it writes characters such as `@` or `ñ`.
    fn writes(self) -> bool {
        const KEEP_KEYBOARD_STATE: u32 = 4;
        const DOWN: u8 = 0x80;
        if self.modifiers.0 & !MOD_SHIFT.0 != MOD_CONTROL.0 | MOD_ALT.0 {
            return false;
        }
        let mut state = [0; 256];
        for key in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
            state[usize::from(key.0)] = DOWN;
        }
        if self.modifiers.0 & MOD_SHIFT.0 != 0 {
            state[usize::from(VK_SHIFT.0)] = DOWN;
        }
        let mut written = [0; 8];
        let count = unsafe {
            let layout = GetKeyboardLayout(0);
            let key = u32::from(self.key.0);
            let scan = MapVirtualKeyExW(key, MAPVK_VK_TO_VSC, Some(layout));
            ToUnicodeEx(
                key,
                scan,
                &state,
                &mut written,
                KEEP_KEYBOARD_STATE,
                Some(layout),
            )
        };
        // Negative for an accent that waits for its letter.
        count < 0 || count > 0 && written[0] >= u16::from(b' ')
    }

    /// As it is shown, such as "Win+Shift+Z".
    pub fn name(self) -> String {
        let mut name: String = [
            (MOD_WIN, "Win+"),
            (MOD_CONTROL, "Ctrl+"),
            (MOD_ALT, "Alt+"),
            (MOD_SHIFT, "Shift+"),
        ]
        .into_iter()
        .filter(|(modifier, _)| self.modifiers.0 & modifier.0 != 0)
        .map(|(_, text)| text)
        .collect();
        name.push_str(&key_name(self.key));
        name
    }

    /// The modifiers in the high word, the key in the low one.
    fn to_number(self) -> u32 {
        self.modifiers.0 << 16 | u32::from(self.key.0)
    }

    fn from_number(number: u32) -> Option<Self> {
        Self::new(HOT_KEY_MODIFIERS(number >> 16), VIRTUAL_KEY(number as u16))
    }
}

/// As the keyboard layout calls it.
fn key_name(key: VIRTUAL_KEY) -> String {
    let mapped = unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC_EX) };
    // Windows answers for these with the scan code of the number pad, or of another key.
    let (scan, extended) = match key {
        // The browser and media keys have no name, and their scan codes are those of letters.
        _ if (VK_BROWSER_BACK.0..=VK_LAUNCH_APP2.0).contains(&key.0) => (0, false),
        VK_PAUSE => (0x45, false),
        VK_SNAPSHOT => (0x37, true),
        VK_PRIOR | VK_NEXT | VK_END | VK_HOME | VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN
        | VK_INSERT | VK_DELETE | VK_DIVIDE | VK_NUMLOCK | VK_APPS => (mapped & 0xff, true),
        _ => (mapped & 0xff, mapped >> 8 == 0xe0),
    };
    let mut name = [0; 64];
    let length = if scan == 0 {
        0
    } else {
        let lparam = (scan << 16 | u32::from(extended) << 24) as i32;
        unsafe { GetKeyNameTextW(lparam, &mut name) }
    };
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
    match u8::try_from(key.0) {
        _ if name.chars().count() == 1 => name.to_uppercase(),
        // Windows shouts them: "SPACE".
        _ if !name.is_empty() && name.chars().all(|letter| letter.is_ascii_uppercase()) => {
            name[..1].to_string() + &name[1..].to_lowercase()
        }
        _ if !name.is_empty() => name,
        // Windows has no name for the ones past F12.
        _ if (VK_F1.0..=VK_F24.0).contains(&key.0) => format!("F{}", key.0 - VK_F1.0 + 1),
        Ok(letter) if letter.is_ascii_alphanumeric() => char::from(letter).to_string(),
        _ => format!("0x{:02X}", key.0),
    }
}

/// The one that opens the selector.
pub fn zone_shortcut() -> Shortcut {
    stored_zone(number(ZONE_SHORTCUT))
}

/// The one that pauses, never the same as `zone_shortcut`.
pub fn pause_shortcut() -> Shortcut {
    stored_pause(number(PAUSE_SHORTCUT), zone_shortcut())
}

pub fn set_zone_shortcut(shortcut: Shortcut) {
    set_number(ZONE_SHORTCUT, shortcut.to_number());
}

pub fn set_pause_shortcut(shortcut: Shortcut) {
    set_number(PAUSE_SHORTCUT, shortcut.to_number());
}

fn stored_zone(number: Option<u32>) -> Shortcut {
    number
        .and_then(Shortcut::from_number)
        .unwrap_or(Shortcut::ZONE_DEFAULT)
}

fn stored_pause(number: Option<u32>, zone: Shortcut) -> Shortcut {
    [
        number.and_then(Shortcut::from_number),
        Some(Shortcut::PAUSE_DEFAULT),
    ]
    .into_iter()
    .flatten()
    .find(|&pause| pause != zone)
    // The zone has the default of the pause, so the other one is free.
    .unwrap_or(Shortcut::ZONE_DEFAULT)
}

/// What the program speaks. `Automatic` is the language of Windows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Automatic,
    Spanish,
    English,
}

impl Language {
    fn from_number(number: u32) -> Self {
        match number {
            1 => Language::Spanish,
            2 => Language::English,
            _ => Language::Automatic,
        }
    }
}

pub fn language() -> Language {
    Language::from_number(number(LANGUAGE).unwrap_or_default())
}

pub fn set_language(language: Language) {
    set_number(LANGUAGE, language as u32);
}

/// The last region chosen, if it was on a monitor with exactly these bounds.
pub fn last_region(monitor: Region) -> Option<Region> {
    let mut data = [0u8; REGION_BYTES];
    let size = read(&key(), LAST_REGION, RRF_RT_REG_BINARY, &mut data)?;
    decode_region(&data[..size], monitor)
}

pub fn set_last_region(region: Region, monitor: Region) {
    let data = encode_region(region, monitor);
    log(write(&key(), LAST_REGION, REG_BINARY, &data));
}

pub fn hint_shown() -> bool {
    number(HINT_SHOWN).is_some_and(|shown| shown != 0)
}

pub fn set_hint_shown() {
    set_number(HINT_SHOWN, 1);
}

pub fn welcome_shown() -> bool {
    number(WELCOME_SHOWN).is_some_and(|shown| shown != 0)
}

pub fn set_welcome_shown() {
    set_number(WELCOME_SHOWN, 1);
}

fn encode_region(region: Region, monitor: Region) -> [u8; REGION_BYTES] {
    let numbers = [region, monitor]
        .map(|area| [area.x, area.y, area.width, area.height])
        .concat();
    let mut data = [0; REGION_BYTES];
    for (bytes, number) in data.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
        *bytes = number.to_le_bytes();
    }
    data
}

/// `None` unless it is a region that could have been chosen on `monitor`.
fn decode_region(data: &[u8], monitor: Region) -> Option<Region> {
    if data.len() != REGION_BYTES {
        return None;
    }
    let mut numbers = data
        .as_chunks()
        .0
        .iter()
        .map(|&bytes| i32::from_le_bytes(bytes));
    let mut next = || {
        Some(Region {
            x: numbers.next()?,
            y: numbers.next()?,
            width: numbers.next()?,
            height: numbers.next()?,
        })
    };
    let (region, stored) = (next()?, next()?);
    // Wider numbers, because garbage may overflow.
    let fits = |start: i32, length: i32, from: i32, room: i32| {
        start >= from && i64::from(start) + i64::from(length) <= i64::from(from) + i64::from(room)
    };
    let valid = stored == monitor
        && region.is_shareable()
        && region.width % 2 == 0
        && region.height % 2 == 0
        && fits(region.x, region.width, monitor.x, monitor.width)
        && fits(region.y, region.height, monitor.y, monitor.height);
    valid.then_some(region)
}

fn key() -> HSTRING {
    instance_name(KEY)
}

fn number(name: &str) -> Option<u32> {
    let mut data = [0; 4];
    read(&key(), name, RRF_RT_REG_DWORD, &mut data)?;
    Some(u32::from_le_bytes(data))
}

fn set_number(name: &str, number: u32) {
    log(write(&key(), name, REG_DWORD, &number.to_le_bytes()));
}

fn log(written: Result<()>) {
    if let Err(error) = written {
        eprintln!("could not save a setting: {error}");
    }
}

/// How many bytes of `data` were read. `None` if it is missing, of another type or does not fit.
pub(crate) fn read(
    key: &HSTRING,
    name: &str,
    kind: REG_ROUTINE_FLAGS,
    data: &mut [u8],
) -> Option<usize> {
    let mut size = data.len() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            &HSTRING::from(name),
            kind,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    result.is_ok().then_some(size as usize)
}

/// Creates the key if needed.
pub(crate) fn write(key: &HSTRING, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    let name = HSTRING::from(name);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            PCWSTR(name.as_ptr()),
            kind.0,
            Some(data.as_ptr().cast()),
            data.len() as u32,
        )
    }
    .ok()
}

pub(crate) fn delete(key: &HSTRING, name: &str) -> Result<()> {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, &HSTRING::from(name)) }.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_F13;

    fn region(x: i32, y: i32, width: i32, height: i32) -> Region {
        Region {
            x,
            y,
            width,
            height,
        }
    }

    const MONITOR: Region = Region {
        x: -1920,
        y: 200,
        width: 1920,
        height: 1080,
    };

    fn stored(area: Region) -> Option<Region> {
        decode_region(&encode_region(area, MONITOR), MONITOR)
    }

    #[test]
    fn reads_back_the_region_it_saved() {
        for area in [MONITOR, region(-1000, 300, 160, 90)] {
            assert_eq!(stored(area), Some(area), "{area:?}");
        }
    }

    #[test]
    fn rejects_regions_that_could_not_have_been_chosen() {
        for area in [
            region(-1921, 200, 640, 360),
            region(-1920, 199, 640, 360),
            region(-600, 200, 640, 360),
            region(-1920, 1000, 640, 360),
            region(-1920, 200, 1922, 1080),
            region(-1920, 200, 641, 360),
            region(-1920, 200, 640, 361),
            region(-1920, 200, 158, 90),
            region(-1920, 200, 160, 88),
            region(-1920, 200, -640, -360),
            region(i32::MAX, i32::MAX, i32::MAX - 1, i32::MAX - 1),
        ] {
            assert_eq!(stored(area), None, "{area:?}");
        }
    }

    #[test]
    fn forgets_the_region_of_a_monitor_with_other_bounds() {
        let data = encode_region(region(-1920, 200, 640, 360), MONITOR);
        let moved = region(0, 0, 1920, 1080);
        assert_eq!(decode_region(&data, moved), None);
    }

    #[test]
    fn ignores_garbage_and_wrong_lengths() {
        let data = encode_region(MONITOR, MONITOR);
        assert_eq!(decode_region(&data[..31], MONITOR), None);
        assert_eq!(decode_region(&[], MONITOR), None);
        assert_eq!(decode_region(&[0xab; 40], MONITOR), None);
        assert_eq!(decode_region(&[0xff; REGION_BYTES], MONITOR), None);
    }

    fn shortcut(modifiers: u32, key: u16) -> Option<Shortcut> {
        Shortcut::new(HOT_KEY_MODIFIERS(modifiers), VIRTUAL_KEY(key))
    }

    #[test]
    fn reads_back_the_shortcut_it_saved() {
        for stored in [
            Shortcut::ZONE_DEFAULT,
            Shortcut::PAUSE_DEFAULT,
            Shortcut::new(MOD_CONTROL | MOD_ALT, VK_LEFT).expect("valid"),
        ] {
            assert_eq!(Shortcut::from_number(stored.to_number()), Some(stored));
        }
        assert_eq!(Shortcut::ZONE_DEFAULT.to_number(), 0x000C_005A);
    }

    #[test]
    fn rejects_shortcuts_that_are_not_safe_to_register() {
        let z = u16::from(b'Z');
        for (modifiers, key) in [
            (0, z),
            (MOD_SHIFT.0, z),
            (MOD_WIN.0 | 0x4000, z),
            (MOD_WIN.0, 0),
            (MOD_WIN.0, 1),
            (MOD_WIN.0, 0xFF),
            (MOD_WIN.0, 0x15A),
            (MOD_WIN.0, VK_SHIFT.0),
            (MOD_WIN.0, VK_CONTROL.0),
            (MOD_WIN.0, VK_MENU.0),
            (MOD_WIN.0, VK_LWIN.0),
            (MOD_WIN.0, VK_RWIN.0),
            (MOD_WIN.0, VK_LSHIFT.0),
            (MOD_WIN.0, VK_RMENU.0),
        ] {
            assert_eq!(shortcut(modifiers, key), None, "{modifiers:#x} {key:#x}");
        }
        for modifiers in [MOD_CONTROL.0, MOD_ALT.0, MOD_WIN.0] {
            assert!(shortcut(modifiers, z).is_some(), "{modifiers:#x}");
        }
    }

    #[test]
    fn everyday_combinations_are_told_apart() {
        let f = |number: u16| VK_F1.0 + number - 1;
        let (c, z) = (u16::from(b'C'), u16::from(b'Z'));
        let (win_shift, ctrl_shift) = (MOD_WIN.0 | MOD_SHIFT.0, MOD_CONTROL.0 | MOD_SHIFT.0);
        for (modifiers, key, everyday) in [
            (MOD_CONTROL.0, c, true),
            (MOD_ALT.0, c, true),
            (MOD_ALT.0, f(4), true),
            (MOD_CONTROL.0, f(9), false),
            (MOD_ALT.0, f(9), false),
            (win_shift, z, false),
            (ctrl_shift, z, false),
        ] {
            let shortcut = shortcut(modifiers, key).expect("valid");
            assert_eq!(shortcut.is_everyday(), everyday, "{}", shortcut.name());
        }
    }

    #[test]
    fn names_the_modifiers_in_order_and_then_the_key() {
        assert_eq!(Shortcut::ZONE_DEFAULT.name(), "Win+Shift+Z");
        let all = shortcut(0xF, u16::from(b'Q')).expect("valid");
        assert_eq!(all.name(), "Win+Ctrl+Alt+Shift+Q");
        let function = shortcut(MOD_ALT.0, VK_F13.0).expect("valid");
        assert_eq!(function.name(), "Alt+F13");
    }

    #[test]
    fn garbage_means_the_default_and_the_two_shortcuts_differ() {
        let (zone, pause) = (Shortcut::ZONE_DEFAULT, Shortcut::PAUSE_DEFAULT);
        let other = shortcut(MOD_ALT.0, u16::from(b'P')).expect("valid");
        for garbage in [None, Some(0), Some(u32::MAX)] {
            assert_eq!(stored_zone(garbage), zone);
            assert_eq!(stored_pause(garbage, zone), pause);
        }
        assert_eq!(stored_pause(Some(other.to_number()), zone), other);
        assert_eq!(stored_pause(Some(other.to_number()), other), pause);
        assert_eq!(stored_pause(Some(pause.to_number()), pause), zone);
        assert_eq!(stored_pause(None, pause), zone);
    }

    #[test]
    fn falls_back_to_automatic_for_an_unknown_language() {
        for language in [Language::Automatic, Language::Spanish, Language::English] {
            assert_eq!(Language::from_number(language as u32), language);
        }
        assert_eq!(Language::from_number(3), Language::Automatic);
        assert_eq!(Language::from_number(u32::MAX), Language::Automatic);
    }
}
