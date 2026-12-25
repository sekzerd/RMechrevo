//! The battery page: level, power source and the EC charge ceiling.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::state::{self, sample};
use crate::theme::{Weight, ui_text};
use crate::ui::{bar, button, card, page_heading, slider_range, slider_row, stat_row};

/// The ceiling being edited: the draft, or what the EC reports.
fn current_limit() -> f32 {
    let draft = state::draft_limit();
    if draft > 0 {
        return draft as f32;
    }
    f32::from(sample().get().battery.limit.unwrap_or(100))
}

fn status_card() -> impl IntoElement {
    card(
        move || tr("Battery"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(ui_text(
                        move || {
                            sample()
                                .get()
                                .battery
                                .percent
                                .map(|value| format!("{value} %"))
                                .unwrap_or_else(|| "—".to_owned())
                        },
                        26.0,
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
                    ))
                    .child(crate::ui::pill(
                        move || {
                            if sample().get().battery.charging {
                                tr("Charging")
                            } else {
                                tr("Idle")
                            }
                        },
                        false,
                    )),
            )
            .child(bar(
                move || sample().get().battery.percent.unwrap_or(0) as f32 / 100.0,
                6.0,
                |p| p.success,
            ))
            .child(stat_row(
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
            ))
            .child(stat_row(
                move || tr("Gate"),
                move || {
                    sample()
                        .get()
                        .battery
                        .gate
                        .map(|gate| format!("0x{gate:02X}"))
                        .unwrap_or_else(|| "—".to_owned())
                },
                false,
            )),
    )
}

fn limit_card() -> impl IntoElement {
    card(
        move || tr("Charge limit"),
        view()
            .flex_col()
            .gap(px(12.0))
            .child(
                ui_text(
                    move || {
                        tr("The controller stops charging at the ceiling and resumes a little below it")
                    },
                    12.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            )
            .child(slider_row(
                "charge-limit",
                move || tr("Charge limit"),
                current_limit,
                slider_range(40.0, 100.0, 5.0),
                "%",
                |value| state::set_draft_limit(value as i32),
            ))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(view().flex_1())
                    .child(button(
                        move || tr("No limit"),
                        false,
                        true,
                        || {
                            state::set_draft_limit(0);
                            state::apply_charge_limit(100);
                        },
                    ))
                    .child(button(
                        move || tr("Apply"),
                        true,
                        true,
                        || {
                            let percent = current_limit() as u8;
                            state::set_draft_limit(0);
                            state::apply_charge_limit(percent);
                        },
                    )),
            ),
    )
}

pub fn content() -> impl IntoElement {
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .test_id("battery-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Battery"),
                    Some(Rc::new(move || {
                        let limit = sample().get().battery.limit.unwrap_or(100);
                        if limit >= 100 {
                            tr("Charging to full")
                        } else {
                            format!("{} {limit} %", tr("Stops at"))
                        }
                    })),
                    Vec::new(),
                ))
                .child(status_card())
                .child(limit_card()),
        )
}
