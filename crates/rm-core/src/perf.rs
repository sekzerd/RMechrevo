//! Performance-mode switching through the EC.
//!
//! A tier is a combination of bytes written in a fixed order and read back to
//! verify:
//!
//! | tier     | mode `0x7AB` | trigger `0x767` | fan clamp `0x751` | ramp `0x787` | turbo `0x45B` |
//! |----------|--------------|-----------------|-------------------|--------------|---------------|
//! | balanced | `0x00`       | `0x20`          | `0x20`            | `0x83`       | `0`           |
//! | turbo    | `0x10`       | `0x20`          | `0x30`            | `0x00`       | `0`           |
//! | silent   | `0x00`       | `0x28`          | `0xA0`            | `0x83`       | `0`           |
//! | custom   | `0x10`       | `0x20`          | `0x30`            | `0x81`       | `0`           |
//!
//! The clamp values are the ones this firmware writes for itself: pressing the
//! machine's performance/fan key moves `0x751` through `0x30` (performance),
//! `0x20` (standard) and `0xA0` (quiet), and it never touches `0x7AB`, `0x767`
//! or `0x787` at all. The render bit (`0x7AB` bit 4) is what drives the mode
//! lamp, so turbo and custom set it and balanced/silent clear it.
//!
//! **The clamp byte is the switch that works on this board.** Measured with the
//! load running inside an elevated process (a load started from an agent's job
//! object only gets a fraction of the CPU and hides every difference): under the
//! same 24-thread load the clamp values above move the CPU fan from 49 %
//! (`0x20`) to 75 % (`0x30`) — the firmware's own fan table follows the write.
//! The mode bit is the lamp. The CPU *power* limit is a separate channel: `0x751`
//! does not change it, the EC's three tier tables (`tier_watts`) are only names
//! the firmware never applies, and the real value lives in `MSR 0x610`, which
//! needs PawnIO (the custom tier is what writes it, see `apply_tier_watts`).
//!
//! `release_mode_key` matters as much as anything written here: with the
//! AP-present bit set the firmware hands the performance key to user space and
//! the key — the only control the firmware itself obeys — does nothing at all.
//!
//! The high three bits of `0x7AB` (keyboard brightness), its enable bit, the
//! trigger's shortcut bits and the clamp's strong-cooling bit are preserved:
//! writing a tier must not dim the keyboard or turn strong cooling off.
//!
//! Custom is partly a software state: the firmware keeps locking the custom
//! gate back on, so a built-in tier is recognised from the clamp value while
//! the custom tier is remembered here for as long as the hardware takes to
//! agree.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rm_types::{Failure, PerfMode, PowerLimits, Result};

pub const MODE_REGISTER: u32 = 0x7AB;
pub const TRIGGER_REGISTER: u32 = 0x767;
pub const TURBO_REGISTER: u32 = 0x45B;
pub const CLAMP_REGISTER: u32 = 0x751;
pub const CUSTOM_FLAG_REGISTER: u32 = 0x706;
pub const RAMP_REGISTER: u32 = 0x787;
/// The quiet-tier switch: bit 2 marks the silent (energy-saving) profile of
/// the working tier. Read for diagnostics; switching writes the trigger.
pub const QUIET_REGISTER: u32 = 0x7A5;
/// The performance key's AP-present bit: with bit 0 set the firmware stops
/// consuming the key itself and only reports it as an ACPI event, which leaves
/// the key dead in front of any console that does not listen for it.
pub const MODE_KEY_REGISTER: u32 = 0x741;
const MODE_KEY_AP_BIT: u8 = 0x01;
const WHITE_LED_REGISTER: u32 = 0x726;
const CAM_LED_REGISTER: u32 = 0x727;
const FAN_ISOLATION_REGISTER: u32 = 0x7C5;

/// Clamp values the firmware itself uses for each tier.
const CLAMP_BALANCED: u8 = 0x20;
const CLAMP_TURBO: u8 = 0x30;
const CLAMP_SILENT: u8 = 0xA0;
/// The render clamp older firmware used; still decoded as turbo.
const CLAMP_LEGACY_RENDER: u8 = 0x10;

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

