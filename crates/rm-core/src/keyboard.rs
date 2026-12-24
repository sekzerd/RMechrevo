//! The keyboard backlight, driven through the EC.
//!
//! The port of `EcKeyboardLight` and `NucKeyboardLighting` from the original
//! app (`E:\Code\CS\L-Mechrevo`). One single-zone keyboard, no per-key zones:
//! the firmware owns the effect, so this module only writes the switch, the
//! brightness step, one colour and which of the three effects runs.
//!
//! | register | meaning |
//! |----------|---------|
//! | `0x766` | capability byte; bit 2 marks a single-zone RGB keyboard |
//! | `0x78C` | bit 1 = power disabled, bits 4..=7 = level plus the update bit |
//! | `0x769..=0x76B` | red, green, blue, `0..=50` each |
//! | `0x7C5` | low three bits: the breathing colour code, `0` = not breathing |
//! | `0x767` | bit 5 = latch, bit 7 = hardware rainbow, the rest is other channels' |
//!
//! Two rules from the original matter and are kept: switching the light on has
//! to set the update bit (`0x10`) together with the level, or the firmware
//! ignores the write; and `0x767` is shared with the quick switches and the USB
//! charge pulse, so only bits 5 and 7 may change — everything else is read back
//! and written through untouched.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rm_types::{
    Failure, KEYBOARD_MAX_CHANNEL, KEYBOARD_MAX_LEVEL, KeyboardEffect, KeyboardState, Result,
};

/// Capability byte; bit 2 is the single-zone RGB keyboard.
const SUPPORT_REGISTER: u32 = 0x766;
const SINGLE_ZONE_BIT: u8 = 0x04;

/// The switch, the brightness step and the update bit.
const POWER_REGISTER: u32 = 0x78C;
const POWER_DISABLED: u8 = 0x02;
/// Writing a level without this bit is accepted by the EC and ignored by the
/// firmware, so the light never changes.
const LEVEL_UPDATE: u8 = 0x10;

const RED_REGISTER: u32 = 0x769;
const GREEN_REGISTER: u32 = 0x76A;
const BLUE_REGISTER: u32 = 0x76B;

/// The breathing colour code in the low three bits; bit 7 belongs to the fan
/// isolation and is preserved.
const CONTROL_REGISTER: u32 = 0x7C5;
const BREATHING_MASK: u8 = 0x07;

/// The latch byte shared with the quick switches, the logo light and the USB
/// charge pulse.
const TRIGGER_REGISTER: u32 = 0x767;
const LATCH: u8 = 0x20;
const RAINBOW: u8 = 0x80;
/// Bits this module must never touch: the quick-switch command bit, the two
/// vendor bits (writing them turns strong cooling on) and the USB pulse.
const SHARED_BITS: u8 = 0x17;

/// The firmware settles a latch in 10 ms when it takes it; give it a moment
/// before judging, and a little more after the write for the level to land.
const SETTLE: Duration = Duration::from_millis(30);

/// The seven colours the firmware can breathe, by its own code.
const BREATHING_COLOURS: [(u8, (u8, u8, u8)); 7] = [
    (1, (255, 255, 255)),
    (2, (255, 0, 0)),
    (3, (0, 255, 0)),
    (4, (0, 0, 255)),
    (5, (255, 255, 0)),
    (6, (136, 0, 255)),
    (7, (0, 255, 255)),
];

/* ------------------------------------------------------------- decoding */

/// The brightness step a `0x78C` reading holds: the step lives in bits 4..=7
/// together with the update bit, so both `0x30` and `0x20` are step 1.
fn level_of(value: u8) -> u8 {
    match value >> 4 {
        0x02 | 0x03 => 1,
        0x04 | 0x05 => 2,
        0x06 | 0x07 => 3,
        0x08 | 0x09 => 4,
        _ => 0,
    }
}

/// The bits a step needs in the high nibble, update bit included.
fn level_bits(level: u8) -> u8 {
    match level {
        0 => 0x00,
        1 => 0x30,
        2 => 0x50,
        3 => 0x70,
        _ => 0x90,
    }
}

