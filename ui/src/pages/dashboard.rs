//! The dashboard: the current tier, live CPU/GPU load, both fans, memory,
//! the battery, the power limits and the panel, at a glance.

use std::rc::Rc;

use nsh_core::prelude::*;
use rm_types::{PerfMode, PowerLimits};

use crate::format::{bytes, clock, duty, rpm, temperature, watts};
use crate::i18n::tr;
use crate::settings::{Settings, settings};
use crate::state::{self, display, mode, sample};
use crate::theme::{Ellipsis, Weight, ui_text};
use crate::ui::{bar, card_fill, gauge, page_heading, segment, tier_icon};

/// The four tier buttons as a two-by-two grid, every cell the same share of the
/// card, so the buttons stay an even grid at any window size.
fn segments() -> impl IntoElement {
    view().flex_col().gap(px(6.0)).children(
        [
            [
                ("Silent", PerfMode::Silent, tier_icon::SILENT),
                ("Balanced", PerfMode::Balanced, tier_icon::BALANCED),
            ],
            [
                ("Turbo", PerfMode::Turbo, tier_icon::TURBO),
                ("Custom", PerfMode::Custom, tier_icon::CUSTOM),
            ],
        ]
        .into_iter()
        .map(|row| {
            view()
                .flex_row()
                .gap(px(6.0))
                .children(row.map(|(label, target, icon)| {
                    view().flex_1().min_w(px(0.0)).test_id(label).child(segment(
                        Some(icon),
                        move || tr(label),
                        move || mode().get() == target,
                        move || state::switch_mode(target),
                    ))
                }))
        }),
    )
}

/// The card's caption: the two limits the firmware reports. Empty when this
/// machine cannot read them, so the card says nothing rather than "unavailable".
fn limits_summary() -> String {
    let limits = sample().get().limits.clone();
    match (limits.pl1, limits.pl2) {
        (Some(pl1), Some(pl2)) => format!("PL1 {pl1} W · PL2 {pl2} W"),
        _ => String::new(),
    }
}

fn mode_card() -> impl IntoElement {
    card_fill(
        "card-mode",
        move || tr("Performance mode"),
        Some(Rc::new(limits_summary)),
        // The tier row takes the card's spare height, so four buttons in a card
        // as tall as the processor's still sit centred.
        view()
            .flex_col()
            .flex_1()
            .justify_center()
            .child(segments()),
    )
}

fn cpu_card() -> impl IntoElement {
    card_fill(
        "card-cpu",
        move || tr("Processor"),
        None,
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                ui_text(
                    move || sample().get().cpu_name.clone(),
                    12.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .ellipsis(),
            )
            .child(gauge(
                move || sample().get().cpu_load,
                move || {
                    let sample = sample().get();
                    format!(
                        "{} · {}",
                        temperature(sample.cpu_temp),
                        clock(sample.cpu_mhz)
                    )
                },
                |p| p.accent,
            ))
            .child(
                view()
                    .flex_col()
                    .gap(px(6.0))
                    .child(crate::ui::stat_row(
                        move || tr("Cores"),
                        move || sample().get().cpu_cores.to_string(),
                        false,
                    ))
                    .child(crate::ui::stat_row(
                        move || tr("Temperature"),
                        move || temperature(sample().get().cpu_temp),
                        true,
                    ))
                    .child(crate::ui::stat_row(
                        move || tr("Speed"),
                        move || clock(sample().get().cpu_mhz),
                        true,
                    )),
            ),
    )
}

