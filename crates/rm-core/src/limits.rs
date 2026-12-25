//! The CPU power limits: PL1 (sustained), PL2 (short boost) and PL4
//! (instantaneous).
//!
//! Two places carry them. The EC keeps three one-byte custom slots, which only
//! matter while the custom tier is selected and are a mirror otherwise. The
//! value the CPU actually runs with is `MSR_PKG_POWER_LIMIT` (`0x610`), which
//! needs PawnIO — so when PawnIO answers, that is what is read and written, and
//! the EC slots are kept in step as a best effort. Without PawnIO the slots are
//! the only channel and a refused value is reported as an error.

use rm_types::{Failure, PowerLimits, Result};

pub const PL1_REGISTER: u32 = 0x783;
pub const PL2_REGISTER: u32 = 0x784;
pub const PL4_REGISTER: u32 = 0x785;

/// The narrowest and widest ceiling a slider may set, in watts.
pub const MIN_W: u8 = 5;
pub const MAX_W: u8 = 200;

/// A slot reading `0` is the firmware's "not configured" state (it clears them
/// when it takes the power limit back for a built-in tier), so it is reported
/// as missing rather than as 0 W.
fn slot(value: Option<u8>) -> Option<u8> {
    value.filter(|value| *value != 0)
}

/// The limits as they are: PL1/PL2 from the CPU when PawnIO answers, PL4 from
/// the EC slots (no MSR path for it in the IntelMSR module).
pub fn read() -> PowerLimits {
    let values = super::ec::read_bytes(&[PL1_REGISTER, PL2_REGISTER, PL4_REGISTER]);
    let mut limits = PowerLimits {
        pl1: slot(values[0]),
        pl2: slot(values[1]),
        pl4: slot(values[2]),
    };
    if let Some(package) = super::pawnio::read_pkg_power_limit() {
        limits.pl1 = Some(package.pl1_w);
        limits.pl2 = Some(package.pl2_w);
    }
    limits
}

fn clamped(value: u8) -> u8 {
    value.clamp(MIN_W, MAX_W)
}

/// Writes the limits and reads them back. With PawnIO the MSR is the channel
/// that counts and its read-back decides; the EC slots are written too so the
/// custom tier keeps matching what the page shows.
pub fn set(pl1: u8, pl2: u8, pl4: u8) -> Result<()> {
    let wanted = [clamped(pl1), clamped(pl2), clamped(pl4)];
    let registers = [PL1_REGISTER, PL2_REGISTER, PL4_REGISTER];
    let msr = super::pawnio::read_pkg_power_limit().is_some();

    for (register, value) in registers.iter().zip(wanted) {
        if !super::ec::write_byte(*register, value) && !msr {
            return Err(Failure::with_args(
                "Writing %{0} W to the EC failed",
                vec![value.to_string()],
            ));
        }
    }

    if msr {
        super::pawnio::set_pkg_power_limit(Some(wanted[0]), Some(wanted[1]))?;
    }

    let readback = read();
    let actual = [readback.pl1, readback.pl2, readback.pl4];
    for (index, value) in wanted.iter().enumerate() {
        // PL4 has no MSR channel: without the EC taking it there is nothing
        // more to try, so it is only checked when PawnIO is unavailable.
        if msr && index == 2 {
            continue;
        }
        if actual[index] != Some(*value) {
            let seen = actual[index]
                .map(|v| v.to_string())
                .unwrap_or_else(|| "?".to_owned());
            return Err(Failure::with_args(
                "The firmware kept %{0} W instead of %{1} W",
                vec![seen, value.to_string()],
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn limits_read_back_as_watts() {
        let limits = super::read();
        let Some(pl1) = limits.pl1 else {
            // Unreadable, or the firmware cleared the slots for a built-in tier.
            eprintln!("no custom power slot on this machine right now; skipping");
            return;
        };
        assert!(
            (super::MIN_W..=super::MAX_W).contains(&pl1),
            "PL1 read {pl1} W"
        );
    }
}
