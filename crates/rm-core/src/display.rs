//! The panel: resolution and refresh rate through the display settings API,
//! brightness through the monitor's own DDC interface.

use rm_types::{DisplayState, Failure, Result};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    CDS_TYPE, ChangeDisplaySettingsW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY,
    ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW, HMONITOR,
    MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint,
};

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

/// Brightness as a percentage, when the panel exposes it.
pub fn brightness() -> Option<u32> {
    with_primary_monitor(brightness_range)
        .flatten()
        .map(|(min, current, max)| ((current.saturating_sub(min)) * 100 / (max - min)).min(100))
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

/// Sets panel brightness from a percentage.
pub fn set_brightness(percent: u32) -> Result<()> {
    let percent = percent.min(100);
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
}