/// An 8-bit colour channel as the EC's `0..=50` range: a channel that is on
/// never rounds down to zero, or a dim colour would switch the light off.
fn scaled(value: u8) -> u8 {
    if value == 0 {
        return 0;
    }
    ((u32::from(value) * u32::from(KEYBOARD_MAX_CHANNEL)) / 255)
        .clamp(1, u32::from(KEYBOARD_MAX_CHANNEL)) as u8
}

/// The colour the EC should hold for a picked `0xRRGGBB`.
///
/// White is special: the firmware reads `50/50/50` as pure white and renders
/// it harshly, so the original app sends `50/40/40` instead.
fn ec_colour(red: u8, green: u8, blue: u8) -> (u8, u8, u8) {
    if red == 255 && green == 255 && blue == 255 {
        return (KEYBOARD_MAX_CHANNEL, 40, 40);
    }
    (scaled(red), scaled(green), scaled(blue))
}

/// The firmware's breathing code closest to a colour.
fn breathing_code(red: u8, green: u8, blue: u8) -> u8 {
    let mut best = 1u8;
    let mut best_distance = u32::MAX;
    for (code, colour) in BREATHING_COLOURS {
        let dr = i32::from(red) - i32::from(colour.0);
        let dg = i32::from(green) - i32::from(colour.1);
        let db = i32::from(blue) - i32::from(colour.2);
        let distance = (dr * dr + dg * dg + db * db) as u32;
        if distance < best_distance {
            best_distance = distance;
            best = code;
        }
    }
    best
}

/// The trigger byte after setting `set` and clearing `clear`: bits of the
/// other channels keep whatever they had.
fn compose(current: u8, set: u8, clear: u8) -> u8 {
    let theirs = current & SHARED_BITS;
    let ours = (current | set) & !clear & !SHARED_BITS;
    theirs | ours
}

/* --------------------------------------------------------------- reading */

/// Whether this machine's EC exposes a single-zone keyboard.
pub fn available() -> bool {
    super::ec::read_byte(SUPPORT_REGISTER).is_some_and(|value| value & SINGLE_ZONE_BIT != 0)
}

/// The light as the EC holds it; `None` when the registers cannot be read.
pub fn state() -> Option<KeyboardState> {
    let values = super::ec::read_bytes(&[
        POWER_REGISTER,
        RED_REGISTER,
        GREEN_REGISTER,
        BLUE_REGISTER,
        CONTROL_REGISTER,
        TRIGGER_REGISTER,
    ]);
    let power = values[0]?;
    let level = level_of(power);
    let effect = if values[5]? & RAINBOW != 0 {
        KeyboardEffect::Rainbow
    } else if values[4].is_some_and(|control| control & BREATHING_MASK != 0) {
        KeyboardEffect::Breathing
    } else {
        KeyboardEffect::Solid
    };
    Some(KeyboardState {
        on: power & POWER_DISABLED == 0 && level > 0,
        level,
        red: values[1].unwrap_or(0),
        green: values[2].unwrap_or(0),
        blue: values[3].unwrap_or(0),
        effect,
    })
}

/* --------------------------------------------------------------- writing */

fn write_power(target: u8) -> Result<()> {
    if !super::ec::write_byte(POWER_REGISTER, target) {
        return Err(Failure::new("Writing the keyboard backlight failed"));
    }
    for _ in 0..20 {
        match super::ec::read_byte(POWER_REGISTER) {
            Some(read) if read & !LEVEL_UPDATE == target & !LEVEL_UPDATE => return Ok(()),
            Some(_) => std::thread::sleep(Duration::from_millis(10)),
            None => return Err(Failure::new("Reading the keyboard backlight back failed")),
        }
    }
    let seen = super::ec::read_byte(POWER_REGISTER).unwrap_or(0);
    Err(Failure::with_args(
        "The firmware kept brightness step %{0} instead of %{1}",
        vec![level_of(seen).to_string(), level_of(target).to_string()],
    ))
}

