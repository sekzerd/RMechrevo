//! The lighting page: the keyboard backlight's switch, its four brightness
//! steps, one colour and the three effects the firmware runs on its own.

use std::rc::Rc;

use nsh_core::prelude::*;
use rm_types::{KEYBOARD_MAX_LEVEL, KeyboardEffect};

use crate::i18n::tr;
use crate::settings::settings;
use crate::state::{self, sample};
use crate::theme::{MotionStyle, Weight, rgb_hex, ui, ui_text, wash};
use crate::ui::{card, page_heading, segment, stat_row, toggle};

/// The colours the swatches offer, in the order they are drawn.
const COLOURS: [(&str, u32); 8] = [
    ("White", 0xFFFFFF),
    ("Red", 0xFF3B30),
    ("Orange", 0xFF9500),
    ("Yellow", 0xFFD60A),
    ("Green", 0x30D158),
    ("Cyan", 0x32D7E3),
    ("Blue", 0x2F6BFF),
    ("Purple", 0x9B4DFF),
];

/// The brightness steps, by the label each shows.
fn level_label(level: u8) -> &'static str {
    match level {
        1 => "Dim",
        2 => "Soft",
        3 => "Bright",
        _ => "Max",
    }
}

fn subtitle() -> String {
    let Some(keyboard) = sample().get().keyboard else {
        return tr("Keyboard light unavailable");
    };
    if !keyboard.on {
        return tr("Keyboard light off");
    }
    format!(
        "{} · {}",
        tr(level_label(keyboard.level)),
        tr(match keyboard.effect {
            KeyboardEffect::Solid => "Solid",
            KeyboardEffect::Breathing => "Breathing",
            KeyboardEffect::Rainbow => "Rainbow",
        })
    )
}

fn switch_card() -> impl IntoElement {
    let ready = state::keyboard_ready();
    card(
        move || tr("Keyboard backlight"),
        view()
            .flex_col()
            .gap(px(12.0))
            .child(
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
                                move || tr("Backlight"),
                                13.0,
                                Weight::Fixed(600),
                                |p| p.text,
                            ))
                            .child(
                                ui_text(
                                    move || {
                                        if ready {
                                            tr("The brightness key and this switch drive the same EC byte")
                                        } else {
                                            tr("Keyboard light unavailable")
                                        }
                                    },
                                    11.0,
                                    Weight::Body,
                                    |p| p.muted,
                                )
                                .number_of_lines(2),
                            ),
                    )
                    .child(toggle(
                        move || {
                            sample()
                                .get()
                                .keyboard
                                .is_some_and(|keyboard| keyboard.on)
                        },
                        state::keyboard_toggle,
                    )),
            )
            .child(
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .child(ui_text(
                        move || tr("Brightness"),
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    ))
                    .child(
                        view().flex_row().gap(px(6.0)).children(
                            (1..=KEYBOARD_MAX_LEVEL)
                                .map(|level| {
                                    segment(
                                        None,
                                        move || tr(level_label(level)),
                                        move || settings().get().kb_level == level,
                                        move || state::keyboard_level(level),
                                    )
                                })
                                .collect::<Vec<_>>(),
                        ),
                    ),
            ),
    )
}

