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

/// Whether this CPU is AMD's. The graphics-route byte in the firmware is
/// encoded differently per vendor, so everything that touches it asks first.
pub fn cpu_is_amd() -> bool {
    let Ok(cpu) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
    else {
        return false;
    };
    read_value(&cpu, "VendorIdentifier")
        .to_ascii_lowercase()
        .contains("amd")
}

fn utf16(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Whether the NVIDIA adapter is the one driving the internal panel
/// (`\\.\DISPLAY1`). `None` when Windows does not describe that display.
pub fn adapter_is_nvidia() -> Option<bool> {
    use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
    let size = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
    let mut index = 0u32;
    loop {
        let mut device = DISPLAY_DEVICEW {
            cb: size,
            ..Default::default()
        };
        let found = unsafe { EnumDisplayDevicesW(None, index, &mut device, 0) };
        if !found.as_bool() {
            return None;
        }
        index += 1;
        if utf16(&device.DeviceName) == r"\\.\DISPLAY1" {
            return Some(
                utf16(&device.DeviceString)
                    .to_ascii_lowercase()
                    .contains("nvidia"),
            );
        }
    }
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
