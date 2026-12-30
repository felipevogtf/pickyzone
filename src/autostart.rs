//! Starting with Windows, through the `Run` key of the user.

use std::env;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::HSTRING;
use windows::Win32::System::Registry::{REG_SZ, RRF_RT_REG_SZ};

use crate::{instance_name, settings};

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "ShareZone";

/// Longer than any path Windows runs from that key.
const LONGEST_COMMAND: usize = 4096;

/// True only if Windows starts this very program.
pub fn is_enabled() -> bool {
    let mut data = [0; LONGEST_COMMAND];
    let name = instance_name(VALUE).to_string_lossy();
    let Some(size) = settings::read(&HSTRING::from(KEY), &name, RRF_RT_REG_SZ, &mut data) else {
        return false;
    };
    env::current_exe().is_ok_and(|exe| starts(&data[..size], &exe))
}

pub fn set(enabled: bool) -> io::Result<()> {
    let key = HSTRING::from(KEY);
    let name = instance_name(VALUE).to_string_lossy();
    if enabled {
        settings::write(&key, &name, REG_SZ, &command(&env::current_exe()?))?;
    } else {
        settings::delete(&key, &name)?;
    }
    Ok(())
}

/// The quoted path, as UTF-16 ending in zero.
fn command(exe: &Path) -> Vec<u8> {
    let quote = u16::from(b'"');
    [quote]
        .into_iter()
        .chain(exe.as_os_str().encode_wide())
        .chain([quote, 0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Whether the command in `data` runs `exe`. Windows does not tell capital letters apart in paths.
fn starts(data: &[u8], exe: &Path) -> bool {
    let text = |data: &[u8]| {
        let units: Vec<u16> = data
            .as_chunks()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        String::from_utf16_lossy(&units).to_lowercase()
    };
    text(data) == text(&command(exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_its_own_path() {
        let exe = Path::new(r"C:\Apps\Share Zone\sharezone.exe");
        let saved = command(exe);
        assert!(starts(&saved, exe));
        assert!(starts(
            &saved,
            Path::new(r"c:\apps\share zone\SHAREZONE.EXE")
        ));
        assert!(!starts(&saved, Path::new(r"C:\Other\sharezone.exe")));
        assert!(!starts(&[], exe));
    }
}
