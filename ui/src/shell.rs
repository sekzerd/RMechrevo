//! The shell: the app's own title bar, the icon rail, and the toast layer.

use nsh_core::element::desktop::title_bar;
use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::nav::{Page, page};
use crate::state::{hud_leaving, hud_toggle, hud_visible, toast_error, toast_text};
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{glyph, hint, icon, toast_bubble};

/// The rail's items in order with their label keys; Settings sits apart at
/// the bottom of the rail.
const NAV_ITEMS: [(&str, &str, &str); 6] = [
    ("dashboard", glyph::DASHBOARD, "Dashboard"),
    ("performance", glyph::PERFORMANCE, "Performance"),
    ("battery", glyph::BATTERY, "Battery"),
    ("display", glyph::DISPLAY, "Display"),
    ("lighting", glyph::KEYBOARD, "Lighting"),
    ("graphics", glyph::GRAPHICS, "Graphics"),
];

fn page_of(id: &str) -> Page {
    Page::from_id(id).unwrap_or(Page::Dashboard)
}

fn rail_item(
    id: &'static str,
    glyph_text: &'static str,
    label_key: &'static str,
) -> impl IntoElement {
    let target = page_of(id);
    view()
        .role(AccessibilityRole::Tab)
        .test_id(&format!("rail-{id}"))
        .label(move || tr(label_key))
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.selected = page().get() == target;
            state
        })
        .tooltip(hint(move || tr(label_key)))
        .on_press(move || page().set(target))
        .w(px(44.0))
        .h(px(44.0))
        .rounded(px(8.0))
        .items_center()
        .justify_center()
        .bg(move || {
            if page().get() == target {
                ui().subtle
            } else {
                transparent_black()
            }
        })
        .motion(160.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(icon(glyph_text, 18.0, move |p| {
            if page().get() == target {
                p.accent
            } else {
                p.muted
            }
        }))
}

/// The collapsed icon rail.
pub fn rail_view() -> impl IntoElement {
    view()
        .w(px(56.0))
        .pt(px(10.0))
        .pb(px(10.0))
        .gap(px(2.0))
        .items_center()
        .bg(move || ui().shell)
        .border_r_1()
        .border_color(move || ui().border)
        .children(
            NAV_ITEMS
                .iter()
                .map(|&(id, g, label)| rail_item(id, g, label)),
        )
        .child(view().flex_1())
        .child(rail_item("settings", glyph::SETTINGS, "Settings"))
}

/// The 52 px title bar of the app's own.
pub fn title_bar_view() -> impl IntoElement {
    view()
        .h(px(52.0))
        .flex_row()
        .items_center()
        .window_drag(true)
        .pl(move || {
            let area = title_bar();
            px((area.left.0 + 16.0).max(16.0))
        })
        // Windows keeps drawing the caption buttons over the right end of a
        // hidden title bar; leave room for them.
        .pr(move || {
            let area = title_bar();
            px(area.right.0.max(138.0) + 10.0)
        })
        .gap(px(10.0))
        .bg(move || ui().shell)
        .border_b_1()
        .border_color(move || ui().border)
        .flex_shrink(0.0)
        .child(
            view()
                .w(px(22.0))
                .h(px(22.0))
                .rounded(px(5.0))
                .bg(move || ui().accent)
                .items_center()
                .justify_center()
                .child(text("RM").style_with(move |s| {
                    s.font_family(SharedString::from(crate::theme::FONT_DISPLAY))
                        .text_size(px(10.0))
                        .font_weight(FontWeight(700))
                        .text_color(ui().accent_text)
                })),
        )
        .child(
            ui_text(
                move || tr("RMechrevo"),
                12.0,
                Weight::Fixed(600),
                |p| p.text,
            )
            .ellipsis()
            .test_id("app-title"),
        )
        .child(view().flex_1())
        .child(
            view()
                .role(AccessibilityRole::Button)
                .test_id("hud-toggle")
                .label(move || tr("HUD"))
                .tooltip(hint(move || tr("HUD")))
                .window_drag(false)
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(8.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    if hud_visible() {
                        ui().subtle
                    } else {
                        transparent_black()
                    }
                })
                .motion(140.0)
                .hover(|s| s.bg(move || ui().hover))
                .on_press(hud_toggle)
                .child(icon(glyph::HUD, 17.0, move |p| {
                    if hud_visible() { p.accent } else { p.muted }
                })),
        )
        .child(theme_toggle())
}

