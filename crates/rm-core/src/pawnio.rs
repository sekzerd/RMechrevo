//! PawnIO: a signed kernel driver plus small signed modules, used for the one
//! thing the EC mirror cannot do on this board — the CPU's own package power
//! limit (MSR `0x610`).
//!
//! The driver is GPL-2.0 and is never redistributed: [`install`] runs the
//! repository's own `Install-PawnIO.ps1`, which downloads a pinned upstream
//! release, checks its SHA-256 and Authenticode signature and installs it
//! silently behind a UAC prompt. The module itself (`LMechrevo.IntelMSR.bin`,
//! LGPL-2.1-or-later) is embedded in the executable — see the NOTICE file next
//! to it in `assets/PawnIO`.
//!
//! Protocol (same as the original console's `PawnIOWrapper`): open
//! `\??\GLOBALROOT\Device\PawnIO`, push the module through the "load" IOCTL,
//! then call exported functions by name. One call is a 32-byte ASCII name
//! followed by `u64` arguments, and answers `u64` values.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use rm_types::{Failure, Result};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{PCWSTR, w};

/// The module's own bytes: the only way to read or write an MSR.
const INTEL_MSR_MODULE: &[u8] = include_bytes!("../../../assets/PawnIO/LMechrevo.IntelMSR.bin");
/// The installer script, shipped as an asset and run from a temporary copy.
const INSTALL_SCRIPT: &str = include_str!("../../../assets/PawnIO/Install-PawnIO.ps1");

const DEVICE: PCWSTR = w!(r"\\?\GLOBALROOT\Device\PawnIO");
const IOCTL_LOAD: u32 = 2_712_805_508;
const IOCTL_EXECUTE: u32 = 2_712_805_636;
/// `FunctionName[32]` — the module's fixed function-name field.
const FUNCTION_NAME_LEN: usize = 32;

const MSR_PKG_POWER_LIMIT: u64 = 0x610;
const PL1_MASK: u64 = 0x7FFF;
const PL2_MASK: u64 = 0x7FFF << 32;
const PL1_ENABLE: u64 = 1 << 15;
const PL2_ENABLE: u64 = 1 << 47;
const LOCK_BIT: u64 = 1 << 63;
/// MSR watts are stored in eighths of a watt.
const WATTS_SCALE: f64 = 8.0;
const MIN_W: u8 = 5;
const MAX_W: u8 = 200;

static SESSION: Mutex<Option<Option<Session>>> = Mutex::new(None);
static INSTALL_ATTEMPTED: Mutex<Option<bool>> = Mutex::new(None);

/// Why the driver handle could not be opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpenError {
    /// No driver (or no device node): PawnIO is not installed.
    NotInstalled,
    /// The driver is there but this process may not talk to it.
    AccessDenied,
    Other,
}

struct Session(HANDLE);

// The handle is only used behind the module's mutex.
unsafe impl Send for Session {}
unsafe impl Sync for Session {}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Session {
    fn open() -> std::result::Result<Self, OpenError> {
        let handle = unsafe {
            CreateFileW(
                DEVICE,
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        };
        match handle {
            Ok(handle) => Ok(Session(handle)),
            Err(error) => Err(match error.code().0 as u32 & 0xFFFF {
                2 | 3 => OpenError::NotInstalled,
                5 => OpenError::AccessDenied,
                _ => OpenError::Other,
            }),
        }
    }

    fn load(&self, module: &[u8]) -> bool {
        let mut returned = 0u32;
        unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_LOAD,
                Some(module.as_ptr() as *const c_void),
                module.len() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .is_ok()
        }
    }

