//! The UI's view of the machine: the latest telemetry sample, the current
//! performance tier, the display state, action results as toasts, and the
//! poll loop that refreshes all of it.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use nsh_core::prelude::*;
use rm_core as hardware;
use rm_types::{DisplayState, Machine, PerfMode, Result, Telemetry};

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

/// Re-reads the display mode and its options (resolution changes, a page
/// opening, a refresh-rate switch).
pub fn refresh_display() {
    display().set(hardware::display::state());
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
}

/// Starts the sampling loop: once from a task (not from the render pass,
/// which would restart the graph), then every interval from Settings.
pub fn start_polling() {
    spawn(async move {
        poll_once();
        refresh_display();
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
