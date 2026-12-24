//! The battery: Windows' charge percentage and the EC's charge ceiling.
//!
//! The ceiling is one byte in the EC (`0x7B9`, low seven bits are the
//! percentage, bit 7 is the firmware's "limit active" flag, 0 means no limit).
//! Writing it needs the gate register (`0x7C3`) open at value 4; the gate is
//! restored ~2.5 s later, once the firmware has copied the ceiling into its
//! persistent store.

use std::time::Duration;

use rm_types::{BatteryState, Failure, Result};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub const UPPER_REGISTER: u32 = 0x7B9;
pub const LOWER_REGISTER: u32 = 0x7D0;
pub const GATE_REGISTER: u32 = 0x7C3;
const GATE_OPEN: u8 = 4;
/// The EC reports the ceiling as bit 7 (active flag) plus seven value bits.
const PERCENT_MASK: u8 = 0x7F;
/// How long the gate stays open for the firmware's store.
const GATE_WINDOW: Duration = Duration::from_millis(2500);

/// The narrowest and widest ceiling the UI offers; 100 means no limit.
pub const MIN_LIMIT: u8 = 40;
pub const MAX_LIMIT: u8 = 100;

fn power_status() -> Option<SYSTEM_POWER_STATUS> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status).ok()? };
    Some(status)
}

/// The ceiling the EC holds, as a percentage (100 = no limit).
pub fn limit() -> Option<u8> {
    let raw = super::ec::read_byte(UPPER_REGISTER)?;
    Some(percent_of(raw))
}

pub fn gate() -> Option<u8> {
    super::ec::read_byte(GATE_REGISTER)
}

fn percent_of(raw: u8) -> u8 {
    match raw & PERCENT_MASK {
        0 => 100,
        value => value.clamp(MIN_LIMIT, MAX_LIMIT),
    }
}

pub fn read() -> BatteryState {
    let status = power_status();
    BatteryState {
        percent: status.as_ref().and_then(|status| {
            (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent)
        }),
        ac_online: status
            .as_ref()
            .is_some_and(|status| status.ACLineStatus == 1),
        // Bit 3 of BatteryFlag means "charging".
        charging: status
            .as_ref()
            .is_some_and(|status| status.BatteryFlag & 0x08 != 0),
        limit: limit(),
        gate: gate(),
    }
}

/// Sets the charge ceiling to `percent` (40..=100, 100 disables it) and
/// verifies the readback.
///
/// The gate is restored on a background thread, exactly as the original app
/// does: holding it open blocks charging and blocking the caller for 2.5 s
/// would stall the UI thread.
pub fn set_limit(percent: u8) -> Result<()> {
    if !(MIN_LIMIT..=MAX_LIMIT).contains(&percent) {
        return Err(Failure::with_args(
            "A charge limit must be between %{0} and %{1} percent",
            vec![MIN_LIMIT.to_string(), MAX_LIMIT.to_string()],
        ));
    }
    if super::ec::read(UPPER_REGISTER).is_none() {
        return Err(Failure::new("The EC driver is not available"));
    }

    let value = if percent >= 100 { 0 } else { percent };
    let original_gate = gate();
    let mut opened = false;
    if percent < 100
        && original_gate.is_some_and(|gate| gate != GATE_OPEN && gate != GATE_OPEN + 1)
        && super::ec::write_byte(GATE_REGISTER, GATE_OPEN)
    {
        opened = true;
    }

    let written = super::ec::write_byte(UPPER_REGISTER, value);
    let readback = super::ec::read_byte(UPPER_REGISTER);
    let accepted =
        written && readback.is_some_and(|raw| raw & PERCENT_MASK == value & PERCENT_MASK);

    // The recharge floor follows the ceiling on this firmware (ceiling − 5);
    // it does not decide success.
    if accepted && percent < 100 {
        let floor = percent.saturating_sub(5);
        if super::ec::read_byte(LOWER_REGISTER) != Some(floor) {
            let _ = super::ec::write_byte(LOWER_REGISTER, floor);
        }
    }

    if opened && let Some(original) = original_gate {
        std::thread::spawn(move || {
            std::thread::sleep(GATE_WINDOW);
            for _ in 0..3 {
                if super::ec::read_byte(GATE_REGISTER) == Some(original) {
                    return;
                }
                let _ = super::ec::write_byte(GATE_REGISTER, original);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
    }

    if accepted {
        Ok(())
    } else {
        let seen = readback
            .map(|raw| percent_of(raw).to_string())
            .unwrap_or_else(|| "?".to_owned());
        Err(Failure::with_args(
            "The firmware did not take the charge limit (it reports %{0} %)",
            vec![seen],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceiling_is_a_percentage() {
        assert_eq!(percent_of(0x00), 100);
        assert_eq!(percent_of(0x3C), 60);
        assert_eq!(percent_of(0xBC), 60);
        assert_eq!(percent_of(0xD0), 80);
        assert_eq!(percent_of(0x10), MIN_LIMIT);
    }

    #[test]
    fn the_live_battery_reports_a_percentage() {
        let state = read();
        if state.percent.is_none() {
            eprintln!("no battery reported; skipping");
            return;
        }
        assert!(state.percent.unwrap() <= 100);
    }
}