    fn execute(&self, function: &str, input: &[u64], output_len: usize) -> Option<Vec<u64>> {
        if function.is_empty() || function.len() >= FUNCTION_NAME_LEN || !function.is_ascii() {
            return None;
        }
        let mut request = vec![0u8; FUNCTION_NAME_LEN + input.len() * 8];
        request[..function.len()].copy_from_slice(function.as_bytes());
        for (index, value) in input.iter().enumerate() {
            let offset = FUNCTION_NAME_LEN + index * 8;
            request[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        let mut answer = vec![0u64; output_len];
        let mut returned = 0u32;
        let output = if output_len == 0 {
            None
        } else {
            Some(answer.as_mut_ptr() as *mut c_void)
        };
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_EXECUTE,
                Some(request.as_ptr() as *const c_void),
                request.len() as u32,
                output,
                (output_len * 8) as u32,
                Some(&mut returned),
                None,
            )
            .is_ok()
        };
        (ok && returned as usize == output_len * 8).then_some(answer)
    }
}

/// Opens the driver and loads the MSR module, once per process. `None` means
/// this machine cannot do MSR access right now (no driver, no permission, or
/// the module was refused).
fn session() -> Option<&'static Session> {
    static READY: OnceLock<Option<Session>> = OnceLock::new();
    let ready = READY.get_or_init(|| {
        let session = Session::open().ok()?;
        if !session.load(INTEL_MSR_MODULE) {
            return None;
        }
        Some(session)
    });
    ready.as_ref()
}

fn read_msr(index: u64) -> Option<u64> {
    let session = session()?;
    let _guard = SESSION.lock().unwrap_or_else(|error| error.into_inner());
    session
        .execute("ioctl_read_msr", &[index], 1)
        .map(|values| values[0])
}

fn write_msr(index: u64, value: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let _guard = SESSION.lock().unwrap_or_else(|error| error.into_inner());
    session
        .execute("ioctl_write_msr", &[index, value], 0)
        .is_some()
}

/// One raw MSR, for the diagnostics examples. Not used by the control paths:
/// everything the console changes goes through a named function above.
pub fn debug_read_msr(index: u64) -> Option<u64> {
    read_msr(index)
}

/// Whether the driver answers at all (installed and accessible).
pub fn available() -> bool {
    session().is_some()
}

/// Why the driver is or is not usable, for the settings page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PawnIoState {
    /// Driver reachable, module loaded: MSR access works.
    Ready,
    /// No driver device node: PawnIO is not installed.
    NotInstalled,
    /// Installed, but this process may not open it (the device allows
    /// Administrators only).
    AccessDenied,
    /// The driver took the handle but refused the module.
    ModuleRefused,
}

pub fn state() -> PawnIoState {
    if session().is_some() {
        return PawnIoState::Ready;
    }
    match Session::open() {
        Ok(session) => {
            if session.load(INTEL_MSR_MODULE) {
                PawnIoState::Ready
            } else {
                PawnIoState::ModuleRefused
            }
        }
        Err(OpenError::NotInstalled) => PawnIoState::NotInstalled,
        Err(OpenError::AccessDenied) => PawnIoState::AccessDenied,
        Err(OpenError::Other) => PawnIoState::ModuleRefused,
    }
}

/// The CPU's package power limit as the firmware set it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PkgPowerLimit {
    pub pl1_w: u8,
    pub pl2_w: u8,
    /// The firmware write-protected the register: nothing can change it.
    pub locked: bool,
    pub raw: u64,
}

pub fn read_pkg_power_limit() -> Option<PkgPowerLimit> {
    let raw = read_msr(MSR_PKG_POWER_LIMIT)?;
    Some(PkgPowerLimit {
        pl1_w: (((raw & PL1_MASK) as f64) / WATTS_SCALE).round() as u8,
        pl2_w: ((((raw & PL2_MASK) >> 32) as f64) / WATTS_SCALE).round() as u8,
        locked: raw & LOCK_BIT != 0,
        raw,
    })
}

