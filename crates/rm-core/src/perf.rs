//! Performance-mode switching through the EC.
//!
//! The firmware has no single "mode" register. A tier is the combination of
//! three bytes, written in a fixed order and read back to verify:
//!
//! | tier     | mode `0x7AB` | trigger `0x767` | fan clamp `0x751` | turbo `0x45B` |
//! |----------|--------------|-----------------|-------------------|---------------|
//! | silent   | `0x00`       | `0x28`          | `0xA0`            | `1`           |
//! | balanced | `0x10`       | `0x20`          | `0x10`            | `0`           |
//! | turbo    | `0x00`       | `0x20`          | `0x00`            | `0`           |
//! | custom   | `0x10`       | `0x20`          | `0x10`            | `0`           |
//!
//! The high three bits of `0x7AB` (keyboard brightness), its enable bit, the
//! trigger's shortcut bits and the clamp's strong-cooling bit are preserved:
//! changing tier must not dim the keyboard or turn strong cooling off.
//!
//! Custom is partly a software state: the firmware keeps locking the custom
//! gate back on, so a built-in tier is recognised from the clamp value while
//! the custom tier is remembered here for as long as the hardware takes to
//! agree.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rm_types::{Failure, PerfMode, Result};

pub const MODE_REGISTER: u32 = 0x7AB;
pub const TRIGGER_REGISTER: u32 = 0x767;
pub const TURBO_REGISTER: u32 = 0x45B;
pub const CLAMP_REGISTER: u32 = 0x751;
pub const CUSTOM_FLAG_REGISTER: u32 = 0x706;
pub const RAMP_REGISTER: u32 = 0x787;
/// The quiet-tier switch: bit 2 marks the silent (energy-saving) profile of
/// the working tier. Read for diagnostics; switching writes the trigger.
pub const QUIET_REGISTER: u32 = 0x7A5;
const WHITE_LED_REGISTER: u32 = 0x726;
const CAM_LED_REGISTER: u32 = 0x727;
const FAN_ISOLATION_REGISTER: u32 = 0x7C5;

/// How long a custom-tier write is trusted over what the clamp byte says.
const CUSTOM_MEMORY: Duration = Duration::from_secs(60);

static SELF_CUSTOM: AtomicBool = AtomicBool::new(false);
static LAST_WRITE_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

fn wrote_recently(window: Duration) -> bool {
    let last = LAST_WRITE_MS.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < window.as_millis() as u64
}

/// The registers as they are, for diagnostics and for deciding what to write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ModeRegisters {
    pub mode: u8,
    pub trigger: u8,
    pub clamp: u8,
    pub custom_flag: u8,
    pub turbo: u8,
    pub quiet: Option<u8>,
}

pub fn registers() -> Option<ModeRegisters> {
    let values = super::ec::read_bytes(&[
        MODE_REGISTER,
        TRIGGER_REGISTER,
        CLAMP_REGISTER,
        CUSTOM_FLAG_REGISTER,
        TURBO_REGISTER,
        QUIET_REGISTER,
    ]);
    Some(ModeRegisters {
        mode: values[0]?,
        trigger: values[1]?,
        clamp: values[2]?,
        custom_flag: values[3]?,
        turbo: values[4]?,
        quiet: values[5],
    })
}

/// Decodes the tier from the registers. The clamp byte wins over the mode
/// byte: the firmware does not always clear bit 4 of `0x7AB` when it moves
/// to silent, and reading the mode byte first reported silent as turbo.
pub fn decode(registers: &ModeRegisters) -> PerfMode {
    let clamp = registers.clamp & !0x40;
    let mut mode = match clamp & 0xF0 {
        0xA0 => PerfMode::Silent,
        0x10 => PerfMode::Balanced,
        _ if registers.mode & 0x10 != 0 => PerfMode::Balanced,
        _ => PerfMode::Turbo,
    };
    if mode != PerfMode::Custom
        && SELF_CUSTOM.load(Ordering::Relaxed)
        && wrote_recently(CUSTOM_MEMORY)
    {
        mode = PerfMode::Custom;
    }
    mode
}

/// The tier the firmware is running.
pub fn read() -> Option<PerfMode> {
    registers().map(|registers| decode(&registers))
}

/// Turns strong cooling (the clamp's bit 6) on or off without changing tier.
pub fn set_strong_cooling(on: bool) -> Result<()> {
    let registers = registers().ok_or_else(|| Failure::new("Reading the EC failed"))?;
    let target = if on {
        registers.clamp | 0x40
    } else {
        registers.clamp & !0x40
    };
    if !super::ec::write_byte(CLAMP_REGISTER, target)
        || super::ec::read_byte(CLAMP_REGISTER) != Some(target)
    {
        return Err(Failure::new("The firmware refused the fan setting"));
    }
    Ok(())
}

/// The trigger byte: submit bit 5, silent also asks for the quiet tier.
fn trigger_for(current: u8, mode: PerfMode) -> u8 {
    let quiet = if mode == PerfMode::Silent { 0x08 } else { 0x00 };
    (current & !0x08) | 0x20 | quiet
}

/// The clamp byte, keeping strong cooling as it was.
fn clamp_for(current: u8, mode: PerfMode) -> u8 {
    let tier = match mode {
        PerfMode::Silent => 0xA0,
        PerfMode::Balanced | PerfMode::Custom => 0x10,
        PerfMode::Turbo => 0x00,
    };
    tier | (current & 0x40)
}

/// The mode byte: bit 4 selects the render tier, everything else is kept.
fn mode_for(current: u8, mode: PerfMode) -> u8 {
    let render = if matches!(mode, PerfMode::Balanced | PerfMode::Custom) {
        0x10
    } else {
        0x00
    };
    (current & 0xE0) | (render & 0x1E) | (current & 0x01)
}

