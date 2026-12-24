//! The graphics page: which adapter drives the internal panel, the UEFI byte
//! that changes it at the next boot, and the NVIDIA clock offsets.

use std::rc::Rc;

use nsh_core::prelude::*;
use rm_types::GpuRoute;

use crate::i18n::tr;
use crate::state::{self, sample};
use crate::theme::{Weight, ui_text};
use crate::ui::{button, card, page_heading, segment, stat_row, stepper};

/// The steppers cover the ranges this driver family reports; the apply path
/// still checks the range the driver itself gives and refuses anything else.
const CORE_MIN: f32 = -1000.0;
const CORE_MAX: f32 = 1000.0;
const MEMORY_MIN: f32 = -1000.0;
const MEMORY_MAX: f32 = 3000.0;

fn route_label(route: GpuRoute) -> &'static str {
    match route {
        GpuRoute::IgpuOnly => "Integrated only",
        GpuRoute::Hybrid => "Hybrid",
        GpuRoute::Direct => "Discrete direct",
    }
}

fn subtitle() -> String {
    match sample().get().graphics.route {
        Some(route) => tr(route_label(route)),
        None => tr("Graphics mode unknown"),
    }
}

fn mode_card() -> impl IntoElement {
    card(
        move || tr("Graphics mode"),
        view()
            .flex_col()
            .gap(px(12.0))
            .child(
                view().flex_row().gap(px(6.0)).children(
                    [
                        (GpuRoute::IgpuOnly, "Integrated only"),
                        (GpuRoute::Hybrid, "Hybrid"),
                        (GpuRoute::Direct, "Discrete direct"),
                    ]
                    .into_iter()
                    .map(|(route, label)| {
                        segment(
                            move || tr(label),
                            move || sample().get().graphics.route == Some(route),
                            move || state::gpu_route(route),
                        )
                    })
                    .collect::<Vec<_>>(),
                ),
            )
            .child(
                ui_text(
                    move || {
                        if sample().get().graphics.readable {
                            tr("The route is a UEFI variable: it changes at the next boot")
                        } else {
                            tr("Reading the graphics variable needs an administrator")
                        }
                    },
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            ),
    )
}

fn firmware_card() -> impl IntoElement {
    card(
        move || tr("Reported by the firmware"),
        view()
            .flex_col()
            .gap(px(6.0))
            .child(stat_row(
                move || tr("UEFI variable"),
                move || {
                    sample()
                        .get()
                        .graphics
                        .variable
                        .clone()
                        .unwrap_or_else(|| "—".to_owned())
                },
                true,
            ))
            .child(stat_row(
                move || tr("Mode byte"),
                move || {
                    sample()
                        .get()
                        .graphics
                        .raw
                        .map(|raw| format!("{raw}"))
                        .unwrap_or_else(|| "—".to_owned())
                },
                true,
            ))
            .child(stat_row(
                move || tr("Internal panel"),
                move || match sample().get().graphics.route {
                    Some(GpuRoute::Direct) => tr("Driven by the discrete adapter"),
                    Some(_) => tr("Driven by the integrated adapter"),
                    None => "—".to_owned(),
                },
                false,
            )),
    )
}

fn overclock_card() -> impl IntoElement {
    card(
        move || tr("Clock offsets"),
        view()
            .flex_col()
            .gap(px(12.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(ui_text(move || tr("Core"), 12.0, Weight::Body, |p| p.muted).w(px(70.0)))
                    .child(stepper(
                        || state::draft_core() as f32,
                        "MHz",
                        25.0,
                        CORE_MIN,
                        CORE_MAX,
                        |value| state::set_draft_core(value as i32),
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        ui_text(move || tr("Memory"), 12.0, Weight::Body, |p| p.muted).w(px(70.0)),
                    )
                    .child(stepper(
                        || state::draft_memory() as f32,
                        "MHz",
                        50.0,
                        MEMORY_MIN,
                        MEMORY_MAX,
                        |value| state::set_draft_memory(value as i32),
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(button(
                        move || tr("Apply"),
                        true,
                        true,
                        move || {
                            state::apply_overclock(state::draft_core(), state::draft_memory());
                        },
                    ))
                    .child(button(
                        move || tr("Reset"),
                        false,
                        true,
                        move || {
                            state::set_draft_core(0);
                            state::set_draft_memory(0);
                            state::apply_overclock(0, 0);
                        },
                    ))
                    .child(view().flex_1())
                    .child(ui_text(
                        move || match state::overclock().get() {
                            Some(overclock) => {
                                let core = overclock.core.map(|offset| offset.current).unwrap_or(0);
                                let memory =
                                    overclock.memory.map(|offset| offset.current).unwrap_or(0);
                                format!("{core:+} / {memory:+} MHz")
                            }
                            None => tr("The NVIDIA driver is not available"),
                        },
                        12.0,
                        Weight::Fixed(600),
                        |p| p.text,
                    )),
            )
            .child(
                ui_text(
                    move || match state::overclock().get() {
                        Some(overclock) => {
                            let core = overclock.core;
                            let memory = overclock.memory;
                            format!(
                                "{} {}..{} MHz · {} {}..{} MHz",
                                tr("Core range"),
                                core.map(|offset| offset.minimum).unwrap_or(0),
                                core.map(|offset| offset.maximum).unwrap_or(0),
                                tr("Memory range"),
                                memory.map(|offset| offset.minimum).unwrap_or(0),
                                memory.map(|offset| offset.maximum).unwrap_or(0),
                            )
                        }
                        None => String::new(),
                    },
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            )
            .child(
                ui_text(
                    move || tr("Writing a clock offset needs an administrator"),
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            ),
    )
}

pub fn content() -> impl IntoElement {
    state::ensure_overclock();
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .test_id("graphics-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Graphics"),
                    Some(Rc::new(subtitle)),
                    Vec::new(),
                ))
                .child(mode_card())
                .child(firmware_card())
                .child(overclock_card()),
        )
}
