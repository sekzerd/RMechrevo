//! The shell: the app's own title bar, the icon rail, and the toast layer.

use nsh_core::element::desktop::title_bar;
use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::nav::{Page, page};
use crate::state::{ec_ready, mode, mode_name, toast_error, toast_text};
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{glyph, hint, icon, toast_bubble};

/// The rail's items in order with their label keys.
const NAV_ITEMS: [(&str, &str, &str); 7] = [
    ("dashboard", glyph::DASHBOARD, "Dashboard"),
    ("performance", glyph::PERFORMANCE, "Performance"),
    ("battery", glyph::BATTERY, "Battery"),
    ("display", glyph::DISPLAY, "Display"),
    ("lighting", glyph::KEYBOARD, "Lighting"),
    ("graphics", glyph::GRAPHICS, "Graphics"),
    ("settings", glyph::SETTINGS, "Settings"),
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
        .child(
            view()
                .w(px(44.0))
                .h(px(28.0))
                .items_center()
                .justify_center()
                .tooltip(hint(move || {
                    if ec_ready() {
                        tr("EC bridge ready")
                    } else {
                        tr("EC bridge unavailable")
                    }
                }))
                .child(view().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(move || {
                    if ec_ready() {
                        ui().success
                    } else {
                        ui().danger
                    }
                })),
        )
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
                .window_drag(false)
                .h(px(26.0))
                .px(px(12.0))
                .rounded(px(999.0))
                .bg(move || ui().card)
                .border_1()
                .border_color(move || ui().border)
                .items_center()
                .justify_center()
                .child(ui_text(
                    move || mode_name(mode().get()),
                    11.0,
                    Weight::Fixed(600),
                    |p| p.accent,
                ))
                .test_id("title-mode"),
        )
}

/// The toast, while one is showing.
pub fn toast_layer() -> impl IntoElement {
    when(
        move || !toast_text().is_empty(),
        move || toast_bubble(toast_text, toast_error),
    )
}
