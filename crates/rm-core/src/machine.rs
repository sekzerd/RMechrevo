//! The machine's identity and the current process's privilege level.

use rm_types::Machine;
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn read_value(key: &RegKey, name: &str) -> String {
    key.get_value::<String, _>(name)
        .map(|value| value.trim().to_owned())
        .unwrap_or_default()
}

/// Manufacturer, model, board and BIOS version, as SMBIOS reports them.
pub fn identity() -> Machine {
    let Ok(bios) =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
    else {
        return Machine::default();
    };
    Machine {
        manufacturer: read_value(&bios, "SystemManufacturer"),
        model: read_value(&bios, "SystemProductName"),
        board: read_value(&bios, "BaseBoardProduct"),
        bios: format!(
            "{} {}",
            read_value(&bios, "BIOSVendor"),
            read_value(&bios, "BIOSVersion")
        )
        .trim()
        .to_owned(),
    }
}

/// The processor's marketing name.
pub fn cpu_name() -> String {
    let Ok(cpu) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
    else {
        return String::new();
    };
    read_value(&cpu, "ProcessorNameString")
}

/// Whether this process holds an elevated token. The ACPI thermal zone (the
/// CPU temperature source) is only readable elevated.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}
