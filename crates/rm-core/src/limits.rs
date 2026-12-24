//! The three CPU power limits the firmware stores as one byte each: PL1
//! (sustained), PL2 (short boost) and PL4 (instantaneous).

use rm_types::{Failure, PowerLimits, Result};

pub const PL1_REGISTER: u32 = 0x783;
pub const PL2_REGISTER: u32 = 0x784;
pub const PL4_REGISTER: u32 = 0x785;

/// The narrowest and widest ceiling a slider may set, in watts.
pub const MIN_W: u8 = 5;
pub const MAX_W: u8 = 200;

pub fn read() -> PowerLimits {
    let values = super::ec::read_bytes(&[PL1_REGISTER, PL2_REGISTER, PL4_REGISTER]);
    PowerLimits {
        pl1: values[0],
        pl2: values[1],
        pl4: values[2],
    }
}

fn clamped(value: u8) -> u8 {
    value.clamp(MIN_W, MAX_W)
}

/// Writes all three limits and reads them back. Any register the firmware did
/// not take fails the whole call: a silently ignored power limit is worse than
/// a visible error.
pub fn set(pl1: u8, pl2: u8, pl4: u8) -> Result<()> {
    let wanted = [clamped(pl1), clamped(pl2), clamped(pl4)];
    let registers = [PL1_REGISTER, PL2_REGISTER, PL4_REGISTER];

    if super::ec::read(PL1_REGISTER).is_none() {
        return Err(Failure::new("The EC driver is not available"));
    }

    for (register, value) in registers.iter().zip(wanted) {
        if !super::ec::write_byte(*register, value) {
            return Err(Failure::with_args(
                "Writing %{0} W to the EC failed",
                vec![value.to_string()],
            ));
        }
    }

    let readback = read();
    let actual = [readback.pl1, readback.pl2, readback.pl4];
    for (index, value) in wanted.iter().enumerate() {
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
        if limits.pl1.is_none() {
            eprintln!("EC driver not available on this machine; skipping");
            return;
        }
        let pl1 = limits.pl1.unwrap();
        assert!(
            (super::MIN_W..=super::MAX_W).contains(&pl1),
            "PL1 read {pl1} W"
        );
    }
}
