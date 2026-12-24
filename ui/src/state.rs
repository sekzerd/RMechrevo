//! The UI's view of the machine: the latest telemetry sample, the current
//! performance tier, the display state, action results as toasts, and the
//! poll loop that refreshes all of it.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use nsh_core::prelude::*;
use rm_core as hardware;
use rm_types::{
    DisplayState, GpuRoute, KeyboardEffect, Machine, Overclock, PerfMode, Result, Telemetry,
};

use crate::i18n::{tr, tr_args};
use crate::settings::{self, settings};

/* ------------------------------------------------------------------ data */

/// The latest sample, shared as an `Rc` so a card reading one field never
/// clones the whole snapshot.
pub fn sample() -> Signal<Rc<Telemetry>> {
    global::<Rc<Telemetry>>()
}

pub fn mode() -> Signal<PerfMode> {
    global::<PerfMode>()
}

pub fn display() -> Signal<DisplayState> {
    global::<DisplayState>()
}

/// The machine's identity: read once from the registry, never a signal
/// because it cannot change while the app runs.
pub fn machine() -> Machine {
    static MACHINE: OnceLock<Machine> = OnceLock::new();
    MACHINE.get_or_init(hardware::machine::identity).clone()
}

/// Whether the EC bridge answers at all; probed once.
pub fn ec_ready() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(hardware::ec::available)
}

/// Whether this machine's EC exposes a keyboard lighting channel; probed once.
pub fn keyboard_ready() -> bool {
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(hardware::keyboard::available)
}

/* ----------------------------------------------------------------- toast */

