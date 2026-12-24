//! Settings: appearance, accent, language, motion, sampling and the machine.

use std::rc::Rc;

use nsh_core::prelude::*;

use nsh_base::SelectItem;

use crate::i18n::{available_languages, language_name, tr};
use crate::settings::{self, settings};
use crate::state::{self, ec_ready};
use crate::theme::{MotionStyle, THEME_COLORS, Weight, is_theme_color, ui, ui_text, wash};
use crate::ui::{button, card, combo, page_heading, segment, stat_row, toggle};

fn appearance_name(slug: &str) -> String {
    tr(match slug {
        "light" => "Light",
        "dark" => "Dark",
        _ => "System",
    })
}

fn appearance_card() -> impl IntoElement {
    card(
        move || tr("Appearance"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        ui_text(move || tr("Theme"), 12.0, Weight::Body, |p| p.muted)
                            .w(px(140.0))
                            .flex_shrink_0(),
                    )
                    .child(combo(
                        "appearance-select",
                        || tr("Appearance"),
                        || settings().get().appearance,
                        || appearance_name(&settings().get().appearance),
                        || {
                            vec![
                                SelectItem::new("system", tr("System")),
                                SelectItem::new("light", tr("Light")),
                                SelectItem::new("dark", tr("Dark")),
                            ]
                        },
                        |picked| {
                            settings::change(|settings| settings.appearance = picked.to_owned())
                        },
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        ui_text(move || tr("Accent color"), 12.0, Weight::Body, |p| p.muted)
                            .w(px(140.0))
                            .flex_shrink_0(),
                    )
                    .children(THEME_COLORS.iter().map(|option| {
                        let slug = option.slug;
                        view()
                            .role(AccessibilityRole::Button)
                            .test_id(&format!("accent-{slug}"))
                            .label(option.name)
                            .on_press(move || {
                                settings::change(|settings| settings.theme_color = slug.to_owned())
                            })
                            .w(px(26.0))
                            .h(px(26.0))
                            .rounded(px(13.0))
                            .bg(move || {
                                let palette = ui();
                                let color = THEME_COLORS
                                    .iter()
                                    .find(|option| option.slug == slug)
                                    .map(|option| {
                                        if palette.dark {
                                            option.dark
                                        } else {
                                            option.light
                                        }
                                    })
                                    .unwrap_or(0x0E7490);
                                crate::theme::rgb_hex(color)
                            })
                            .border_2()
                            .border_color(move || {
                                let current = settings().get().theme_color;
                                if current == slug {
                                    ui().text
                                } else {
                                    wash(ui().card, ui().border, 1.0)
                                }
                            })
                            .motion(140.0)
                    })),
            ),
    )
}

/// The slug a language choice is stored under: `system` follows Windows.
fn language_slug() -> String {
    settings()
        .get()
        .language
        .unwrap_or_else(|| "system".to_owned())
}

fn language_label() -> String {
    match settings().get().language {
        Some(tag) => language_name(&tag),
        None => tr("System"),
    }
}

fn language_card() -> impl IntoElement {
    card(
        move || tr("Language"),
        view()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .child(
                ui_text(
                    move || tr("Interface language"),
                    12.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .w(px(140.0))
                .flex_shrink_0(),
            )
            .child(combo(
                "language-select",
                || tr("Language"),
                language_slug,
                language_label,
                || {
                    let mut items = vec![SelectItem::new("system", tr("System"))];
                    items.extend(
                        available_languages()
                            .into_iter()
                            .map(|language| SelectItem::new(language.tag, language.name)),
                    );
                    items
                },
                |picked| {
                    settings::change(|settings| {
                        settings.language = if picked == "system" {
                            None
                        } else {
                            Some(picked.to_owned())
                        }
                    })
                },
            )),
    )
}

fn behavior_card() -> impl IntoElement {
    card(
        move || tr("Behavior"),
        view()
            .flex_col()
            .gap(px(12.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        ui_text(move || tr("Animations"), 12.0, Weight::Body, |p| p.text)
                            .w(px(140.0))
                            .flex_shrink_0(),
                    )
                    .child(toggle(
                        move || settings().get().animations,
                        move || {
                            settings::change(|settings| settings.animations = !settings.animations)
                        },
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        ui_text(
                            move || tr("Sampling interval"),
                            12.0,
                            Weight::Body,
                            |p| p.text,
                        )
                        .w(px(140.0))
                        .flex_shrink_0(),
                    )
                    .child(segment(
                        || "0.5 s".to_owned(),
                        || settings().get().interval == 500,
                        || settings::change(|settings| settings.interval = 500),
                    ))
                    .child(segment(
                        || "1 s".to_owned(),
                        || settings().get().interval == 1000,
                        || settings::change(|settings| settings.interval = 1000),
                    ))
                    .child(segment(
                        || "2 s".to_owned(),
                        || settings().get().interval == 2000,
                        || settings::change(|settings| settings.interval = 2000),
                    )),
            ),
    )
}

fn about_card() -> impl IntoElement {
    card(
        move || tr("This machine"),
        view()
            .flex_col()
            .gap(px(6.0))
            .child(stat_row(
                move || tr("Model"),
                move || state::machine().model,
                true,
            ))
            .child(stat_row(
                move || tr("Board"),
                move || state::machine().board,
                false,
            ))
            .child(stat_row(
                move || tr("BIOS"),
                move || state::machine().bios,
                false,
            ))
            .child(stat_row(
                move || tr("EC bridge"),
                move || {
                    if ec_ready() {
                        tr("Ready")
                    } else {
                        tr("Unavailable")
                    }
                },
                true,
            )),
    )
}

fn updates_card() -> impl IntoElement {
    card(
        move || tr("Updates"),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(button(
                        move || tr("Check for updates"),
                        false,
                        move || !state::update_checking(),
                        state::check_for_updates,
                    ))
                    .child(view().flex_1()),
            )
            .child(
                ui_text(
                    move || tr("Checks the latest GitHub release of this repository"),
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
        .test_id("settings-scroll")
        .child(
            view()
                .flex_col()
                .p(px(24.0))
                .gap(px(14.0))
                .child(page_heading(
                    move || tr("Settings"),
                    Some(Rc::new(move || {
                        let settings = settings().get();
                        if is_theme_color(&settings.theme_color).is_some() {
                            tr("Changes apply immediately")
                        } else {
                            String::new()
                        }
                    })),
                    Vec::new(),
                ))
                .child(appearance_card())
                .child(language_card())
                .child(behavior_card())
                .child(updates_card())
                .child(about_card())
                .child(
                    view()
                        .items_center()
                        .py(px(6.0))
                        .child(ui_text(
                            move || format!("{} {}", tr("RMechrevo"), state::version()),
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        ))
                        .test_id("app-version"),
                ),
        )
}
