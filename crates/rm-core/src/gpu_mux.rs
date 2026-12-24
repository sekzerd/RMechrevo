//! The graphics route: which adapter drives the internal panel right now, and
//! the UEFI variable byte that picks the route at the next boot.
//!
//! Port of `UefiGpuMux.cs` and `GpuRouteProbe.cs` from the original app. The
//! route is a byte at offset 98 of the firmware variable `OemMagicVariable`
//! (or `UniWillVariable` on some boards):
//!
//! | vendor | integrated only | discrete | hybrid |
//! |--------|-----------------|----------|--------|
//! | Intel  | `1`             | `2`      | `4`    |
//! | AMD    | `2`             | `1`      | `0`    |
//!
//! Reading or writing a firmware variable needs `SeSystemEnvironmentPrivilege`,
//! which only an elevated process holds: the page says so instead of guessing.
//! The write keeps the rest of the blob intact, saves a copy first, and reads
//! the byte back before reporting success.

use rm_types::{Failure, GpuRoute, GpuState, Result};

/// The vendor GUID both variables live under.
const VARIABLE_GUID: &str = "{9F33F85C-13CA-4FD1-9C4A-96217722C593}";
/// The two names the firmware may use; the original tries them in this order.
const VARIABLES: [&str; 2] = ["OemMagicVariable", "UniWillVariable"];
/// The byte that carries the route.
const ROUTE_OFFSET: usize = 98;
/// The original app asks for 512 bytes; a short read means "no such variable".
const BUFFER_SIZE: usize = 512;

/* ------------------------------------------------------------ firmware */

#[cfg(windows)]
mod firmware {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::Win32::System::WindowsProgramming::{
        GetFirmwareEnvironmentVariableW, SetFirmwareEnvironmentVariableW,
    };
    use windows::core::PCWSTR;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Turns on `SeSystemEnvironmentPrivilege` for this process. An unelevated
    /// process does not hold it, so this is the first thing that fails.
    pub fn enable_privilege() -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            )
            .is_err()
            {
                return false;
            }
            let privilege = wide("SeSystemEnvironmentPrivilege");
            let mut luid = LUID::default();
            let mut enabled = false;
            if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(privilege.as_ptr()), &mut luid).is_ok()
            {
                let state = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES {
                        Luid: luid,
                        Attributes: SE_PRIVILEGE_ENABLED,
                    }],
                };
                let mut previous = TOKEN_PRIVILEGES::default();
                let mut returned = 0u32;
                enabled = AdjustTokenPrivileges(
                    token,
                    false,
                    Some(&state),
                    size_of::<TOKEN_PRIVILEGES>() as u32,
                    Some(&mut previous),
                    Some(&mut returned as *mut u32),
                )
                .is_ok();
            }
            let _ = CloseHandle(token);
            enabled
        }
    }

    /// Reads one firmware variable; `None` when the firmware does not have it.
    pub fn read(name: &str) -> Option<Vec<u8>> {
        let name = wide(name);
        let guid = wide(super::VARIABLE_GUID);
        let mut buffer = vec![0u8; super::BUFFER_SIZE];
        let size = unsafe {
            GetFirmwareEnvironmentVariableW(
                PCWSTR(name.as_ptr()),
                PCWSTR(guid.as_ptr()),
                Some(buffer.as_mut_ptr().cast()),
                buffer.len() as u32,
            )
        };
        if size == 0 || size as usize > buffer.len() {
            return None;
        }
        buffer.truncate(size as usize);
        Some(buffer)
    }

    /// Writes a firmware variable back, keeping its original length.
    pub fn write(name: &str, data: &[u8]) -> bool {
        let name = wide(name);
        let guid = wide(super::VARIABLE_GUID);
        unsafe {
            SetFirmwareEnvironmentVariableW(
                PCWSTR(name.as_ptr()),
                PCWSTR(guid.as_ptr()),
                Some(data.as_ptr().cast()),
                data.len() as u32,
            )
        }
        .is_ok()
    }
}

#[cfg(not(windows))]
mod firmware {
    pub fn enable_privilege() -> bool {
        false
    }
    pub fn read(_name: &str) -> Option<Vec<u8>> {
        None
    }
    pub fn write(_name: &str, _data: &[u8]) -> bool {
        false
    }
}

/* ----------------------------------------------------------------- panel */

use crate::machine::adapter_is_nvidia;

/// The route the panel is wired to right now: the discrete adapter driving the
/// internal panel is a direct route, otherwise the integrated one is (and the
/// firmware byte tells an integrated-only route from a hybrid one).
fn route_from_panel(panel_nvidia: Option<bool>, raw: Option<u8>) -> Option<GpuRoute> {
    if panel_nvidia == Some(true) {
        return Some(GpuRoute::Direct);
    }
    let raw = raw?;
    if crate::machine::cpu_is_amd() {
        match raw {
            1 => Some(GpuRoute::Direct),
            0 => Some(GpuRoute::Hybrid),
            2 => Some(GpuRoute::IgpuOnly),
            _ => None,
        }
    } else {
        match raw {
            1 => Some(GpuRoute::IgpuOnly),
            2 => Some(GpuRoute::Direct),
            4 => Some(GpuRoute::Hybrid),
            _ => None,
        }
    }
}