fn gpu_card() -> impl IntoElement {
    card_fill(
        "card-gpu",
        move || tr("Graphics"),
        None,
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                ui_text(
                    move || sample().get().gpu_name.clone(),
                    12.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .ellipsis(),
            )
            .child(gauge(
                move || sample().get().gpu_load.unwrap_or(0.0),
                move || temperature(sample().get().gpu_temp),
                |p| p.success,
            ))
            .child(
                view()
                    .flex_col()
                    .gap(px(6.0))
                    .child(crate::ui::stat_row(
                        move || tr("Power"),
                        move || watts(sample().get().gpu_power),
                        true,
                    ))
                    .child(crate::ui::stat_row(
                        move || tr("Core clock"),
                        move || clock(sample().get().gpu_clock.unwrap_or(0)),
                        false,
                    ))
                    .child(crate::ui::stat_row(
                        move || tr("Memory load"),
                        move || {
                            sample()
                                .get()
                                .gpu_mem_load
                                .map(|value| format!("{value:.0} %"))
                                .unwrap_or_else(|| "—".to_owned())
                        },
                        false,
                    )),
            ),
    )
}

fn fans_card() -> impl IntoElement {
    card_fill(
        "card-fans",
        move || tr("Fans"),
        None,
        view()
            .flex_col()
            .flex_1()
            .gap(px(12.0))
            .child(fan_row(
                "CPU",
                move || sample().get().fans.cpu,
                move || sample().get().fans.cpu_duty,
            ))
            .child(fan_row(
                "GPU",
                move || sample().get().fans.gpu,
                move || sample().get().fans.gpu_duty,
            )),
    )
}

fn fan_row(
    label: &'static str,
    value: impl Fn() -> Option<u32> + Copy + 'static,
    duty_value: impl Fn() -> Option<u32> + Copy + 'static,
) -> impl IntoElement {
    view()
        .gap(px(6.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui_text(move || tr(label), 12.0, Weight::Body, |p| p.muted))
                .child(view().flex_1())
                .child(ui_text(
                    move || duty(duty_value()),
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                ))
                .child(ui_text(
                    move || rpm(value()),
                    13.0,
                    Weight::Fixed(600),
                    |p| p.text,
                )),
        )
        .child(bar(
            move || value().unwrap_or(0) as f32 / 6000.0,
            6.0,
            |p| p.accent,
        ))
}

fn memory_card() -> impl IntoElement {
    card_fill(
        "card-memory",
        move || tr("Memory"),
        None,
        view()
            .flex_col()
            .flex_1()
            .gap(px(10.0))
            .child(ui_text(
                move || {
                    let sample = sample().get();
                    format!("{} / {}", bytes(sample.mem_used), bytes(sample.mem_total))
                },
                18.0,
                Weight::Fixed(650),
                |p| p.text,
            ))
            .child(bar(
                move || {
                    let sample = sample().get();
                    if sample.mem_total > 0 {
                        sample.mem_used as f32 / sample.mem_total as f32
                    } else {
                        0.0
                    }
                },
                6.0,
                |p| p.accent,
            )),
    )
}

fn battery_card() -> impl IntoElement {
    card_fill(
        "card-battery",
        move || tr("Battery"),
        None,
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(ui_text(
                        move || {
                            sample()
                                .get()
                                .battery
                                .percent
                                .map(|value| format!("{value} %"))
                                .unwrap_or_else(|| "—".to_owned())
                        },
                        18.0,
                        Weight::Fixed(650),
                        |p| p.text,
                    ))
                    .child(view().flex_1())
                    .child(crate::ui::pill(
                        move || {
                            if sample().get().battery.ac_online {
                                tr("Plugged in")
                            } else {
                                tr("On battery")
                            }
                        },
                        true,
                    )),
            )
            .child(bar(
                move || sample().get().battery.percent.unwrap_or(0) as f32 / 100.0,
                6.0,
                |p| p.success,
            ))
            .child(crate::ui::stat_row(
                move || tr("Charge limit"),
                move || {
                    sample()
                        .get()
                        .battery
                        .limit
                        .map(|limit| {
                            if limit >= 100 {
                                tr("No limit")
                            } else {
                                format!("{limit} %")
                            }
                        })
                        .unwrap_or_else(|| "—".to_owned())
                },
                true,
            )),
    )
}

