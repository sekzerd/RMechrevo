//! The UI's view of the machine: the latest telemetry sample, the current
//! performance tier, the display state, action results as toasts, and the
//! poll loop that refreshes all of it.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use rm_core as hardware;
use rm_types::{
    DisplayState, GpuRoute, KeyboardEffect, Machine, Overclock, PerfMode, PowerLimits, Result,
    Telemetry,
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

/// The current tier's power limits as the firmware has them: the built-in
/// tiers from their own table, the custom tier from its slots. Refreshed with
/// every sample and after a tier switch.
pub fn tier_limits() -> Signal<PowerLimits> {
    global::<PowerLimits>()
}

/* ---------------------------------------------------------------- sliders */

/// The slider a pointer is dragging right now, and the value it is at. It is
/// only what the row draws: the setting (or the firmware) is written on the
/// release, so a drag is one command, not one per pixel.
#[derive(Clone, Copy, Default)]
struct SliderDrag {
    id: Option<&'static str>,
    value: f32,
}

fn slider_drag() -> Signal<SliderDrag> {
    global::<SliderDrag>()
}

/// The value a slider row shows: the pointer's while it drags `id`, else the
/// value that was applied.
pub fn slider_value(id: &'static str, applied: f32) -> f32 {
    let drag = slider_drag().get();
    if drag.id == Some(id) {
        drag.value
    } else {
        applied
    }
}

/// `id` is dragging to `value`: draw it, write nothing.
pub fn drag_slider(id: &'static str, value: f32) {
    slider_drag().set(SliderDrag {
        id: Some(id),
        value,
    });
}

/// The pointer let go of `id`: the row goes back to the applied value.
pub fn release_slider(id: &'static str) {
    let drag = slider_drag();
    if drag.get().id == Some(id) {
        drag.set(SliderDrag::default());
    }
}

#[cfg(test)]
mod tests {
    use super::{is_newer, version_parts};

    #[test]
    fn the_version_compares_as_numbers() {
        assert!(is_newer("v0.10.0", "0.9.1"));
        assert!(is_newer("0.2.1", "0.2"));
        assert!(!is_newer("0.2.0", "0.2"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn a_tag_parses_with_or_without_the_v() {
        assert_eq!(version_parts("v1.2.3"), vec![1, 2, 3]);
        assert_eq!(version_parts("0.1.0"), vec![0, 1, 0]);
        assert_eq!(version_parts("0.2.0-rc1"), vec![0, 2, 0]);
    }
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
    /// When it goes away; `None` while there is nothing to show.
    until: Option<Instant>,
}

/// How long a toast stays up.
const TOAST_LIFETIME: Duration = Duration::from_millis(3200);

pub fn toast_text() -> String {
    global::<ToastMessage>().get().text
}

pub fn toast_error() -> bool {
    global::<ToastMessage>().get().error
}

pub fn toast(message: impl Into<String>, error: bool) {
    global::<ToastMessage>().set(ToastMessage {
        text: message.into(),
        error,
        until: Some(Instant::now() + TOAST_LIFETIME),
    });
}

/// Drops a toast whose time is up. The app's own ticker calls this: a timer made
/// inside an event handler dies with the handler's owner, which is how a toast
/// used to stay on screen for ever when the page under it went away.
fn expire_toast() {
    let message = global::<ToastMessage>();
    let current = message.get();
    let Some(until) = current.until else {
        return;
    };
    if Instant::now() >= until {
        message.set(ToastMessage::default());
    }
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
/// On this firmware the bytes are a mirror: the machine's own performance key
/// is what moves the tier, so the toast says what was actually written.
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

/* --------------------------------------------------------------- updates */

/// The app's version: the packaged one when running from a package, else the
/// crate's.
pub fn version() -> String {
    nsh_core::element::app_info()
        .and_then(|info| info.version)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
}

#[derive(Clone, Copy, PartialEq, Default)]
struct UpdateChecking(bool);

pub fn update_checking() -> bool {
    global::<UpdateChecking>().get().0
}

/// `1.2.3` (with or without a leading `v`) as numbers, for comparing versions.
fn version_parts(text: &str) -> Vec<u32> {
    text.trim()
        .trim_start_matches('v')
        .split('.')
        .map(|part| {
            part.chars()
                .take_while(|character| character.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        })
        .collect()
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let candidate = version_parts(candidate);
    let current = version_parts(current);
    for index in 0..candidate.len().max(current.len()) {
        let left = candidate.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

/// Asks GitHub for the latest release; a newer one opens its release page.
/// Skipped in a development build, where `nsh test` must stay offline.
pub fn check_for_updates() {
    if update_checking() {
        return;
    }
    global::<UpdateChecking>().set(UpdateChecking(true));
    let current = version();
    spawn(async move {
        let request = nsh_core::platform::HttpRequest::get(
            "https://api.github.com/repos/sekzerd/RMechrevo/releases/latest",
        )
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "RMechrevo");
        let outcome = nsh_core::element::fetch(request).await;
        let mut opened = None;
        match outcome {
            Ok(response) if response.ok() => {
                let body = response.text();
                match serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|json| json.get("tag_name")?.as_str().map(str::to_owned))
                {
                    Some(tag) if is_newer(&tag, &current) => {
                        toast(
                            tr_args("Update available: %{0}", std::slice::from_ref(&tag)),
                            false,
                        );
                        if let Some(url) = serde_json::from_str::<serde_json::Value>(&body)
                            .ok()
                            .and_then(|json| json.get("html_url")?.as_str().map(str::to_owned))
                        {
                            opened = Some(url);
                        }
                    }
                    Some(_) => toast(
                        tr_args(
                            "You are on the latest version (%{0})",
                            std::slice::from_ref(&current),
                        ),
                        false,
                    ),
                    None => toast(tr("The release answer had no version"), true),
                }
            }
            Ok(response) if response.status() == 404 => {
                toast(tr("No release has been published yet"), false)
            }
            Ok(response) => toast(
                tr_args(
                    "Update check failed: %{0}",
                    &[format!("HTTP {}", response.status())],
                ),
                true,
            ),
            Err(message) => toast(tr_args("Update check failed: %{0}", &[message]), true),
        }
        if let Some(url) = opened {
            let _ = nsh_core::element::open_url(url).await;
        }
        global::<UpdateChecking>().set(UpdateChecking(false));
    });
}

/* ------------------------------------------------------------------ zoom */

/// The zoom the interface is drawn at (`system` is 1.0: nsh already applies
/// the display DPI).
pub fn zoom_factor() -> f32 {
    settings().get().zoom_factor()
}

/// Windows' own scale in percent, as the window reports it (150 on a 150 %
/// display), for the "System" label.
pub fn system_scale_percent() -> u32 {
    nsh_core::element::desktop::window_state()
        .map(|state| (state.scale_factor * 100.0).round() as u32)
        .unwrap_or(100)
}

#[derive(Clone, Copy, PartialEq, Default)]
struct Viewport(f32, f32);

/// The size of the area the zoom stage is drawn in; recorded from layout.
pub fn set_viewport(width: f32, height: f32) {
    let current = global::<Viewport>().get();
    if (current.0 - width).abs() > 0.1 || (current.1 - height).abs() > 0.1 {
        global::<Viewport>().set(Viewport(width, height));
    }
}

/// The stage's size in points: the viewport divided by the zoom, so children
/// lay out at the logical size and are scaled back up. Before the first
/// layout the window's own size stands in.
pub fn stage_size() -> (f32, f32) {
    let viewport = global::<Viewport>().get();
    let (width, height) = if viewport.0 > 0.0 && viewport.1 > 0.0 {
        (viewport.0, viewport.1)
    } else {
        let window = nsh_core::prelude::window();
        (window.width.0, window.height.0)
    };
    let zoom = zoom_factor().max(0.1);
    (width / zoom, height / zoom)
}

/* ------------------------------------------------------------- dropdowns */

/// The drop-downs the settings page has; their options and labels live here
/// so the in-stage list can be drawn from the global open state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ComboKind {
    Appearance,
    Language,
    CloseAction,
    Zoom,
}

impl ComboKind {
    pub fn id(self) -> &'static str {
        match self {
            ComboKind::Appearance => "appearance-select",
            ComboKind::Language => "language-select",
            ComboKind::CloseAction => "close-select",
            ComboKind::Zoom => "zoom-select",
        }
    }
}

/// How a floating layer comes and goes: it is drawn while it fades out, and
/// dropped once the fade is over.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Overlay {
    #[default]
    Closed,
    Open,
    Leaving,
}

impl Overlay {
    /// Whether the layer is still drawn.
    pub fn visible(self) -> bool {
        !matches!(self, Overlay::Closed)
    }
}

/// How long a floating layer takes to fade (the layers' `motion()` uses it too).
pub const FADE: Duration = Duration::from_millis(150);

/// The open drop-down: which one, where its trigger is (in stage points) and
/// how wide its list is.
#[derive(Clone, Copy, PartialEq, Default)]
struct OpenCombo {
    kind: Option<ComboKind>,
    x: f32,
    top: f32,
    bottom: f32,
    width: f32,
    phase: Overlay,
    /// When a leaving list is dropped.
    until: Option<Instant>,
}

pub fn open_combo() -> Option<(ComboKind, f32, f32, f32, f32)> {
    let open = global::<OpenCombo>().get();
    open.kind
        .map(|kind| (kind, open.x, open.top, open.bottom, open.width))
}

/// Opens `kind`'s list at the trigger's measured frame (stage coordinates).
pub fn show_combo(kind: ComboKind, x: f32, top: f32, bottom: f32, width: f32) {
    global::<OpenCombo>().set(OpenCombo {
        kind: Some(kind),
        x,
        top,
        bottom,
        width,
        phase: Overlay::Open,
        until: None,
    });
}

/// Starts the list's fade out; the ticker drops it once the fade is over.
pub fn close_combo() {
    let open = global::<OpenCombo>();
    let mut current = open.get();
    if current.kind.is_some() && current.phase != Overlay::Leaving {
        current.phase = Overlay::Leaving;
        current.until = Some(Instant::now() + FADE);
        open.set(current);
    }
}

/// Whether a drop-down list is on screen (fading out counts).
pub fn combo_visible() -> bool {
    global::<OpenCombo>().get().phase.visible()
}

/// Whether the list on screen is on its way out.
pub fn combo_leaving() -> bool {
    global::<OpenCombo>().get().phase == Overlay::Leaving
}

/// The options of a drop-down as `(value, label)`.
pub fn combo_options(kind: ComboKind) -> Vec<(String, String)> {
    match kind {
        ComboKind::Appearance => vec![
            ("system".to_owned(), tr("System")),
            ("light".to_owned(), tr("Light")),
            ("dark".to_owned(), tr("Dark")),
        ],
        ComboKind::Language => {
            let mut options = vec![("system".to_owned(), tr("System"))];
            options.extend(
                crate::i18n::available_languages()
                    .into_iter()
                    .map(|language| (language.tag.to_owned(), language.name.to_owned())),
            );
            options
        }
        ComboKind::CloseAction => vec![
            ("ask".to_owned(), tr("Ask once")),
            ("minimize".to_owned(), tr("Minimize to tray")),
            ("quit".to_owned(), tr("Quit")),
        ],
        ComboKind::Zoom => {
            let mut options = vec![(
                "system".to_owned(),
                format!("{} ({} %)", tr("System"), system_scale_percent()),
            )];
            options.extend(
                ["50", "75", "100", "150", "175", "200"]
                    .into_iter()
                    .map(|percent| (percent.to_owned(), format!("{percent} %"))),
            );
            options
        }
    }
}

/// The value a drop-down holds now.
pub fn combo_value(kind: ComboKind) -> String {
    let settings = settings().get();
    match kind {
        ComboKind::Appearance => settings.appearance,
        ComboKind::Language => settings.language.unwrap_or_else(|| "system".to_owned()),
        ComboKind::CloseAction => settings.close_action,
        ComboKind::Zoom => settings.zoom,
    }
}

/// The label the trigger shows for the current value.
pub fn combo_label(kind: ComboKind) -> String {
    let value = combo_value(kind);
    combo_options(kind)
        .into_iter()
        .find(|(option, _)| *option == value)
        .map(|(_, label)| label)
        .unwrap_or_else(|| {
            if kind == ComboKind::Language {
                crate::i18n::language_name(&value)
            } else {
                value
            }
        })
}

/// Applies a choice: stores it and does whatever the setting does.
pub fn combo_pick(kind: ComboKind, value: &str) {
    close_combo();
    match kind {
        ComboKind::Appearance => {
            settings::change(|settings| settings.appearance = value.to_owned())
        }
        ComboKind::Language => settings::change(|settings| {
            settings.language = if value == "system" {
                None
            } else {
                Some(value.to_owned())
            }
        }),
        ComboKind::CloseAction => {
            settings::change(|settings| settings.close_action = value.to_owned())
        }
        ComboKind::Zoom => settings::change(|settings| settings.zoom = value.to_owned()),
    }
}

/* ------------------------------------------------------------- the shell */

/// The close button: the first time the user presses it the question is
/// asked; the answer is remembered in the settings.
#[derive(Clone, Copy, PartialEq, Default)]
struct CloseAsking(bool);

pub fn close_asking() -> bool {
    global::<CloseAsking>().get().0
}

/// Runs when the window's close button is pressed.
pub fn request_close() {
    match settings().get().close_action.as_str() {
        "minimize" => minimize_to_tray(),
        "quit" => quit_app(),
        _ => global::<CloseAsking>().set(CloseAsking(true)),
    }
}

pub fn dismiss_close_question() {
    global::<CloseAsking>().set(CloseAsking(false));
}

/// Answers the close question: remembers the choice and does it now.
pub fn answer_close(minimize: bool) {
    let action = if minimize { "minimize" } else { "quit" };
    settings::change(|settings| settings.close_action = action.to_owned());
    global::<CloseAsking>().set(CloseAsking(false));
    if minimize {
        minimize_to_tray();
    } else {
        quit_app();
    }
}

// The app window's handle, taken while rendering inside it: outside a render
// there is no window in scope, and `main_window()` is the invisible host,
// whose requests do nothing. The handle is single-threaded (the engine
// thread), so it lives in a thread local.
thread_local! {
    static WINDOW: std::cell::RefCell<Option<nsh_core::element::desktop::WindowRef>> =
        const { std::cell::RefCell::new(None) };
}

pub fn remember_window(window: nsh_core::element::desktop::WindowRef) {
    WINDOW.with(|slot| *slot.borrow_mut() = Some(window));
}

fn window() -> Option<nsh_core::element::desktop::WindowRef> {
    WINDOW.with(|slot| slot.borrow().clone())
}

#[derive(Clone, Copy, PartialEq, Default)]
struct TrayStart(bool);

/// Remembers that this process came from the login item, so the first frame with
/// a window in hand hides it and leaves the tray icon instead.
pub fn start_hidden_if_autostarted() {
    if hardware::autostart::started_in_tray() {
        global::<TrayStart>().set(TrayStart(true));
    }
}

/// Hides the window and leaves the tray icon to bring it back.
pub fn minimize_to_tray() {
    if let Some(window) = window() {
        window.hide();
    }
    show_tray();
}

pub fn restore_window() {
    if let Some(window) = window() {
        window.show();
        window.focus();
    }
}

pub fn quit_app() {
    nsh_core::element::desktop::quit();
}

/// Puts the app's icon in the tray: a click brings the window back, the menu
/// offers the same and a way out.
pub fn show_tray() {
    use nsh_core::element::desktop::{MenuItem, TrayClickEvent, set_tray, tray};

    set_tray(Some(
        tray()
            .tooltip("RMechrevo")
            .menu([
                MenuItem::new(tr("Show RMechrevo")).on_select(restore_window),
                MenuItem::separator(),
                MenuItem::new(tr("Quit")).on_select(quit_app),
            ])
            .on_click(|_: &TrayClickEvent| restore_window()),
    ));
}

/* ---------------------------------------------------------- launch at login */

#[derive(Clone, Copy, PartialEq, Default)]
struct LoginItem(bool);

/// Whether the system starts the app at login, as the system reports it.
pub fn login_item() -> bool {
    global::<LoginItem>().get().0
}

/// Reads the `Run` entry; the app never writes it at start.
pub fn refresh_login_item() {
    global::<LoginItem>().set(LoginItem(hardware::autostart::enabled()));
}

/// Turns launching at login on or off through the user's `Run` key, then reads
/// it back. The entry runs this exe by its absolute path with the tray switch,
/// so a login start sits in the tray instead of opening the window.
pub fn set_login_item(enabled: bool) {
    let result = if enabled {
        hardware::autostart::enable()
    } else {
        hardware::autostart::disable()
    };
    match result {
        Ok(()) => {
            let now = hardware::autostart::enabled();
            global::<LoginItem>().set(LoginItem(now));
            settings::change(|settings| settings.launch_at_login = now);
            toast(
                tr(if now {
                    "Launch at login turned on"
                } else {
                    "Launch at login turned off"
                }),
                now != enabled,
            );
        }
        Err(failure) => {
            global::<LoginItem>().set(LoginItem(hardware::autostart::enabled()));
            toast(tr_args(&failure.key, &failure.args), true);
        }
    }
}

/* ------------------------------------------------------------- animation */

#[derive(Clone, Copy, PartialEq, Default)]
struct Phase(f32);

/// A 0..1 phase that keeps moving while animations are on; gradients read it
/// to slide their stops.
pub fn phase() -> f32 {
    global::<Phase>().get().0
}

/// The floating layers' clock: drops a toast whose time is up, and the overlay
/// that finished fading out. One ticker owns both, so nothing depends on a timer
/// made inside an event handler (whose owner may be gone when it fires) — that is
/// how a toast used to stay on screen for ever.
pub fn start_ui_ticker() {
    spawn(async move {
        loop {
            timer(Duration::from_millis(100)).await;
            expire_toast();
            let now = Instant::now();
            let hud = global::<HudOpen>();
            let state = hud.get();
            if state.phase == Overlay::Leaving && state.until.is_some_and(|until| now >= until) {
                hud.set(HudOpen::default());
            }
            let open = global::<OpenCombo>();
            let state = open.get();
            if state.phase == Overlay::Leaving && state.until.is_some_and(|until| now >= until) {
                open.set(OpenCombo::default());
            }
            // A login start shows only the tray, once the window exists.
            if global::<TrayStart>().get().0 && window().is_some() {
                global::<TrayStart>().set(TrayStart(false));
                minimize_to_tray();
            }
        }
    });
}

pub fn start_phase_loop() {
    spawn(async move {
        loop {
            timer(Duration::from_millis(250)).await;
            if !crate::theme::animations_enabled() {
                continue;
            }
            let next = (phase() + 0.04) % 1.0;
            global::<Phase>().set(Phase(next));
        }
    });
}

/* ------------------------------------------------------------------- hud */

/// Whether the HUD panel is showing over the page.
#[derive(Clone, Copy, PartialEq, Default)]
struct HudOpen {
    phase: Overlay,
    /// When a leaving panel is dropped.
    until: Option<Instant>,
}

/// Whether the HUD is on screen (fading out counts).
pub fn hud_visible() -> bool {
    global::<HudOpen>().get().phase.visible()
}

/// Whether the HUD on screen is on its way out.
pub fn hud_leaving() -> bool {
    global::<HudOpen>().get().phase == Overlay::Leaving
}

pub fn hud_toggle() {
    let hud = global::<HudOpen>();
    let current = hud.get();
    match current.phase {
        Overlay::Closed | Overlay::Leaving => hud.set(HudOpen {
            phase: Overlay::Open,
            until: None,
        }),
        Overlay::Open => hud.set(HudOpen {
            phase: Overlay::Leaving,
            until: Some(Instant::now() + FADE),
        }),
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

/// The PawnIO driver as the app can use it right now. Refreshed with the poll
/// so the settings page can say *why* the CPU power limit is unreachable.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct PawnIo(Option<hardware::pawnio::PawnIoState>);

pub fn pawnio_state() -> Option<hardware::pawnio::PawnIoState> {
    global::<PawnIo>().get().0
}

/// Installs the driver behind a UAC prompt and reports what came of it.
pub fn install_pawnio() {
    match hardware::pawnio::install() {
        Ok(true) => {
            refresh_pawnio();
            toast(
                tr("PawnIO installed; the CPU power limits are available now"),
                false,
            );
        }
        Ok(false) => toast(tr("PawnIO installation was cancelled"), true),
        Err(failure) => toast(tr_args(&failure.key, &failure.args), true),
    }
}

fn refresh_pawnio() {
    let state = hardware::pawnio::state();
    if global::<PawnIo>().get().0 != Some(state) {
        global::<PawnIo>().set(PawnIo(Some(state)));
    }
}

/// One line for the settings card saying what the driver can do right now.
pub fn pawnio_note() -> String {
    match pawnio_state() {
        None => tr("Checking"),
        Some(hardware::pawnio::PawnIoState::Ready) => {
            tr("Running: the CPU power limits can be read and written")
        }
        Some(hardware::pawnio::PawnIoState::NotInstalled) => {
            tr("Not installed: the CPU power limit needs this driver")
        }
        Some(hardware::pawnio::PawnIoState::AccessDenied) => {
            tr("Installed, but this app must run as administrator to use it")
        }
        Some(hardware::pawnio::PawnIoState::ModuleRefused) => {
            tr("The driver refused the MSR module")
        }
    }
}

/// The install button's label: installing and reinstalling are the same run.
pub fn pawnio_install_label() -> String {
    if pawnio_state() == Some(hardware::pawnio::PawnIoState::NotInstalled) {
        tr("Install PawnIO")
    } else {
        tr("Reinstall PawnIO")
    }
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
    // The panel's brightness, so the dashboard follows a change made with the
    // Windows slider or the brightness keys too.
    let brightness = hardware::display::brightness();
    if display().get().brightness != brightness {
        display().update(|state| state.brightness = brightness);
    }
    // The tier's own limits, for the dashboard's power card: switching tiers
    // changes the numbers there, not just the fan table.
    let tier = hardware::perf::tier_limits(mode().get());
    if tier_limits().get() != tier {
        tier_limits().set(tier);
    }
    refresh_pawnio();
}

/// Starts the sampling loop: once from a task (not from the render pass,
/// which would restart the graph), then every interval from Settings.
pub fn start_polling() {
    spawn(async move {
        // The firmware only switches tiers on its own performance key while
        // the AP-present bit is clear; hand it back before anything else.
        match hardware::perf::release_mode_key() {
            Ok(true) => toast(tr("Performance key handed back to the firmware"), false),
            Ok(false) => {}
            Err(failure) => toast(tr_args(&failure.key, &failure.args), true),
        }
        poll_once();
        refresh_display();
        refresh_colour_profile();
        refresh_login_item();
        show_tray();
        start_hidden_if_autostarted();
    });
    start_phase_loop();
    start_ui_ticker();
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
