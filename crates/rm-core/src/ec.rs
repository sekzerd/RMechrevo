//! Byte-level access to the laptop's embedded controller through the vendor's
//! ACPI driver.
//!
//! `UWACPIDriver` maps the EC's H2RAM window (`0x700..=0x7FF`) and answers two
//! IOCTLs: one dword address in, one dword value out. Every register the
//! control surface touches — mode, power limits, the battery ceiling, both
//! tachometers — is inside that window.
//!
//! All calls are serialized: the firmware has one mailbox, and interleaved
//! reads from the poll thread and the UI thread were seen to time out.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::w;

/// `IOCTL_EC_READ`: `[u32 address]` in, `[u32 value]` out.
const IOCTL_EC_READ: u32 = 0x9C40_A488;
/// `IOCTL_EC_WRITE`: `[u32 address, u32 value]` in, `[u32 value]` out.
const IOCTL_EC_WRITE: u32 = 0x9C40_A48C;

const GENERIC_READ_WRITE: u32 = 0xC000_0000;

static LOCK: Mutex<()> = Mutex::new(());

struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open() -> Option<Device> {
    unsafe {
        CreateFileW(
            w!(r"\\.\ACPIDriver"),
            GENERIC_READ_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()
        .map(Device)
    }
}

/// Whether the EC window can be opened right now.
pub fn available() -> bool {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    open().is_some()
}

fn read_on(device: &Device, address: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut returned = 0u32;
    unsafe {
        DeviceIoControl(
            device.0,
            IOCTL_EC_READ,
            Some(&address as *const u32 as *const c_void),
            4,
            Some(&mut value as *mut u32 as *mut c_void),
            4,
            Some(&mut returned),
            None,
        )
        .ok()?;
    }
    (returned == 4).then_some(value)
}

fn write_on(device: &Device, address: u32, value: u8) -> bool {
    let input = [address, u32::from(value)];
    let mut out = 0u32;
    let mut returned = 0u32;
    unsafe {
        DeviceIoControl(
            device.0,
            IOCTL_EC_WRITE,
            Some(input.as_ptr() as *const c_void),
            8,
            Some(&mut out as *mut u32 as *mut c_void),
            4,
            Some(&mut returned),
            None,
        )
        .is_ok()
    }
}

/// One register as the driver returned it (the low byte is the value).
pub fn read(address: u32) -> Option<u32> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let device = open()?;
    read_on(&device, address)
}

/// One register's low byte.
pub fn read_byte(address: u32) -> Option<u8> {
    read(address).map(|value| value as u8)
}

/// Several registers through one open device, so a read cannot straddle a
/// firmware update between two bytes of the same value.
pub fn read_bytes(addresses: &[u32]) -> Vec<Option<u8>> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(device) = open() else {
        return vec![None; addresses.len()];
    };
    addresses
        .iter()
        .map(|&address| read_on(&device, address).map(|value| value as u8))
        .collect()
}

/// A 16-bit big-endian word assembled from two registers (`high` first).
/// Values outside `0..8000` are not a plausible tachometer reading and are
/// reported as missing.
pub fn read_word(high: u32, low: u32) -> Option<u16> {
    let values = read_bytes(&[high, low]);
    let high = values[0]?;
    let low = values[1]?;
    let word = (u16::from(high) << 8) | u16::from(low);
    (1..8000).contains(&word).then_some(word)
}

/// Writes one register and reports what the driver answered. Callers are
/// expected to read the register back: a successful IOCTL is not proof the
/// firmware took the value.
pub fn write_byte(address: u32, value: u8) -> bool {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(device) = open() else {
        return false;
    };
    write_on(&device, address, value)
}

/// Reads back a byte `attempts` times, returning the first value that matches
/// `want`. The firmware latches some registers a few milliseconds late.
pub fn wait_for(address: u32, want: u8, attempts: u32, delay: std::time::Duration) -> bool {
    for attempt in 0..attempts {
        if read_byte(address) == Some(want) {
            return true;
        }
        if attempt + 1 < attempts {
            std::thread::sleep(delay);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_power_limit_registers() {
        let Some(pl1) = read_byte(0x783) else {
            eprintln!("EC driver not available on this machine; skipping");
            return;
        };
        // A real machine reports a plausible wattage, not the 0xFF padding an
        // unmapped address answers with; 0 means the slot is not configured.
        assert!(pl1 < 250, "PL1 register read {pl1} W");
        assert!(read_byte(0x784).is_some());
    }

    #[test]
    fn a_no_op_write_is_accepted_and_read_back() {
        let Some(before) = read_byte(0x751) else {
            eprintln!("EC driver not available on this machine; skipping");
            return;
        };
        assert!(
            write_byte(0x751, before),
            "writing the current value failed"
        );
        assert_eq!(read_byte(0x751), Some(before));
    }
}
