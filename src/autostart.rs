//! Starting with Windows: a startup task for the copy from Microsoft Store, the `Run` key of the user for the others.

use std::env;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{h, Result, HSTRING};
use windows::ApplicationModel::Activation::ActivationKind;
use windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Registry::{REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};

use crate::{instance_name, settings};

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Where Task Manager and Settings turn off what is in `KEY`. Not documented: the first byte is odd when it is off.
const APPROVED_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
const VALUE: &str = "PickyZone";

/// Longer than any path Windows runs from that key.
const LONGEST_COMMAND: usize = 4096;

/// True only if Windows starts this very program.
pub fn is_enabled() -> bool {
    if is_packaged() {
        let state = task().and_then(|task| task.State());
        return state
            .map(|state| {
                state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
            })
            .map_err(|error| eprintln!("could not read the startup task: {error}"))
            .unwrap_or(false);
    }
    let mut data = [0; LONGEST_COMMAND];
    let name = instance_name(VALUE).to_string_lossy();
    let Some(size) = settings::read(&HSTRING::from(KEY), &name, RRF_RT_REG_SZ, &mut data) else {
        return false;
    };
    env::current_exe().is_ok_and(|exe| starts(&data[..size], &exe)) && !is_turned_off(&name)
}

/// Whether it is now as asked. In the copy from the Store it may stay off without an error: once the user turns it
/// off in Windows, only they can turn it on again.
pub fn set(enabled: bool) -> io::Result<bool> {
    if is_packaged() {
        let task = task()?;
        if enabled {
            task.RequestEnableAsync()?.join()?;
        } else {
            task.Disable()?;
        }
        return Ok(is_enabled() == enabled);
    }
    let key = HSTRING::from(KEY);
    let name = instance_name(VALUE).to_string_lossy();
    if enabled {
        settings::write(&key, &name, REG_SZ, &command(&env::current_exe()?))?;
        if is_turned_off(&name) {
            settings::delete(&HSTRING::from(APPROVED_KEY), &name)?;
        }
    } else {
        settings::delete(&key, &name)?;
    }
    Ok(true)
}

/// Whether Windows started this process at sign-in. Only the copy from the Store can tell.
pub fn is_starting() -> bool {
    is_packaged()
        && AppInstance::GetActivatedEventArgs()
            .and_then(|event| event.Kind())
            .is_ok_and(|kind| kind == ActivationKind::StartupTask)
}

fn is_packaged() -> bool {
    let mut length = 0;
    unsafe { GetCurrentPackageFullName(&mut length, None) != APPMODEL_ERROR_NO_PACKAGE }
}

/// The one in `msix/AppxManifest.xml`.
fn task() -> Result<StartupTask> {
    StartupTask::GetAsync(h!("PickyZone"))?.join()
}

fn is_turned_off(name: &str) -> bool {
    let mut data = [0; 12];
    let key = HSTRING::from(APPROVED_KEY);
    settings::read(&key, name, RRF_RT_REG_BINARY, &mut data).is_some() && data[0] % 2 == 1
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
        let exe = Path::new(r"C:\Apps\Picky Zone\pickyzone.exe");
        let saved = command(exe);
        assert!(starts(&saved, exe));
        assert!(starts(
            &saved,
            Path::new(r"c:\apps\picky zone\PICKYZONE.EXE")
        ));
        assert!(!starts(&saved, Path::new(r"C:\Other\pickyzone.exe")));
        assert!(!starts(&[], exe));
    }
}