/// Read-modify-write of the shared latch byte: sets `set`, clears `clear` and
/// leaves every other channel's bit alone.
fn latch(set: u8, clear: u8) -> Result<()> {
    let current = super::ec::read_byte(TRIGGER_REGISTER)
        .ok_or_else(|| Failure::new("Reading the keyboard latch failed"))?;
    let next = compose(current, set, clear);
    if next == current {
        return Ok(());
    }
    if !super::ec::write_byte(TRIGGER_REGISTER, next) {
        return Err(Failure::new("Writing the keyboard latch failed"));
    }
    Ok(())
}

fn write_colour(red: u8, green: u8, blue: u8) -> Result<()> {
    for (register, value) in [
        (RED_REGISTER, red),
        (GREEN_REGISTER, green),
        (BLUE_REGISTER, blue),
    ] {
        if !super::ec::write_byte(register, value) {
            return Err(Failure::new("Writing the keyboard colour failed"));
        }
    }
    let values = super::ec::read_bytes(&[RED_REGISTER, GREEN_REGISTER, BLUE_REGISTER]);
    if values[0] != Some(red) || values[1] != Some(green) || values[2] != Some(blue) {
        return Err(Failure::with_args(
            "The firmware kept colour %{0}/%{1}/%{2} instead of %{3}/%{4}/%{5}",
            vec![
                values[0].unwrap_or(0).to_string(),
                values[1].unwrap_or(0).to_string(),
                values[2].unwrap_or(0).to_string(),
                red.to_string(),
                green.to_string(),
                blue.to_string(),
            ],
        ));
    }
    Ok(())
}

fn clear_breathing() -> Result<()> {
    let current = super::ec::read_byte(CONTROL_REGISTER)
        .ok_or_else(|| Failure::new("Reading the keyboard effect failed"))?;
    if current & BREATHING_MASK == 0 {
        return Ok(());
    }
    if !super::ec::write_byte(CONTROL_REGISTER, current & !BREATHING_MASK) {
        return Err(Failure::new("Clearing the breathing effect failed"));
    }
    Ok(())
}

fn set_breathing(code: u8) -> Result<()> {
    let current = super::ec::read_byte(CONTROL_REGISTER)
        .ok_or_else(|| Failure::new("Reading the keyboard effect failed"))?;
    let target = (current & !BREATHING_MASK) | (code & BREATHING_MASK);
    if !super::ec::write_byte(CONTROL_REGISTER, target) {
        return Err(Failure::new("Writing the breathing colour failed"));
    }
    let after = super::ec::read_byte(CONTROL_REGISTER).unwrap_or(0);
    if after & BREATHING_MASK != target & BREATHING_MASK {
        return Err(Failure::with_args(
            "The firmware kept breathing colour %{0} instead of %{1}",
            vec![
                (after & BREATHING_MASK).to_string(),
                (target & BREATHING_MASK).to_string(),
            ],
        ));
    }
    Ok(())
}

fn switch_off() -> Result<()> {
    // Off is the power-disable bit plus level 0; the other low bits (the white
    // mode bit among them) stay as they are.
    let current = super::ec::read_byte(POWER_REGISTER)
        .ok_or_else(|| Failure::new("Reading the keyboard backlight failed"))?;
    write_power((current & 0x0D) | POWER_DISABLED | LEVEL_UPDATE)?;
    latch(0, RAINBOW)?;
    clear_breathing()?;
    write_colour(0, 0, 0)?;
    Ok(())
}

