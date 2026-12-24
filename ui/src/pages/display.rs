//! The display page: resolution, refresh rate and brightness.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::state::{self, display};
use crate::theme::{Weight, ui, ui_text};
use crate::ui::{button, card, page_heading, segment, stat_row, stepper};

fn rates_card() -> impl IntoElement {
    card(
        move || tr("Refresh rate"),
        view().flex_col().gap(px(12.0)).child(
            view().flex_row().gap(px(6.0)).children(
                display()
                    .get()
                    .rates
                    .iter()
                    .map(|&rate| {
                        segment(
                            move || format!("{rate} Hz"),
                            move || display().get().rate == rate,
                            move || state::apply_refresh_rate(rate),
                        )
                    })
                    .collect::<Vec<_>>(),
            ),
        ),
    )
}

fn brightness_card() -> impl IntoElement {
    let supported = display().get().brightness.is_some();
    card(
        move || tr("Brightness"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(if supported {
                        stepper(
                            || {
                                let draft = state::draft_brightness();
                                if draft > 0 {
                                    draft as f32
                                } else {
                                    display().get().brightness.unwrap_or(50) as f32
                                }
                            },
                            "%",
                            10.0,
                            0.0,
                            100.0,
                            |value| {
                                state::set_draft_brightness(value as i32);
                                state::apply_brightness(value as u32);
                            },
                        )
                        .into_element()
                    } else {
                        ui_text(
                            move || tr("This panel does not report a brightness control"),
                            12.0,
                            Weight::Body,
                            |p| p.muted,
                        )
                        .into_element()
                    })
                    .child(view().flex_1())
                    .child(button(
                        move || tr("Refresh"),
                        false,
                        true,
                        state::refresh_display,
                    )),
            )
            .child(
                ui_text(
                    move || {
                        tr("Brightness uses the panel's own control, so the Windows slider follows")
                    },
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            ),
    )
}

fn info_card() -> impl IntoElement {
    card(
        move || tr("Current mode"),
        view()
            .flex_col()
            .gap(px(6.0))
            .child(stat_row(
                move || tr("Resolution"),
                move || {
                    let display = display().get();
                    format!("{} × {}", display.width, display.height)
                },
                true,
            ))
            .child(stat_row(
                move || tr("Refresh rate"),
                move || format!("{} Hz", display().get().rate),
                true,
            ))
            .child(
                view()
                    .flex_row()
                    .gap(px(6.0))
                    .children(display().get().rates.iter().map(|&rate| {
                        crate::ui::pill(move || format!("{rate} Hz"), display().get().rate == rate)
                    })),
            )
            .child(
                view()
                    .h(px(2.0))
                    .w_full()
                    .rounded(px(1.0))
                    .bg(move || ui().border),
            )
            .child(
                ui_text(
                    move || {
                        tr("A refresh-rate change applies immediately and is remembered by Windows")
                    },
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            ),
    )
}

pub fn content() -> impl IntoElement {
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .test_id("display-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Display"),
                    Some(Rc::new(move || {
                        let display = display().get();
                        format!(
                            "{} × {} · {} Hz",
                            display.width, display.height, display.rate
                        )
                    })),
                    Vec::new(),
                ))
                .child(info_card())
                .child(rates_card())
                .child(brightness_card()),
        )
}
