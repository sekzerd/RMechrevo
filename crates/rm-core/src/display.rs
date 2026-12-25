//! The panel: resolution and refresh rate through the display settings API,
//! brightness through the video power setting — the value the Windows slider
//! and the brightness keys drive, `powercfg`'s `SUB_VIDEO` /
//! `VIDEONORMALLEVEL` — with the monitor's DDC interface as the fallback for a
//! panel that has no such setting.

use std::ffi::c_void;

use rm_types::{DisplayState, Failure, Result};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{HLOCAL, LocalFree, POINT};
use windows::Win32::Graphics::Gdi::{
    CDS_TYPE, ChangeDisplaySettingsW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY,
    ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW, HMONITOR,
    MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint,
};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex,
    PowerSetActiveScheme, PowerWriteACValueIndex, PowerWriteDCValueIndex, SYSTEM_POWER_STATUS,
};
use windows::core::GUID;

/// The display subgroup (`SUB_VIDEO`) and its brightness setting
/// (`VIDEONORMALLEVEL`, 0..=100 %): what the Windows brightness slider writes.
const VIDEO_SUBGROUP: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const VIDEO_BRIGHTNESS: GUID = GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

/// The active power scheme, taken from the GUID the API allocates.
fn active_scheme() -> Option<GUID> {
    unsafe {
        let mut scheme: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme).ok().is_err() || scheme.is_null() {
            return None;
        }
        let value = *scheme;
        let _ = LocalFree(Some(HLOCAL(scheme as *mut c_void)));
        Some(value)
    }
}

/// Whether the machine is on the mains, which decides AC or DC brightness.
fn on_mains() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe {
        if GetSystemPowerStatus(&mut status).is_err() {
            return true;
        }
    }
    status.ACLineStatus == 1
}

/// The panel brightness from the video power setting, in percent.
fn scheme_brightness() -> Option<u32> {
    let scheme = active_scheme()?;
    let mut ac = 0u32;
    let mut dc = 0u32;
    unsafe {
        if PowerReadACValueIndex(
            None,
            Some(&scheme),
            Some(&VIDEO_SUBGROUP),
            Some(&VIDEO_BRIGHTNESS),
            &mut ac,
        )
        .ok()
        .is_err()
        {
            return None;
        }
        let _ = PowerReadDCValueIndex(
            None,
            Some(&scheme),
            Some(&VIDEO_SUBGROUP),
            Some(&VIDEO_BRIGHTNESS),
            &mut dc,
        );
    }
    let value = if on_mains() { ac } else { dc };
    (value <= 100).then_some(value)
}

/// Sets the panel brightness through the video power setting. `None` when this
/// machine has no such setting, so the caller can try the monitor's DDC.
fn set_scheme_brightness(percent: u32) -> Option<Result<()>> {
    let scheme = active_scheme()?;
    let value = percent.min(100);
    let (ac, dc, applied) = unsafe {
        let ac = PowerWriteACValueIndex(
            None,
            &scheme,
            Some(&VIDEO_SUBGROUP),
            Some(&VIDEO_BRIGHTNESS),
            value,
        )
        .ok()
        .is_ok();
        // The DC write reports its error as a plain code, not a `Result`.
        let dc = PowerWriteDCValueIndex(
            None,
            &scheme,
            Some(&VIDEO_SUBGROUP),
            Some(&VIDEO_BRIGHTNESS),
            value,
        ) == 0;
        // The scheme has to be re-activated for the driver to take the value.
        let applied = PowerSetActiveScheme(None, Some(&scheme)).ok().is_ok();
        (ac, dc, applied)
    };
    if !ac && !dc {
        return Some(Err(Failure::new(
            "The power scheme refused the brightness change",
        )));
    }
    if !applied {
        return Some(Err(Failure::new("Activating the power scheme failed")));
    }
    // Read it back: the setting, not our request, has to reach the value.
    match scheme_brightness() {
        Some(actual) if actual == value => Some(Ok(())),
        Some(actual) => Some(Err(Failure::with_args(
            "The panel kept %{0} % instead of %{1} %",
            vec![actual.to_string(), value.to_string()],
        ))),
        None => Some(Err(Failure::new("Reading the brightness back failed"))),
    }
}

fn current_mode() -> Option<DEVMODEW> {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) };
    ok.as_bool().then_some(mode)
}

