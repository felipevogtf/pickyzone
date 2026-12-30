//! What is remembered between runs, in the registry. Whatever is missing or makes no sense means the default.

use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_BINARY, REG_DWORD,
    REG_ROUTINE_FLAGS, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};

use crate::instance_name;
use crate::region::Region;

const KEY: &str = "Software\\PickyZone";
const SHORTCUT: &str = "Shortcut";
const LAST_REGION: &str = "LastRegion";
const HINT_SHOWN: &str = "HintShown";
const WELCOME_SHOWN: &str = "WelcomeShown";

/// The region and then the bounds of its monitor, as little-endian `i32`.
const REGION_BYTES: usize = 32;

/// The modifiers of both shortcuts: Z chooses the zone, X pauses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shortcut {
    #[default]
    WinShift,
    CtrlAlt,
    AltShift,
}

impl Shortcut {
    pub const ALL: [Shortcut; 3] = [Shortcut::WinShift, Shortcut::CtrlAlt, Shortcut::AltShift];

    pub fn modifiers(self) -> HOT_KEY_MODIFIERS {
        match self {
            Shortcut::WinShift => MOD_WIN | MOD_SHIFT,
            Shortcut::CtrlAlt => MOD_CONTROL | MOD_ALT,
            Shortcut::AltShift => MOD_ALT | MOD_SHIFT,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Shortcut::WinShift => "Win+Shift",
            Shortcut::CtrlAlt => "Ctrl+Alt",
            Shortcut::AltShift => "Alt+Shift",
        }
    }

    pub fn zone_keys(self) -> String {
        format!("{}+Z", self.name())
    }

    pub fn pause_keys(self) -> String {
        format!("{}+X", self.name())
    }

    fn from_number(number: u32) -> Self {
        Self::ALL.get(number as usize).copied().unwrap_or_default()
    }
}

pub fn shortcut() -> Shortcut {
    Shortcut::from_number(number(SHORTCUT).unwrap_or_default())
}

pub fn set_shortcut(shortcut: Shortcut) {
    set_number(SHORTCUT, shortcut as u32);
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

    #[test]
    fn falls_back_to_win_shift_for_an_unknown_shortcut() {
        for shortcut in Shortcut::ALL {
            assert_eq!(Shortcut::from_number(shortcut as u32), shortcut);
        }
        assert_eq!(Shortcut::from_number(3), Shortcut::WinShift);
        assert_eq!(Shortcut::from_number(u32::MAX), Shortcut::WinShift);
    }
}