/// Switches the light on at `level` with `effect` and `colour` (`0xRRGGBB`).
///
/// Every register the light needs is written and read back; the latch is a
/// pulse the firmware swallows, so it is written last and not verified.
pub fn apply(enabled: bool, level: u8, effect: KeyboardEffect, colour: (u8, u8, u8)) -> Result<()> {
    if !available() {
        return Err(Failure::new(
            "This machine's EC exposes no keyboard lighting channel",
        ));
    }
    stop_cycle();
    if !enabled || level == 0 {
        return switch_off();
    }
    let level = level.min(KEYBOARD_MAX_LEVEL);
    let current = super::ec::read_byte(POWER_REGISTER)
        .ok_or_else(|| Failure::new("Reading the keyboard backlight failed"))?;
    // On is the level bits plus the update bit, with the power-disable bit and
    // the single-colour white bit cleared — leaving that one set was the
    // original app's "the light never comes back after being switched off".
    write_power((current & 0x0C) | level_bits(level))?;
    std::thread::sleep(SETTLE);

    let (red, green, blue) = ec_colour(colour.0, colour.1, colour.2);
    match effect {
        KeyboardEffect::Rainbow => {
            clear_breathing()?;
            // The rainbow needs a non-zero seed colour and both the latch and
            // its own bit; the colour channels are left at the firmware's seed
            // because the rainbow ignores them.
            write_colour(KEYBOARD_MAX_CHANNEL, 40, 40)?;
            latch(LATCH | RAINBOW, 0)?;
        }
        KeyboardEffect::Breathing => {
            set_breathing(breathing_code(colour.0, colour.1, colour.2))?;
            // Breathing still needs the latch, with the rainbow bit off.
            latch(LATCH, RAINBOW)?;
        }
        KeyboardEffect::Solid => {
            latch(0, RAINBOW)?;
            clear_breathing()?;
            write_colour(red, green, blue)?;
            latch(LATCH, 0)?;
        }
    }

    // The switch is the durable state; the latch above is only the commit.
    let after = state().ok_or_else(|| Failure::new("Reading the keyboard light back failed"))?;
    if !after.on || after.level != level {
        return Err(Failure::with_args(
            "The firmware reports step %{0} instead of %{1}",
            vec![after.level.to_string(), level.to_string()],
        ));
    }
    Ok(())
}

/* -------------------------------------------------------------- carousel */

/// The eight speed steps the original app offers, slowest first: each value is
/// the gap between two frames in milliseconds.
pub const CYCLE_INTERVALS_MS: [u64; 8] = [1421, 1267, 1112, 958, 804, 649, 495, 341];

/// The colours the carousel walks when the page hands it its own list: the
/// same eight swatches the lighting page offers.
pub const CYCLE_COLOURS: [(u8, u8, u8); 8] = [
    (255, 255, 255),
    (255, 59, 48),
    (255, 149, 0),
    (255, 214, 10),
    (48, 209, 88),
    (50, 215, 227),
    (47, 107, 255),
    (155, 77, 255),
];

/// One generation per start, so a thread that is on its way out never clears
/// the flag of the carousel that replaced it.
struct Cycle {
    generation: u64,
    stop: Option<Arc<AtomicBool>>,
}

static CYCLE: Mutex<Cycle> = Mutex::new(Cycle {
    generation: 0,
    stop: None,
});
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether the software carousel is running.
pub fn cycling() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// Stops the carousel; the thread notices at its next frame. Never blocks the
/// caller, so pressing a colour or switching the light off stays instant.
pub fn stop_cycle() {
    let mut cycle = CYCLE.lock().unwrap_or_else(|error| error.into_inner());
    cycle.generation = cycle.generation.wrapping_add(1);
    if let Some(stop) = cycle.stop.take() {
        stop.store(true, Ordering::SeqCst);
    }
    RUNNING.store(false, Ordering::SeqCst);
}