/// The limit the current tier runs with: on the custom tier the saved value
/// (and a slider's drag preview), on a built-in tier the firmware's own number.
fn tier_limit(
    id: &'static str,
    custom: fn(&Settings) -> u8,
    firmware: fn(&PowerLimits) -> Option<u8>,
) -> Option<u8> {
    if mode().get() == PerfMode::Custom {
        return Some(state::slider_value(id, f32::from(custom(&settings().get()))) as u8);
    }
    firmware(&state::tier_limits().get())
}

/// One of the tier's limits, as the 功耗墙 card shows it.
fn limit_stat(
    id: &'static str,
    label: &'static str,
    custom: fn(&Settings) -> u8,
    firmware: fn(&PowerLimits) -> Option<u8>,
) -> impl IntoElement {
    crate::ui::stat_row(
        move || tr(label),
        move || match tier_limit(id, custom, firmware) {
            Some(value) => format!("{value} W"),
            None => "—".to_owned(),
        },
        true,
    )
}

fn power_card() -> impl IntoElement {
    card_fill(
        "card-power",
        move || tr("Power limits"),
        // The tier whose numbers these are.
        Some(Rc::new(move || state::mode_name(mode().get()))),
        view()
            .flex_col()
            .gap(px(6.0))
            .child(limit_stat(
                "pl1",
                "PL1 (sustained)",
                |settings| settings.custom_pl1,
                |limits| limits.pl1,
            ))
            .child(limit_stat(
                "pl2",
                "PL2 (boost)",
                |settings| settings.custom_pl2,
                |limits| limits.pl2,
            ))
            .child(limit_stat(
                "pl4",
                "PL4 (instant)",
                |settings| settings.custom_pl4,
                |limits| limits.pl4,
            )),
    )
}

fn display_card() -> impl IntoElement {
    card_fill(
        "card-display",
        move || tr("Display"),
        None,
        view()
            .flex_col()
            .gap(px(6.0))
            .child(crate::ui::stat_row(
                move || tr("Resolution"),
                move || {
                    let display = display().get();
                    format!("{} × {}", display.width, display.height)
                },
                true,
            ))
            .child(crate::ui::stat_row(
                move || tr("Refresh rate"),
                move || format!("{} Hz", display().get().rate),
                true,
            ))
            .child(crate::ui::stat_row(
                move || tr("Brightness"),
                move || {
                    display()
                        .get()
                        .brightness
                        .map(|value| format!("{value} %"))
                        .unwrap_or_else(|| "—".to_owned())
                },
                false,
            )),
    )
}

pub fn content() -> impl IntoElement {
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .test_id("dashboard-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Dashboard"),
                    Some(Rc::new(move || state::machine().model)),
                    Vec::new(),
                ))
                // Three equal columns per row: the ratio is a flex share, so the
                // cards follow the window width instead of a fixed pixel size.
                .child(
                    view()
                        .flex_row()
                        .items_stretch()
                        .gap(px(14.0))
                        .child(view().flex_1().min_w(px(0.0)).child(mode_card()))
                        .child(view().flex_1().min_w(px(0.0)).child(cpu_card()))
                        .child(view().flex_1().min_w(px(0.0)).child(gpu_card())),
                )
                .child(
                    view()
                        .flex_row()
                        .items_stretch()
                        .gap(px(14.0))
                        .child(view().flex_1().min_w(px(0.0)).child(fans_card()))
                        .child(view().flex_1().min_w(px(0.0)).child(memory_card()))
                        .child(view().flex_1().min_w(px(0.0)).child(battery_card())),
                )
                .child(
                    view()
                        .flex_row()
                        .items_stretch()
                        .gap(px(14.0))
                        .child(view().flex_1().min_w(px(0.0)).child(power_card()))
                        .child(view().flex_1().min_w(px(0.0)).child(display_card())),
                ),
        )
}