/// The light/dark switch in the title bar: the glyph names where the press
/// takes the interface, and the tooltip says the same in words.
fn theme_toggle() -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .test_id("theme-toggle")
        .label(theme_toggle_label)
        .tooltip(hint(theme_toggle_label))
        .window_drag(false)
        .w(px(32.0))
        .h(px(32.0))
        .rounded(px(8.0))
        .items_center()
        .justify_center()
        .bg(transparent_black())
        .motion(140.0)
        .hover(|s| s.bg(move || ui().hover))
        .on_press(crate::settings::toggle_theme)
        .child(icon(theme_glyph, 16.0, move |p| p.muted))
}

fn theme_glyph() -> SharedString {
    if ui().dark {
        SharedString::from(glyph::SUN)
    } else {
        SharedString::from(glyph::MOON)
    }
}

fn theme_toggle_label() -> String {
    tr(if ui().dark {
        "Light theme"
    } else {
        "Dark theme"
    })
}

/// The HUD: a compact panel with the numbers worth watching, over the page
/// while the HUD icon is on. Pressing anywhere outside it puts it away again.
pub fn hud_layer() -> impl IntoElement {
    when(hud_visible, move || {
        // It fades in over its own frame and fades out again while the ticker
        // keeps it mounted for the length of the exit.
        let fade = if crate::theme::animations_enabled() {
            motion().entering(MotionPreset::FadeIn.spec().timing(crate::ui::with_duration))
        } else {
            motion()
        };
        effect(move || {
            if hud_leaving() {
                let _ = fade.play(
                    MotionPreset::FadeOut
                        .spec()
                        .timing(crate::ui::with_duration),
                );
            }
        });
        view()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            // A press that misses the panel lands here: a click anywhere else
            // closes the HUD. It goes with the first frame of the fade, so the
            // page answers as the panel disappears.
            .child(
                view()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .test_id("hud-backdrop")
                    .pointer_events(move || {
                        if hud_leaving() {
                            PointerEvents::None
                        } else {
                            PointerEvents::Auto
                        }
                    })
                    .on_press(hud_toggle),
            )
            .child(
                view()
                    .role(AccessibilityRole::Button)
                    .test_id("hud-panel")
                    .label(move || tr("HUD"))
                    .on_press(hud_toggle)
                    .absolute()
                    .top(px(58.0))
                    .right(px(14.0))
                    .w(px(232.0))
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .bg(move || ui().card)
                    .border_1()
                    .border_color(move || ui().border)
                    .shadow([BoxShadow {
                        offset_y: px(6.0),
                        blur: px(18.0),
                        color: crate::theme::rgb_hex(0x000000).opacity(0.22).into(),
                        ..BoxShadow::default()
                    }])
                    .flex_col()
                    .gap(px(6.0))
                    .bind_motion(&fade)
                    // Fading out, it takes no presses.
                    .pointer_events(move || {
                        if hud_leaving() {
                            PointerEvents::None
                        } else {
                            PointerEvents::Auto
                        }
                    })
                    .child(hud_row(
                        move || tr("Mode"),
                        move || crate::state::mode_name(crate::state::mode().get()),
                    ))
                    .child(hud_row(
                        move || tr("CPU"),
                        move || {
                            let sample = crate::state::sample().get();
                            format!(
                                "{} · {:.0} %",
                                crate::format::temperature(sample.cpu_temp),
                                sample.cpu_load
                            )
                        },
                    ))
                    .child(hud_row(
                        move || tr("GPU"),
                        move || {
                            let sample = crate::state::sample().get();
                            format!(
                                "{} · {:.0} %",
                                crate::format::temperature(sample.gpu_temp),
                                sample.gpu_load.unwrap_or(0.0)
                            )
                        },
                    ))
                    .child(hud_row(
                        move || tr("Fans"),
                        move || {
                            let fans = crate::state::sample().get().fans.clone();
                            format!(
                                "{} · {}",
                                crate::format::rpm(fans.cpu),
                                crate::format::duty(fans.cpu_duty)
                            )
                        },
                    ))
                    .child(hud_row(
                        move || tr("Battery"),
                        move || {
                            let battery = crate::state::sample().get().battery.clone();
                            battery
                                .percent
                                .map(|percent| format!("{percent} %"))
                                .unwrap_or_else(|| "—".to_owned())
                        },
                    )),
            )
    })
}

fn hud_row(
    label: impl IntoReactive<SharedString>,
    value: impl Fn() -> String + Copy + 'static,
) -> impl IntoElement {
    let label = label.into_reactive();
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui_text(
            move || label.get(),
            11.0,
            Weight::Body,
            |p| p.muted,
        ))
        .child(view().flex_1())
        .child(ui_text(value, 12.0, Weight::Fixed(600), |p| p.text))
}

/// The toast, while one is showing.
pub fn toast_layer() -> impl IntoElement {
    when(
        move || !toast_text().is_empty(),
        move || toast_bubble(toast_text, toast_error),
    )
}