/// Writes PL1 and/or PL2 into `MSR_PKG_POWER_LIMIT`, keeps the time windows and
/// the other package bits as they were, and reads the register back.
pub fn set_pkg_power_limit(pl1_w: Option<u8>, pl2_w: Option<u8>) -> Result<()> {
    if pl1_w.is_none() && pl2_w.is_none() {
        return Err(Failure::new("No power limit was given"));
    }
    let Some(raw) = read_msr(MSR_PKG_POWER_LIMIT) else {
        return Err(Failure::new("Reading the package power limit failed"));
    };
    if raw & LOCK_BIT != 0 {
        return Err(Failure::new(
            "The firmware has locked the package power limit",
        ));
    }
    let mut value = raw;
    if let Some(pl1) = pl1_w {
        let watts = pl1.clamp(MIN_W, MAX_W);
        value = (value & !PL1_MASK) | ((u64::from(watts) * 8) & PL1_MASK);
        value |= PL1_ENABLE;
    }
    if let Some(pl2) = pl2_w {
        let watts = pl2.clamp(MIN_W, MAX_W);
        value = (value & !PL2_MASK) | (((u64::from(watts) * 8) & PL1_MASK) << 32);
        value |= PL2_ENABLE;
    }
    if !write_msr(MSR_PKG_POWER_LIMIT, value) {
        return Err(Failure::new("Writing the package power limit failed"));
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    let Some(after) = read_msr(MSR_PKG_POWER_LIMIT) else {
        return Err(Failure::new("Reading the package power limit back failed"));
    };
    let got1 = (((after & PL1_MASK) as f64) / WATTS_SCALE).round() as i32;
    let got2 = ((((after & PL2_MASK) >> 32) as f64) / WATTS_SCALE).round() as i32;
    let want1 = pl1_w.map(i32::from);
    let want2 = pl2_w.map(i32::from);
    let close = |want: Option<i32>, got: i32| want.is_none_or(|want| (got - want).abs() <= 1);
    if !close(want1, got1) || !close(want2, got2) {
        return Err(Failure::with_args(
            "The firmware kept PL1 %{0} W / PL2 %{1} W",
            vec![got1.to_string(), got2.to_string()],
        ));
    }
    Ok(())
}

/// Where the installer script is unpacked before it runs.
fn script_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)?
        .join("RMechrevo")
        .join("PawnIO");
    std::fs::create_dir_all(&base).ok()?;
    Some(base.join("Install-PawnIO.ps1"))
}

/// Runs the installer script behind a UAC prompt and reports whether the
/// driver answers afterwards. `Ok(false)` means the user declined the prompt.
pub fn install() -> Result<bool> {
    if available() {
        return Ok(true);
    }
    let Some(script) = script_path() else {
        return Err(Failure::new("The installer script could not be written"));
    };
    if std::fs::write(&script, INSTALL_SCRIPT).is_err() {
        return Err(Failure::new("The installer script could not be written"));
    }

    // Ask for elevation through the shell, which is the only way to raise a UAC
    // prompt for a script that has to touch a service.
    let mut command = format!(
        "-NoProfile -ExecutionPolicy Bypass -File \"{}\"",
        script.display()
    );
    command.push('\0');
    let wide: Vec<u16> = command.encode_utf16().collect();
    let verb = w!("runas");
    let file = w!("powershell.exe");
    let launched = unsafe { ShellExecuteW(None, verb, file, PCWSTR(wide.as_ptr()), None, SW_HIDE) };
    // ShellExecuteW reports values above 32 on success.
    if launched.0 as usize <= 32 {
        // 1223 is the shell's "cancelled by the user" answer.
        if launched.0 as usize == 5 || launched.0 as usize == 1223 {
            return Ok(false);
        }
        return Err(Failure::new("The installer could not be started"));
    }

    // The elevated process is a separate one; poll for the driver to appear.
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(750));
        if available() {
            return Ok(true);
        }
    }
    Err(Failure::new(
        "PawnIO did not appear after the installer ran",
    ))
}

/// Keeps the "install already tried" answer so the UI does not nag.
pub fn install_once() -> Option<bool> {
    let mut attempted = INSTALL_ATTEMPTED
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(result) = *attempted {
        return Some(result);
    }
    let result = install().ok().unwrap_or(false);
    *attempted = Some(result);
    Some(result)
}