/// Decodes the tier the firmware is running. The clamp byte wins over the mode
/// byte, and it has to be read as a whole byte, not a nibble: the firmware
/// encodes the three tiers as `0x30` (performance), `0x20` (standard) and
/// `0xA0` (quiet), all with the high nibble clear except quiet. The mode bit is
/// only a fallback — the firmware does not maintain it when it switches tiers.
pub fn decode(registers: &ModeRegisters) -> PerfMode {
    let clamp = registers.clamp & !0x40;
    let mut mode = match clamp {
        CLAMP_SILENT => PerfMode::Silent,
        CLAMP_TURBO | CLAMP_LEGACY_RENDER => PerfMode::Turbo,
        CLAMP_BALANCED => PerfMode::Balanced,
        _ if registers.mode & 0x10 != 0 => PerfMode::Turbo,
        _ => PerfMode::Balanced,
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

/// The clamp byte, keeping strong cooling as it was. These are the values the
/// firmware writes for itself: `0x30` performance, `0x20` standard, `0xA0`
/// quiet.
fn clamp_for(current: u8, mode: PerfMode) -> u8 {
    let tier = match mode {
        PerfMode::Silent => CLAMP_SILENT,
        PerfMode::Turbo | PerfMode::Custom => CLAMP_TURBO,
        PerfMode::Balanced => CLAMP_BALANCED,
    };
    tier | (current & 0x40)
}

/// Hands the performance key back to the firmware.
///
/// While bit 0 of `0x741` (the AP-present bit) is set, the firmware stops
/// switching tiers on its own and only reports the key as an ACPI event; a
/// console that does not listen leaves the machine stuck in whatever tier it
/// was in, with the key apparently dead. Clearing the bit is what the original
/// console does (`GcuEcExperimental.RestoreApBit`) and it is the only way this
/// board's tier changes at all — the EC registers are a read-back mirror.
///
/// Returns `Ok(true)` when the bit was set and is now clear.
pub fn release_mode_key() -> Result<bool> {
    let current = super::ec::read_byte(MODE_KEY_REGISTER)
        .ok_or_else(|| Failure::new("Reading the EC failed"))?;
    if current & MODE_KEY_AP_BIT == 0 {
        return Ok(false);
    }
    let target = current & !MODE_KEY_AP_BIT;
    if !super::ec::write_byte(MODE_KEY_REGISTER, target)
        || super::ec::read_byte(MODE_KEY_REGISTER).is_none_or(|v| v & MODE_KEY_AP_BIT != 0)
    {
        return Err(Failure::new("The firmware refused the mode-key hand-back"));
    }
    Ok(true)
}

/// The mode byte: bit 4 selects the render tier, everything else is kept.
/// Balanced must clear it — the firmware lights the turbo lamp from it.
fn mode_for(current: u8, mode: PerfMode) -> u8 {
    let render = if matches!(mode, PerfMode::Turbo | PerfMode::Custom) {
        0x10
    } else {
        0x00
    };
    (current & 0xE0) | (render & 0x1E) | (current & 0x01)
}

fn ramp_for(mode: PerfMode) -> u8 {
    match mode {
        PerfMode::Custom => 0x81,
        PerfMode::Turbo => 0x00,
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

/// The package power limit the EC stores for each built-in tier: PL1 at the
/// first address, PL2 next to it. These are the firmware's own numbers (the
/// original console seeds a mode's wattage from the same table), and on this
/// board nothing else applies them — the tier bytes only move the lamp.
const TIER_WATTS: [(PerfMode, [u32; 3]); 3] = [
    (PerfMode::Balanced, [1840, 1841, 1842]),
    (PerfMode::Silent, [1844, 1845, 1846]),
    (PerfMode::Turbo, [1959, 1960, 1961]),
];

/// The addresses of a built-in tier's table: PL1, PL2, PL4, then a fourth byte.
fn tier_addresses(mode: PerfMode) -> Option<[u32; 3]> {
    TIER_WATTS
        .iter()
        .find(|(tier, _)| *tier == mode)
        .map(|(_, addresses)| *addresses)
}

/// The tier's own PL1/PL2, or the custom slots for the custom tier.
pub fn tier_watts(mode: PerfMode) -> Option<(u8, u8)> {
    if mode == PerfMode::Custom {
        let values =
            super::ec::read_bytes(&[super::limits::PL1_REGISTER, super::limits::PL2_REGISTER]);
        let pl1 = values[0].filter(|value| *value != 0)?;
        let pl2 = values[1].filter(|value| *value != 0)?;
        return Some((pl1, pl2));
    }
    let addresses = tier_addresses(mode)?;
    let values = super::ec::read_bytes(&addresses);
    let pl1 = values[0].filter(|value| *value != 0)?;
    let pl2 = values[1].filter(|value| *value != 0)?;
    Some((pl1, pl2))
}

/// Every limit of one tier, as the firmware has it: the built-in tiers from
/// their own table, the custom tier from the slots it writes. A byte the EC
/// does not hold is `None`, as in [`super::limits::read`].
pub fn tier_limits(mode: PerfMode) -> PowerLimits {
    if mode == PerfMode::Custom {
        return super::limits::read();
    }
    let Some(addresses) = tier_addresses(mode) else {
        return PowerLimits::default();
    };
    let values = super::ec::read_bytes(&addresses);
    PowerLimits {
        pl1: values[0].filter(|value| *value != 0),
        pl2: values[1].filter(|value| *value != 0),
        pl4: values[2].filter(|value| *value != 0),
    }
}

/// Hands the tier's wattage to the CPU's own package power limit, when PawnIO
/// can be reached. Only the custom tier does this: on this firmware the
/// built-in tiers are the fan table (the clamp byte) and nothing else, and the
/// wattage a built-in tier is *named* with (`tier_watts`) is not what the
/// machine runs at — the original console routes power-limit writes through the
/// custom profile too.
fn apply_tier_watts(mode: PerfMode) {
    if mode != PerfMode::Custom || !super::pawnio::available() {
        return;
    }
    if let Some((pl1, pl2)) = tier_watts(mode) {
        let _ = super::pawnio::set_pkg_power_limit(Some(pl1), Some(pl2));
    }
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
    // The CPU's own limit is a separate channel; only PawnIO can reach it.
    apply_tier_watts(mode);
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
        // The three values the firmware writes for itself.
        assert_eq!(
            decode(&registers_with(0x10, 0x00, 0x30, 0x40, 0)),
            PerfMode::Turbo
        );
        assert_eq!(
            decode(&registers_with(0x10, 0x00, 0x20, 0x40, 0)),
            PerfMode::Balanced
        );
        assert_eq!(
            decode(&registers_with(0x10, 0x00, 0xA0, 0x40, 0)),
            PerfMode::Silent
        );
        // Older firmware's render clamp still reads as turbo.
        assert_eq!(
            decode(&registers_with(0x10, 0x20, 0x10, 0x40, 0)),
            PerfMode::Turbo
        );
        // The mode bit is only a fallback for clamps we have never seen.
        assert_eq!(
            decode(&registers_with(0x10, 0x20, 0x00, 0x40, 0)),
            PerfMode::Turbo
        );
        assert_eq!(
            decode(&registers_with(0x00, 0x20, 0x00, 0x40, 0)),
            PerfMode::Balanced
        );
        // Strong cooling is not part of the tier.
        assert_eq!(
            decode(&registers_with(0x10, 0x20, 0x70, 0x40, 0)),
            PerfMode::Turbo
        );
        assert_eq!(
            decode(&registers_with(0x10, 0x20, 0x60, 0x40, 0)),
            PerfMode::Balanced
        );
    }

    #[test]
    fn a_built_in_tier_reads_its_own_table() {
        // The three tiers keep their own PL1/PL2/PL4 bytes; the dashboard shows
        // the current tier's, so a shared table would show the same numbers
        // whichever tier is selected. Skips itself where the EC is unreachable.
        let Some(turbo) = tier_limits(PerfMode::Turbo).pl1 else {
            eprintln!("no tier table on this machine right now; skipping");
            return;
        };
        let silent = tier_limits(PerfMode::Silent).pl1;
        assert!(
            silent.is_some(),
            "silent has no PL1 while turbo has {turbo}"
        );
        assert_ne!(turbo, silent.unwrap_or(turbo), "the tiers share one table");
        // PL4 comes from the table's third byte, not from PL2.
        assert!(tier_limits(PerfMode::Turbo).pl4.is_some());
    }

    #[test]
    fn writes_preserve_the_bits_they_do_not_own() {
        assert_eq!(mode_for(0xA1, PerfMode::Balanced), 0xA1);
        assert_eq!(mode_for(0xA1, PerfMode::Turbo), 0xB1);
        assert_eq!(clamp_for(0x40, PerfMode::Silent), 0xE0);
        assert_eq!(clamp_for(0x40, PerfMode::Balanced), 0x60);
        assert_eq!(clamp_for(0x40, PerfMode::Turbo), 0x70);
        assert_eq!(trigger_for(0x03, PerfMode::Silent), 0x2B);
        assert_eq!(trigger_for(0x28, PerfMode::Balanced), 0x20);
    }

    #[test]
    fn balanced_and_turbo_write_opposite_bytes() {
        // The two tiers must never share a byte: a swap here shows up on the
        // machine as the turbo lamp lighting for balanced and a balanced fan
        // curve for turbo.
        for tier in [CLAMP_REGISTER, RAMP_REGISTER] {
            let balanced = match tier {
                CLAMP_REGISTER => clamp_for(0x00, PerfMode::Balanced),
                _ => ramp_for(PerfMode::Balanced),
            };
            let turbo = match tier {
                CLAMP_REGISTER => clamp_for(0x00, PerfMode::Turbo),
                _ => ramp_for(PerfMode::Turbo),
            };
            assert_ne!(balanced, turbo, "tier register 0x{tier:X} is shared");
        }
        assert_ne!(
            mode_for(0x00, PerfMode::Balanced),
            mode_for(0x00, PerfMode::Turbo)
        );
        // Turbo is the render tier: the lamp is lit from the mode bit.
        assert_eq!(mode_for(0x00, PerfMode::Turbo) & 0x10, 0x10);
        assert_eq!(mode_for(0x00, PerfMode::Balanced) & 0x10, 0x00);
        assert_eq!(mode_for(0x00, PerfMode::Custom) & 0x10, 0x10);
    }

    #[test]
    fn a_written_tier_decodes_back_to_itself() {
        // What `set` writes must decode to the tier it wrote, or the page
        // flickers between two tiers on every poll.
        for tier in [PerfMode::Balanced, PerfMode::Turbo, PerfMode::Silent] {
            let mode = mode_for(0x00, tier);
            let clamp = clamp_for(0x00, tier);
            assert_eq!(
                decode(&registers_with(mode, 0x20, clamp, 0x40, 0)),
                tier,
                "round trip broke for {tier:?}"
            );
        }
        // Custom shares the render bytes with turbo and is only recognised from
        // the gate, which `set` also writes.
        assert_eq!(
            clamp_for(0x00, PerfMode::Custom),
            clamp_for(0x00, PerfMode::Turbo)
        );
    }

    #[test]
    fn the_mode_key_register_is_readable() {
        let Some(value) = super::super::ec::read_byte(MODE_KEY_REGISTER) else {
            eprintln!("EC driver not available on this machine; skipping");
            return;
        };
        // Read-only: report the AP bit rather than writing it, so a test run
        // cannot switch a working key over to the ACPI-notify path.
        eprintln!(
            "0x{MODE_KEY_REGISTER:03X} = 0x{value:02X} (AP bit {})",
            if value & MODE_KEY_AP_BIT != 0 {
                "set"
            } else {
                "clear"
            }
        );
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