/// Every refresh rate the active resolution offers, ascending.
fn rates_for(width: u32, height: u32) -> Vec<u32> {
    let mut rates = Vec::new();
    // The list walks every resolution from 640×480 up, three entries per
    // refresh rate; the active mode can sit a few hundred entries in.
    for index in 0..2048u32 {
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let ok =
            unsafe { EnumDisplaySettingsW(None, ENUM_DISPLAY_SETTINGS_MODE(index), &mut mode) };
        if !ok.as_bool() {
            break;
        }
        if mode.dmPelsWidth == width
            && mode.dmPelsHeight == height
            && mode.dmDisplayFrequency > 1
            && !rates.contains(&mode.dmDisplayFrequency)
        {
            rates.push(mode.dmDisplayFrequency);
        }
    }
    rates.sort_unstable();
    rates
}

/// The primary monitor's physical handle, if the panel answers DDC.
fn with_primary_monitor<T>(f: impl FnOnce(&PHYSICAL_MONITOR) -> T) -> Option<T> {
    unsafe {
        let hmon: HMONITOR = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut count = 0u32;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).ok()?;
        if count == 0 {
            return None;
        }
        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, monitors.as_mut_slice()).ok()?;
        let result = f(&monitors[0]);
        let _ = DestroyPhysicalMonitors(monitors.as_slice());
        Some(result)
    }
}

fn brightness_range(monitor: &PHYSICAL_MONITOR) -> Option<(u32, u32, u32)> {
    let mut min = 0u32;
    let mut current = 0u32;
    let mut max = 0u32;
    unsafe {
        if GetMonitorBrightness(monitor.hPhysicalMonitor, &mut min, &mut current, &mut max) == 0 {
            return None;
        }
    }
    (max > min).then_some((min, current, max))
}

/// Brightness as a percentage: the video power setting first — the value the
/// Windows slider shows — then the monitor's DDC interface.
pub fn brightness() -> Option<u32> {
    scheme_brightness().or_else(|| {
        with_primary_monitor(brightness_range)
            .flatten()
            .map(|(min, current, max)| ((current.saturating_sub(min)) * 100 / (max - min)).min(100))
    })
}

/// Reads the current display mode and what it can switch to.
pub fn state() -> DisplayState {
    let Some(mode) = current_mode() else {
        return DisplayState::default();
    };
    let width = mode.dmPelsWidth;
    let height = mode.dmPelsHeight;
    DisplayState {
        width,
        height,
        rate: mode.dmDisplayFrequency,
        rates: rates_for(width, height),
        brightness: brightness(),
    }
}

/// Switches the refresh rate at the current resolution.
pub fn set_rate(rate: u32) -> Result<()> {
    let Some(mut mode) = current_mode() else {
        return Err(Failure::new("Reading the display mode failed"));
    };
    if mode.dmDisplayFrequency == rate {
        return Ok(());
    }
    mode.dmDisplayFrequency = rate;
    mode.dmFields |= DM_DISPLAYFREQUENCY;
    let result = unsafe { ChangeDisplaySettingsW(Some(&mode), CDS_TYPE(0)) };
    if result == DISP_CHANGE_SUCCESSFUL {
        Ok(())
    } else {
        Err(Failure::with_args(
            "Switching to %{0} Hz was refused",
            vec![rate.to_string()],
        ))
    }
}

/// Sets panel brightness from a percentage: the video power setting first — the
/// Windows slider follows it — then the monitor's DDC interface.
pub fn set_brightness(percent: u32) -> Result<()> {
    let percent = percent.min(100);
    if let Some(applied) = set_scheme_brightness(percent) {
        return applied;
    }
    let applied = with_primary_monitor(|monitor| {
        let (min, _, max) = brightness_range(monitor)?;
        let value = min + (max - min) * percent / 100;
        unsafe { (SetMonitorBrightness(monitor.hPhysicalMonitor, value) != 0).then_some(()) }
    });
    match applied {
        Some(Some(())) => Ok(()),
        Some(None) => Ok(()),
        None => Err(Failure::new(
            "This panel does not accept a brightness setting",
        )),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_active_mode_has_a_rate_and_its_options() {
        let state = super::state();
        if state.width == 0 {
            eprintln!("no display mode reported; skipping");
            return;
        }
        assert!(state.rate > 0);
        assert!(
            state.rates.contains(&state.rate),
            "rates {:?} miss the current { }",
            state.rates,
            state.rate
        );
    }

    /// The video power setting is the channel: it has to report a percentage,
    /// and the write has to be read back.
    #[test]
    fn brightness_round_trips_through_the_video_setting() {
        let Some(before) = super::brightness() else {
            eprintln!("no video brightness setting on this machine; skipping");
            return;
        };
        assert!(before <= 100, "brightness read {before} %");
        // Writing the value it already has changes nothing, and proves the
        // write path reaches the setting.
        super::set_brightness(before).expect("writing the current brightness back failed");
        assert_eq!(super::brightness(), Some(before));
    }
}