fn colour_card() -> impl IntoElement {
    card(
        move || tr("Colour"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .children(COLOURS.iter().map(|&(name, hex)| {
                        view()
                            .role(AccessibilityRole::Button)
                            .test_id(&format!("keyboard-colour-{hex:06X}"))
                            .label(name)
                            .on_press(move || state::keyboard_colour(hex))
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded(px(15.0))
                            .bg(move || rgb_hex(hex))
                            .border_2()
                            .border_color(move || {
                                if settings().get().kb_colour == hex {
                                    ui().text
                                } else {
                                    wash(ui().card, ui().border, 1.0)
                                }
                            })
                            .motion(140.0)
                    })),
            )
            .child(
                ui_text(
                    move || {
                        tr("The firmware has fifty levels per channel, so a very dim colour is rounded up")
                    },
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            ),
    )
}

fn effect_card() -> impl IntoElement {
    card(
        move || tr("Effect"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view().flex_row().gap(px(6.0)).children(
                    [
                        ("Solid", KeyboardEffect::Solid),
                        ("Breathing", KeyboardEffect::Breathing),
                        ("Rainbow", KeyboardEffect::Rainbow),
                    ]
                    .into_iter()
                    .map(|(label, effect)| {
                        segment(
                            None,
                            move || tr(label),
                            move || settings().get().kb_effect() == effect,
                            move || state::keyboard_effect(effect),
                        )
                    })
                    .collect::<Vec<_>>(),
                ),
            )
            .child(
                ui_text(
                    move || {
                        tr("Breathing cycles the firmware's seven colours; rainbow is the hardware effect, which ignores the colour")
                    },
                    11.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .number_of_lines(2),
            ),
    )
}

fn state_card() -> impl IntoElement {
    card(
        move || tr("Reported by the EC"),
        view()
            .flex_col()
            .gap(px(6.0))
            .child(stat_row(
                move || tr("Power"),
                move || match sample().get().keyboard {
                    Some(keyboard) if keyboard.on => tr("On"),
                    Some(_) => tr("Off"),
                    None => "—".to_owned(),
                },
                true,
            ))
            .child(stat_row(
                move || tr("Brightness step"),
                move || {
                    sample()
                        .get()
                        .keyboard
                        .map(|keyboard| keyboard.level.to_string())
                        .unwrap_or_else(|| "—".to_owned())
                },
                false,
            ))
            .child(stat_row(
                move || tr("Colour"),
                move || {
                    sample()
                        .get()
                        .keyboard
                        .map(|keyboard| {
                            format!("{}/{}/{}", keyboard.red, keyboard.green, keyboard.blue)
                        })
                        .unwrap_or_else(|| "—".to_owned())
                },
                false,
            ))
            .child(stat_row(
                move || tr("Effect"),
                move || {
                    sample()
                        .get()
                        .keyboard
                        .map(|keyboard| {
                            tr(match keyboard.effect {
                                KeyboardEffect::Solid => "Solid",
                                KeyboardEffect::Breathing => "Breathing",
                                KeyboardEffect::Rainbow => "Rainbow",
                            })
                        })
                        .unwrap_or_else(|| "—".to_owned())
                },
                false,
            )),
    )
}

fn carousel_card() -> impl IntoElement {
    card(
        move || tr("Carousel"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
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
                                move || tr("Software carousel"),
                                13.0,
                                Weight::Fixed(600),
                                |p| p.text,
                            ))
                            .child(
                                ui_text(
                                    move || {
                                        tr("Steps the colour every frame; the light has to be on")
                                    },
                                    11.0,
                                    Weight::Body,
                                    |p| p.muted,
                                )
                                .number_of_lines(2),
                            ),
                    )
                    .child(toggle(crate::state::cycling, state::carousel_toggle)),
            )
            .child(
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .child(ui_text(
                        move || tr("Speed"),
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    ))
                    .child(
                        view().flex_row().gap(px(6.0)).children(
                            (1..=8u8)
                                .map(|speed| {
                                    segment(
                                        None,
                                        move || format!("{speed}"),
                                        move || settings().get().kb_speed == speed,
                                        move || state::carousel_speed(speed),
                                    )
                                })
                                .collect::<Vec<_>>(),
                        ),
                    ),
            ),
    )
}

pub fn content() -> impl IntoElement {
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .test_id("lighting-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Lighting"),
                    Some(Rc::new(subtitle)),
                    Vec::new(),
                ))
                .child(switch_card())
                .child(
                    view()
                        .flex_row()
                        .gap(px(14.0))
                        .child(view().flex_grow(1.0).child(colour_card()))
                        .child(view().flex_grow(1.0).child(effect_card())),
                )
                .child(carousel_card())
                .child(state_card()),
        )
}
