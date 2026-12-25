//! The performance page: tier switching, the custom tier's power limits and
//! strong cooling.

use std::rc::Rc;

use nsh_core::prelude::*;
use rm_types::PerfMode;

use crate::i18n::tr;
use crate::settings::{self, settings};
use crate::state::{self, mode};
use crate::theme::{Ellipsis, Weight, ui_text};
use crate::ui::{button, card, page_heading, segment, slider_range, slider_row, tier_icon, toggle};

fn segments() -> impl IntoElement {
    view().flex_row().gap(px(6.0)).children(
        [
            ("Silent", PerfMode::Silent, tier_icon::SILENT),
            ("Balanced", PerfMode::Balanced, tier_icon::BALANCED),
            ("Turbo", PerfMode::Turbo, tier_icon::TURBO),
            ("Custom", PerfMode::Custom, tier_icon::CUSTOM),
        ]
        .into_iter()
        .map(|(label, target, icon)| {
            segment(
                Some(icon),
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
    id: &'static str,
    label: &'static str,
    value: impl Fn() -> f32 + Copy + 'static,
    on_commit: impl Fn(f32) + Copy + 'static,
) -> impl IntoElement {
    view().flex_col().gap(px(2.0)).child(slider_row(
        id,
        move || tr(label),
        value,
        slider_range(5.0, 200.0, 5.0),
        "W",
        on_commit,
    ))
}

fn custom_card() -> impl IntoElement {
    card(
        move || tr("Custom power limits"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(limit_row(
                "pl1",
                "PL1 (sustained)",
                move || settings().get().custom_pl1 as f32,
                |value| settings::change(|settings| settings.custom_pl1 = value as u8),
            ))
            .child(limit_row(
                "pl2",
                "PL2 (boost)",
                move || settings().get().custom_pl2 as f32,
                |value| settings::change(|settings| settings.custom_pl2 = value as u8),
            ))
            .child(limit_row(
                "pl4",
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
            .child(toggle(state::cooling, move || {
                state::set_strong_cooling(!state::cooling())
            })),
    )
}

/// The limits the firmware holds for the current tier, under the page title.
/// Empty when this machine cannot read them, so nothing says "unavailable".
fn tier_limits_text() -> String {
    let limits = state::tier_limits().get();
    match (limits.pl1, limits.pl2, limits.pl4) {
        (Some(pl1), Some(pl2), Some(pl4)) => format!("PL1 {pl1} W · PL2 {pl2} W · PL4 {pl4} W"),
        _ => String::new(),
    }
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
                    // The limits of the tier in force, under the title the way
                    // the dashboard shows the machine under its own.
                    Some(Rc::new(tier_limits_text)),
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
                                    tr("The buttons below set the fan table and the mode lamp; the CPU power limit needs the custom card and the PawnIO driver")
                                },
                                12.0,
                                Weight::Body,
                                |p| p.muted,
                            )
                            .number_of_lines(3),
                        ),
                ))
                .child(custom_card())
                .child(cooling_card()),
        )
}