/// Starts the software carousel: one colour per frame, the firmware only ever
/// sees a colour and a latch. `speed` is `1..=8` (`CYCLE_INTERVALS_MS`).
///
/// The loop stops itself when the light is switched off from the keyboard
/// (two reads in a row must agree, so one bad read cannot end it) and when the
/// capability bit drops, which means the EC is no longer a single-zone keyboard.
pub fn start_cycle(colours: &[(u8, u8, u8)], speed: u8) -> Result<()> {
    if !available() {
        return Err(Failure::new(
            "This machine's EC exposes no keyboard lighting channel",
        ));
    }
    if state().is_none_or(|state| state.level == 0) {
        return Err(Failure::new(
            "Switch the keyboard light on before starting the carousel",
        ));
    }
    let interval = CYCLE_INTERVALS_MS[usize::from(speed.clamp(1, 8)) - 1];
    let colours = if colours.is_empty() {
        CYCLE_COLOURS.to_vec()
    } else {
        colours.to_vec()
    };
    stop_cycle();
    let stop = Arc::new(AtomicBool::new(false));
    let generation = {
        let mut cycle = CYCLE.lock().unwrap_or_else(|error| error.into_inner());
        cycle.generation = cycle.generation.wrapping_add(1);
        cycle.stop = Some(Arc::clone(&stop));
        cycle.generation
    };
    RUNNING.store(true, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut frames = 0u64;
        let mut index = 0usize;
        loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let dark = state().is_none_or(|state| state.level == 0)
                && state().is_none_or(|state| state.level == 0);
            if dark {
                break;
            }
            let (red, green, blue) = colours[index];
            let (red, green, blue) = ec_colour(red, green, blue);
            if write_colour(red, green, blue).is_err() || latch(LATCH, 0).is_err() {
                break;
            }
            index = (index + 1) % colours.len();
            frames += 1;
            if frames.is_multiple_of(40) && !available() {
                break;
            }
            std::thread::sleep(Duration::from_millis(interval));
        }
        let mut cycle = CYCLE.lock().unwrap_or_else(|error| error.into_inner());
        if cycle.generation == generation {
            cycle.stop = None;
            RUNNING.store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_step_survives_the_update_bit() {
        // Both readings are step 1: the firmware clears the update bit itself.
        assert_eq!(level_of(0x30), 1);
        assert_eq!(level_of(0x20), 1);
        assert_eq!(level_of(0x50), 2);
        assert_eq!(level_of(0x40), 2);
        assert_eq!(level_of(0x90), 4);
        assert_eq!(level_of(0x80), 4);
        // Power disabled with no step is off.
        assert_eq!(level_of(0x12), 0);
        assert_eq!(level_of(0x02), 0);
        assert_eq!(level_of(0x00), 0);
    }

    #[test]
    fn every_step_round_trips() {
        for level in 1..=KEYBOARD_MAX_LEVEL {
            assert_eq!(level_of(level_bits(level)), level, "step {level}");
            assert_eq!(
                level_of(level_bits(level) & !LEVEL_UPDATE),
                level,
                "step {level} once the firmware clears the update bit"
            );
        }
        assert_eq!(level_bits(0), 0);
    }

    #[test]
    fn a_dim_colour_never_rounds_to_off() {
        assert_eq!(scaled(0), 0);
        assert_eq!(scaled(1), 1);
        assert_eq!(scaled(255), KEYBOARD_MAX_CHANNEL);
        assert_eq!(scaled(128), 25);
        // White is sent as the firmware's 50/40/40.
        assert_eq!(ec_colour(255, 255, 255), (50, 40, 40));
        assert_eq!(ec_colour(255, 0, 0), (50, 0, 0));
    }

    #[test]
    fn the_breathing_code_is_the_nearest_firmware_colour() {
        assert_eq!(breathing_code(255, 255, 255), 1);
        assert_eq!(breathing_code(200, 10, 10), 2);
        assert_eq!(breathing_code(10, 200, 10), 3);
        assert_eq!(breathing_code(10, 10, 200), 4);
        assert_eq!(breathing_code(240, 230, 20), 5);
        assert_eq!(breathing_code(120, 10, 240), 6);
        assert_eq!(breathing_code(10, 240, 240), 7);
    }

    #[test]
    fn the_latch_leaves_the_other_channels_alone() {
        // Quick switch (bit 0), vendor bits (1, 2) and the USB pulse (bit 4)
        // are other writers' and must survive every write here.
        assert_eq!(compose(0x17, LATCH, 0), 0x37);
        assert_eq!(compose(0xFF, 0, 0), 0xFF);
        assert_eq!(compose(0xB7, 0, RAINBOW), 0x37);
        assert_eq!(compose(0x00, LATCH | RAINBOW, 0), 0xA0);
        // Setting a bit that is already set changes nothing.
        assert_eq!(compose(0xB7, LATCH, 0), 0xB7);
    }

    #[test]
    fn the_live_keyboard_reads_without_writing() {
        let Some(state) = state() else {
            eprintln!("EC driver not available on this machine; skipping");
            return;
        };
        assert!(state.level <= KEYBOARD_MAX_LEVEL);
        if !available() {
            eprintln!("no single-zone keyboard channel on this machine; skipping");
            return;
        }
        for channel in [state.red, state.green, state.blue] {
            assert!(channel <= KEYBOARD_MAX_CHANNEL, "colour channel {channel}");
        }
    }
}