fn ramp_for(mode: PerfMode) -> u8 {
    match mode {
        PerfMode::Custom => 0x81,
        PerfMode::Balanced => 0x00,
        _ => 0x83,
    }
}

fn write_flag(address: u32, set: bool, bit: u8) -> bool {
    let Some(current) = super::ec::read_byte(address) else {
        return true; // an unreadable optional bit is not a failed switch
    };
    let want = if set { current | bit } else { current & !bit };
    if want == current {
        return true;
    }
    super::ec::write_byte(address, want)
        && super::ec::read_byte(address).is_some_and(|v| v & bit == want & bit)
}

/// Switches tier. Returns once the firmware has been read back in the new
/// state; a value it refused is an error, not a silent no-op.
pub fn set(mode: PerfMode) -> Result<()> {
    let current = registers().ok_or_else(|| Failure::new("The EC driver is not available"))?;
    let custom = mode == PerfMode::Custom;
    let mode_byte = mode_for(current.mode, mode);
    let trigger = trigger_for(current.trigger, mode);
    let clamp = clamp_for(current.clamp, mode);

    // The custom tier also isolates its fan curve and lights the white LED;
    // a built-in tier has to give all three back.
    let _ = write_flag(WHITE_LED_REGISTER, custom, 0x80);
    let _ = write_flag(CAM_LED_REGISTER, custom, 0x40);
    let _ = write_flag(FAN_ISOLATION_REGISTER, custom, 0x80);

    // Entering custom has to be announced before the trigger: the firmware
    // latches the gate only if it was on when the trigger landed.
    if custom && !super::ec::write_byte(CUSTOM_FLAG_REGISTER, 0x41) {
        return Err(Failure::new("Writing the custom gate failed"));
    }

    if !super::ec::write_byte(CLAMP_REGISTER, clamp) {
        return Err(Failure::new("Writing the fan tier failed"));
    }
    if !super::ec::write_byte(RAMP_REGISTER, ramp_for(mode)) {
        return Err(Failure::new("Writing the fan ramp failed"));
    }
    if !super::ec::write_byte(MODE_REGISTER, mode_byte) {
        return Err(Failure::new("Writing the mode byte failed"));
    }
    if !super::ec::write_byte(TRIGGER_REGISTER, trigger) {
        return Err(Failure::new("Writing the mode trigger failed"));
    }
    if !super::ec::write_byte(TURBO_REGISTER, u8::from(mode == PerfMode::Silent)) {
        return Err(Failure::new("Writing the turbo flag failed"));
    }

    // A built-in tier gives the custom gate back: the firmware latches it on
    // again after a trigger write, so clear it once more and verify.
    if !custom {
        for _ in 0..3 {
            if super::ec::read_byte(CUSTOM_FLAG_REGISTER).is_none_or(|flag| flag & 0x3F == 0) {
                break;
            }
            let _ = super::ec::write_byte(CUSTOM_FLAG_REGISTER, 0x40);
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    let after = registers().ok_or_else(|| Failure::new("Reading the EC back failed"))?;
    let mode_ok = after.mode & 0x1E == mode_byte & 0x1E;
    let trigger_ok = after.trigger == trigger;
    let clamp_ok = after.clamp == clamp;
    if !(mode_ok && trigger_ok && clamp_ok) {
        return Err(Failure::with_args(
            "The firmware did not accept the mode (mode 0x%{0}, trigger 0x%{1}, fan 0x%{2})",
            vec![
                format!("{:02X}", after.mode),
                format!("{:02X}", after.trigger),
                format!("{:02X}", after.clamp),
            ],
        ));
    }

    SELF_CUSTOM.store(custom, Ordering::Relaxed);
    LAST_WRITE_MS.store(now_ms(), Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registers_with(mode: u8, trigger: u8, clamp: u8, custom: u8, turbo: u8) -> ModeRegisters {
        ModeRegisters {
            mode,
            trigger,
            clamp,
            custom_flag: custom,
            turbo,
            quiet: None,
        }
    }

    #[test]
    fn the_clamp_byte_decides_the_tier() {
        // Silent with the stale mode bit the firmware leaves behind.
        assert_eq!(
            decode(&registers_with(0x10, 0x28, 0xA0, 0x00, 1)),
            PerfMode::Silent
        );
        assert_eq!(
            decode(&registers_with(0x10, 0x20, 0x10, 0x40, 0)),
            PerfMode::Balanced
        );
        assert_eq!(
            decode(&registers_with(0x00, 0x20, 0x00, 0x40, 0)),
            PerfMode::Turbo
        );
        // Strong cooling is not part of the tier.
        assert_eq!(
            decode(&registers_with(0x10, 0x20, 0x50, 0x40, 0)),
            PerfMode::Balanced
        );
    }

    #[test]
    fn writes_preserve_the_bits_they_do_not_own() {
        assert_eq!(mode_for(0xA1, PerfMode::Balanced), 0xB1);
        assert_eq!(mode_for(0xA1, PerfMode::Turbo), 0xA1);
        assert_eq!(clamp_for(0x40, PerfMode::Silent), 0xE0);
        assert_eq!(clamp_for(0x40, PerfMode::Balanced), 0x50);
        assert_eq!(trigger_for(0x03, PerfMode::Silent), 0x2B);
        assert_eq!(trigger_for(0x28, PerfMode::Balanced), 0x20);
    }

    #[test]
    fn the_live_tier_decodes_to_one_of_the_four() {
        let Some(registers) = registers() else {
            eprintln!("EC driver not available on this machine; skipping");
            return;
        };
        let mode = decode(&registers);
        assert!(PerfMode::from_visual(mode.visual()).is_some());
    }
}
