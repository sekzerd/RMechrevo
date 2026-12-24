//! The performance page: tier switching, the custom tier's power limits and
//! strong cooling.

use std::rc::Rc;

use nsh_core::prelude::*;
use rm_types::PerfMode;

use crate::i18n::tr;
use crate::settings::{self, settings};
use crate::state::{self, mode, sample};
use crate::theme::{Ellipsis, Weight, ui_text};
use crate::ui::{button, card, page_heading, segment, stepper, toggle};

fn segments() -> impl IntoElement {
    view().flex_row().gap(px(6.0)).children(
        [
            ("Turbo", PerfMode::Turbo),
            ("Balanced", PerfMode::Balanced),
            ("Silent", PerfMode::Silent),
            ("Custom", PerfMode::Custom),
        ]
        .into_iter()
        .map(|(label, target)| {
            segment(
                move || tr(label),
                move || mode().get() == target,
                move || state::switch_mode(target),
            )
        }),
    )
}

fn apply_limits() {
    let settings = settings().get();
    state::apply_limits(
        settings.custom_pl1,
        settings.custom_pl2,
        settings.custom_pl4,
    );
}

fn limit_row(
    label: &'static str,
    value: impl Fn() -> f32 + Copy + 'static,
    on_change: impl Fn(f32) + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            ui_text(move || tr(label), 12.0, Weight::Body, |p| p.muted)
                .w(px(140.0))
                .flex_shrink_0(),
        )
        .child(stepper(value, "W", 5.0, 5.0, 200.0, on_change))
        .child(view().flex_1())
        .child(ui_text(
            move || {
                let value = value();
                if value >= 150.0 {
                    tr("Aggressive")
                } else if value >= 90.0 {
                    tr("Standard")
                } else {
                    tr("Efficient")
                }
            },
            11.0,
            Weight::Body,
            |p| p.muted,
        ))
}

fn custom_card() -> impl IntoElement {
    card(
        move || tr("Custom power limits"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(limit_row(
                "PL1 (sustained)",
                move || settings().get().custom_pl1 as f32,
                |value| settings::change(|settings| settings.custom_pl1 = value as u8),
            ))
            .child(limit_row(
                "PL2 (boost)",
                move || settings().get().custom_pl2 as f32,
                |value| settings::change(|settings| settings.custom_pl2 = value as u8),
            ))
            .child(limit_row(
                "PL4 (instant)",
                move || settings().get().custom_pl4 as f32,
                |value| settings::change(|settings| settings.custom_pl4 = value as u8),
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        ui_text(
                            move || tr("Saving here does not change the firmware until you apply"),
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        )
                        .ellipsis(),
                    )
                    .child(view().flex_1())
                    .child(button(move || tr("Apply"), true, true, apply_limits)),
            ),
    )
}

fn cooling_card() -> impl IntoElement {
    card(
        move || tr("Cooling"),
        view()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(
                view()
                    .flex_col()
                    .gap(px(2.0))
                    .flex_1()
                    .child(ui_text(
                        move || tr("Strong cooling"),
                        13.0,
                        Weight::Fixed(600),
                        |p| p.text,
                    ))
                    .child(
                        ui_text(
                            move || tr("Raises the fan ceiling until it is switched off"),
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        )
                        .ellipsis(),
                    ),
            )
            .child(toggle(
                move || state::cooling(),
                move || state::set_strong_cooling(!state::cooling()),
            )),
    )
}

pub fn content() -> impl IntoElement {
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .test_id("performance-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Performance"),
                    Some(Rc::new(move || {
                        let limits = sample().get().limits.clone();
                        match (limits.pl1, limits.pl2, limits.pl4) {
                            (Some(pl1), Some(pl2), Some(pl4)) => {
                                format!("PL1 {pl1} W · PL2 {pl2} W · PL4 {pl4} W")
                            }
                            _ => tr("Power limits unavailable"),
                        }
                    })),
                    Vec::new(),
                ))
                .child(card(
                    move || tr("Performance mode"),
                    view()
                        .flex_col()
                        .gap(px(10.0))
                        .child(segments())
                        .child(
                            ui_text(
                                move || {
                                    tr("Silent trades power for quiet, Turbo lifts the power wall, Custom applies the limits below")
                                },
                                12.0,
                                Weight::Body,
                                |p| p.muted,
                            )
                            .number_of_lines(2),
                        ),
                ))
                .child(custom_card())
                .child(cooling_card()),
        )
}