/// The byte the firmware wants for a route on this machine's vendor.
fn route_byte(route: GpuRoute) -> u8 {
    let amd = crate::machine::cpu_is_amd();
    match (route, amd) {
        (GpuRoute::IgpuOnly, false) => 1,
        (GpuRoute::Direct, false) => 2,
        (GpuRoute::Hybrid, false) => 4,
        (GpuRoute::IgpuOnly, true) => 2,
        (GpuRoute::Direct, true) => 1,
        (GpuRoute::Hybrid, true) => 0,
    }
}

/* ----------------------------------------------------------------- state */

/// The last reading: the page polls it every second and a firmware read is a
/// privileged call, so it is only re-read on request.
static CACHE: std::sync::Mutex<Option<GpuState>> = std::sync::Mutex::new(None);

fn read_state() -> GpuState {
    let mut readable = false;
    if firmware::enable_privilege() {
        for name in VARIABLES {
            if let Some(data) = firmware::read(name)
                && data.len() > ROUTE_OFFSET
            {
                readable = true;
                let raw = data[ROUTE_OFFSET];
                return GpuState {
                    route: route_from_panel(adapter_is_nvidia(), Some(raw)),
                    raw: Some(raw),
                    variable: Some(name.to_owned()),
                    readable,
                };
            }
        }
    }
    GpuState {
        route: route_from_panel(adapter_is_nvidia(), None),
        raw: None,
        variable: None,
        readable,
    }
}

/// The current route; cheap after the first call.
pub fn state() -> GpuState {
    let mut cache = CACHE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(state) = cache.as_ref() {
        return state.clone();
    }
    let state = read_state();
    *cache = Some(state.clone());
    state
}

/// Re-reads everything from the firmware (after a write, or when the page
/// opens) and replaces the cache.
pub fn refresh() -> GpuState {
    let state = read_state();
    *CACHE.lock().unwrap_or_else(|error| error.into_inner()) = Some(state.clone());
    state
}

/// Writes the firmware byte for `route` at the next boot.
///
/// Requires an elevated process. The blob is backed up first, only the route
/// byte changes, and the byte is read back before this reports success.
pub fn set_route(route: GpuRoute) -> Result<()> {
    if !firmware::enable_privilege() {
        return Err(Failure::new(
            "Changing the graphics route needs an elevated process",
        ));
    }
    let mut found = None;
    for name in VARIABLES {
        if let Some(data) = firmware::read(name)
            && data.len() > ROUTE_OFFSET
        {
            found = Some((name, data));
            break;
        }
    }
    let Some((name, original)) = found else {
        return Err(Failure::new(
            "This machine has no UEFI graphics-mode variable",
        ));
    };
    let target = route_byte(route);
    let current = original[ROUTE_OFFSET];
    if current == target {
        return Ok(());
    }
    backup(&original)?;
    let mut data = original.clone();
    data[ROUTE_OFFSET] = target;
    if !firmware::write(name, &data) {
        return Err(Failure::new(
            "Writing the UEFI graphics-mode variable failed",
        ));
    }
    for attempt in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(if attempt == 0 {
            120
        } else {
            250
        }));
        match firmware::read(name) {
            Some(read) if read.len() > ROUTE_OFFSET && read[ROUTE_OFFSET] == target => {
                let _ = refresh();
                return Ok(());
            }
            _ => continue,
        }
    }
    Err(Failure::with_args(
        "The firmware kept graphics mode %{0} instead of %{1}",
        vec![current.to_string(), target.to_string()],
    ))
}

/// Keeps the untouched blob next to the app's other per-user data, so a wrong
/// route can always be put back by hand.
fn backup(data: &[u8]) -> Result<()> {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return Err(Failure::new("Cannot locate the user's local data folder"));
    };
    let folder = std::path::PathBuf::from(base).join("RMechrevo");
    std::fs::create_dir_all(&folder)
        .map_err(|_| Failure::new("Cannot create the backup folder"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let path = folder.join(format!("gpu-nvram-{stamp}.bin"));
    std::fs::write(path, data).map_err(|_| Failure::new("Cannot write the firmware backup"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendor_encodings_match_the_original() {
        // Intel: 1 = integrated only, 2 = discrete, 4 = hybrid.
        assert_eq!(
            route_byte(GpuRoute::IgpuOnly),
            if crate::machine::cpu_is_amd() { 2 } else { 1 }
        );
        assert!(route_from_panel(Some(true), Some(1)) == Some(GpuRoute::Direct));
        if !crate::machine::cpu_is_amd() {
            assert_eq!(
                route_from_panel(Some(false), Some(1)),
                Some(GpuRoute::IgpuOnly)
            );
            assert_eq!(
                route_from_panel(Some(false), Some(4)),
                Some(GpuRoute::Hybrid)
            );
        }
    }

    #[test]
    fn the_live_route_is_one_of_the_three_when_known() {
        let state = state();
        if let Some(raw) = state.raw {
            assert!(raw <= 4, "firmware byte {raw} is not a route");
        }
        eprintln!("{state:?}");
    }
}