#[derive(Clone, PartialEq, Default)]
struct ToastMessage {
    text: String,
    error: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct ToastSeq(u64);

pub fn toast_text() -> String {
    global::<ToastMessage>().get().text
}

pub fn toast_error() -> bool {
    global::<ToastMessage>().get().error
}

pub fn toast(message: impl Into<String>, error: bool) {
    let seq = global::<ToastSeq>();
    let mine = seq.get().0 + 1;
    seq.set(ToastSeq(mine));
    global::<ToastMessage>().set(ToastMessage {
        text: message.into(),
        error,
    });
    set_timeout(Duration::from_millis(3200), move || {
        if seq.get().0 == mine {
            global::<ToastMessage>().set(ToastMessage::default());
        }
    });
}

/// Runs an action and reports a failure as a toast; `true` when it worked.
pub fn act(result: Result<()>, ok_message: Option<String>) -> bool {
    match result {
        Ok(()) => {
            if let Some(message) = ok_message {
                toast(message, false);
            }
            true
        }
        Err(failure) => {
            toast(tr_args(&failure.key, &failure.args), true);
            false
        }
    }
}

/* --------------------------------------------------------------- actions */

/// Switches the EC tier. Choosing Custom also applies the saved custom limits.
pub fn switch_mode(target: PerfMode) {
    let saved = settings().get();
    let applied = act(
        hardware::perf::set(target),
        Some(format!("{}: {}", tr("Mode switched"), mode_name(target))),
    );
    if !applied {
        return;
    }
    mode().set(target);
    if target == PerfMode::Custom {
        // The custom tier is the slot's power limits; a failure is shown but
        // the tier itself already changed.
        let _ = act(
            hardware::limits::set(saved.custom_pl1, saved.custom_pl2, saved.custom_pl4),
            Some(tr("Custom power limits applied")),
        );
    }
    poll_once();
}

pub fn apply_limits(pl1: u8, pl2: u8, pl4: u8) {
    if act(
        hardware::limits::set(pl1, pl2, pl4),
        Some(tr("Power limits applied")),
    ) {
        settings::change(|settings| {
            settings.custom_pl1 = pl1;
            settings.custom_pl2 = pl2;
            settings.custom_pl4 = pl4;
        });
        mode().set(PerfMode::Custom);
        poll_once();
    }
}

pub fn apply_charge_limit(percent: u8) {
    if act(
        hardware::battery::set_limit(percent),
        Some(if percent >= 100 {
            tr("Charge limit removed")
        } else {
            format!("{}: {} %", tr("Charge limit applied"), percent)
        }),
    ) {
        poll_once();
    }
}

pub fn apply_refresh_rate(rate: u32) {
    if act(
        hardware::display::set_rate(rate),
        Some(format!("{}: {rate} Hz", tr("Refresh rate switched"))),
    ) {
        refresh_display();
    }
}

pub fn apply_brightness(percent: u32) {
    if act(
        hardware::display::set_brightness(percent),
        Some(format!("{}: {percent} %", tr("Brightness set"))),
    ) {
        refresh_display();
    }
}

pub fn set_strong_cooling(on: bool) {
    if act(
        hardware::perf::set_strong_cooling(on),
        Some(tr("Cooling mode applied")),
    ) {
        poll_once();
    }
}

/* -------------------------------------------------------------- keyboard */

fn channels(colour: u32) -> (u8, u8, u8) {
    ((colour >> 16) as u8, (colour >> 8) as u8, colour as u8)
}

/// One write of the whole keyboard light: every control on the lighting page
/// resolves to this, because the EC takes them as one state.
fn apply_keyboard(enabled: bool, level: u8, effect: KeyboardEffect, colour: u32) {
    let message = if enabled && level > 0 {
        tr("Keyboard light applied")
    } else {
        tr("Keyboard light switched off")
    };
    if act(
        hardware::keyboard::apply(enabled, level, effect, channels(colour)),
        Some(message),
    ) {
        poll_once();
    }
}

/// The switch: on restores the step the settings remember, off is step 0.
pub fn keyboard_toggle() {
    let settings = settings().get();
    let on = sample().get().keyboard.is_some_and(|keyboard| keyboard.on);
    let level = if on { 0 } else { settings.kb_level };
    apply_keyboard(!on, level, settings.kb_effect(), settings.kb_colour);
}

pub fn keyboard_level(level: u8) {
    settings::change(|settings| settings.kb_level = level);
    let settings = settings().get();
    apply_keyboard(true, level, settings.kb_effect(), settings.kb_colour);
}

pub fn keyboard_effect(effect: KeyboardEffect) {
    settings::change(|settings| settings.kb_effect = effect.slug().to_owned());
    let settings = settings().get();
    apply_keyboard(true, settings.kb_level, effect, settings.kb_colour);
}

pub fn keyboard_colour(colour: u32) {
    settings::change(|settings| settings.kb_colour = colour & 0x00FF_FFFF);
    let settings = settings().get();
    apply_keyboard(true, settings.kb_level, settings.kb_effect(), colour);
}

/// Re-reads the display mode and its options (resolution changes, a page
/// opening, a refresh-rate switch).
pub fn refresh_display() {
    display().set(hardware::display::state());
}

/* -------------------------------------------------------------- graphics */

/// Switches the graphics route at the next boot: writes the UEFI byte and
/// verifies it, then re-reads the state so the page shows the new value.
pub fn gpu_route(route: GpuRoute) {
    if act(
        hardware::gpu_mux::set_route(route),
        Some(tr("Graphics mode written; it applies after a restart")),
    ) {
        let _ = hardware::gpu_mux::refresh();
        poll_once();
    }
}

/// The clock offsets the NVIDIA driver reports, read on demand.
pub fn overclock() -> Signal<Option<Overclock>> {
    global::<Option<Overclock>>()
}

pub fn refresh_overclock() {
    let state = hardware::nvapi_oc::state().ok();
    overclock().set(state);
}

/// Reads the offsets the first time the page opens; later renders reuse them.
pub fn ensure_overclock() {
    static LOADED: OnceLock<()> = OnceLock::new();
    if LOADED.get().is_none() {
        refresh_overclock();
        let _ = LOADED.set(());
    }
}

pub fn apply_overclock(core: i32, memory: i32) {
    match hardware::nvapi_oc::set(core, memory) {
        Ok((core_now, memory_now)) => {
            toast(
                format!(
                    "{}: {} MHz / {} MHz",
                    tr("Clock offsets applied"),
                    core_now,
                    memory_now
                ),
                false,
            );
            refresh_overclock();
        }
        Err(failure) => toast(tr_args(&failure.key, &failure.args), true),
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
struct DraftCore(i32);

#[derive(Clone, Copy, PartialEq, Default)]
struct DraftMemory(i32);

pub fn draft_core() -> i32 {
    global::<DraftCore>().get().0
}

pub fn set_draft_core(value: i32) {
    global::<DraftCore>().set(DraftCore(value));
}

pub fn draft_memory() -> i32 {
    global::<DraftMemory>().get().0
}

pub fn set_draft_memory(value: i32) {
    global::<DraftMemory>().set(DraftMemory(value));
}

/* ---------------------------------------------------------------- colour */

pub fn apply_colour_preset(id: &str) {
    if act(
        hardware::colour::apply(id),
        Some(format!("{}: {}", tr("Colour preset applied"), tr(id))),
    ) {
        settings::change(|settings| settings.colour_preset = id.to_owned());
    }
}

pub fn reset_colour() {
    if act(hardware::colour::reset(), Some(tr("Colour reset"))) {
        settings::change(|settings| settings.colour_preset = "Off".to_owned());
    }
}

/// The colour profiles Windows has for displays, read once.
pub fn colour_profiles() -> &'static [String] {
    static PROFILES: OnceLock<Vec<String>> = OnceLock::new();
    PROFILES.get_or_init(hardware::colour::profiles).as_slice()
}

/// The profile the internal panel is associated with, as a signal.
pub fn colour_profile() -> Signal<String> {
    global::<String>()
}

pub fn refresh_colour_profile() {
    let current = hardware::colour::current_profile().unwrap_or_default();
    let name = current.rsplit('\\').next().unwrap_or("").to_owned();
    if colour_profile().get() != name {
        colour_profile().set(name);
    }
}

pub fn associate_profile(name: &str) {
    if act(
        hardware::colour::associate_profile(name),
        Some(tr("Colour profile associated")),
    ) {
        refresh_colour_profile();
    }
}

/* -------------------------------------------------------------- carousel */

#[derive(Clone, Copy, PartialEq, Default)]
struct Cycling(bool);

/// Whether the software carousel is running, refreshed with every poll.
pub fn cycling() -> bool {
    global::<Cycling>().get().0
}

pub fn set_carousel(on: bool) {
    if !on {
        hardware::keyboard::stop_cycle();
        global::<Cycling>().set(Cycling(false));
        return;
    }
    let speed = settings().get().kb_speed;
    match hardware::keyboard::start_cycle(&[], speed) {
        Ok(()) => {
            global::<Cycling>().set(Cycling(true));
            toast(tr("Carousel started"), false);
        }
        Err(failure) => toast(tr_args(&failure.key, &failure.args), true),
    }
}

/// The carousel switch: on starts it at the saved speed, off stops it.
pub fn carousel_toggle() {
    set_carousel(!cycling());
}

pub fn carousel_speed(speed: u8) {
    settings::change(|settings| settings.kb_speed = speed);
    if hardware::keyboard::cycling() {
        // Restart at the new speed; the old thread stops at its next frame.
        let _ = hardware::keyboard::start_cycle(&[], speed);
    }
}

pub fn mode_name(mode: PerfMode) -> String {
    tr(match mode {
        PerfMode::Turbo => "Turbo",
        PerfMode::Balanced => "Balanced",
        PerfMode::Silent => "Silent",
        PerfMode::Custom => "Custom",
    })
}

#[derive(Clone, Copy, PartialEq, Default)]
struct Cooling(bool);

/// Whether the fans are clamped to their strongest tier.
pub fn cooling() -> bool {
    global::<Cooling>().get().0
}

/// A charge ceiling the user is editing but has not applied yet; `0` follows
/// the value the EC reports.
#[derive(Clone, Copy, PartialEq, Default)]
struct DraftLimit(i32);

pub fn draft_limit() -> i32 {
    global::<DraftLimit>().get().0
}

pub fn set_draft_limit(value: i32) {
    global::<DraftLimit>().set(DraftLimit(value));
}

#[derive(Clone, Copy, PartialEq, Default)]
struct DraftBrightness(i32);

pub fn draft_brightness() -> i32 {
    global::<DraftBrightness>().get().0
}

pub fn set_draft_brightness(value: i32) {
    global::<DraftBrightness>().set(DraftBrightness(value));
}

/* ------------------------------------------------------------------ poll */

fn poll_once() {
    let next = hardware::telemetry::sample();
    sample().set(Rc::new(next));
    if let Some(registers) = hardware::perf::registers() {
        let read = hardware::perf::decode(&registers);
        if mode().get() != read {
            mode().set(read);
        }
        let clamped = registers.clamp & 0x40 != 0;
        if cooling() != clamped {
            global::<Cooling>().set(Cooling(clamped));
        }
    }
    let running = hardware::keyboard::cycling();
    if cycling() != running {
        global::<Cycling>().set(Cycling(running));
    }
}

/// Starts the sampling loop: once from a task (not from the render pass,
/// which would restart the graph), then every interval from Settings.
pub fn start_polling() {
    spawn(async move {
        poll_once();
        refresh_display();
        refresh_colour_profile();
    });
    effect(move || {
        let interval = settings().get().interval.max(500);
        let task = spawn(async move {
            loop {
                timer(Duration::from_millis(interval)).await;
                poll_once();
            }
        });
        cleanup(move || task.cancel());
    });
}
