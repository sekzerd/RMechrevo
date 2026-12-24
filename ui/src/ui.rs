//! The pieces every page is built from: the Fluent icon font, headings, cards,
//! gauges, segmented buttons, steppers, pills and the toast.

use nsh_base::{SelectEntry, SelectItem, SelectValue, select};
use nsh_core::BoxShadow;
use nsh_core::prelude::*;

use crate::theme::{Ellipsis, MotionStyle, Palette, Weight, transition_style, ui, ui_text, wash};

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

/* ---------------------------------------------------------------- glyphs */

/// Fluent icon glyphs, checked by rendering the font: house, activity chart,
/// battery, monitor, gear. A few are kept for pages still to come.
#[allow(dead_code)]
pub mod glyph {
    pub const DASHBOARD: &str = "\u{E80F}";
    pub const PERFORMANCE: &str = "\u{E9D9}";
    pub const BATTERY: &str = "\u{E851}";
    pub const DISPLAY: &str = "\u{E7F4}";
    pub const KEYBOARD: &str = "\u{E765}";
    pub const GRAPHICS: &str = "\u{E950}";
    pub const HUD: &str = "\u{EC4A}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const CPU: &str = "\u{E950}";
    pub const MEMORY: &str = "\u{E964}";
    pub const THERMOMETER: &str = "\u{E9CA}";
    pub const POWER: &str = "\u{E945}";
    pub const WARNING: &str = "\u{E7BA}";
    pub const MINUS: &str = "\u{E738}";
    pub const PLUS: &str = "\u{E710}";
}

pub fn icon(glyph: &'static str, size: f32, color: impl Fn(&Palette) -> Hsla + 'static) -> Text {
    text(glyph).style_with(move |s| {
        s.font_family(SharedString::from(crate::theme::FONT_ICON))
            .text_size(px(size))
            .line_height(px(size * 1.15))
            .font_weight(FontWeight(400))
            .letter_spacing(px(0.0))
            .text_color(color(&ui()))
    })
}

/* ---------------------------------------------------------------- layout */

/// The band every page starts with, so titles never shift between pages.
pub fn page_heading(
    title: impl IntoReactive<SharedString>,
    subtitle: Option<std::rc::Rc<dyn Fn() -> String>>,
    children: Vec<AnyElement>,
) -> impl IntoElement {
    view()
        .h(px(60.0))
        .flex_row()
        .items_center()
        .pl(px(24.0))
        .pr(px(24.0))
        .gap(px(12.0))
        .flex_shrink(0.0)
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(ui_text(title, 22.0, Weight::Fixed(650), |p| p.text).ellipsis())
                .child(
                    subtitle
                        .map(|subtitle| {
                            ui_text(move || subtitle(), 12.0, Weight::Body, |p| p.muted)
                        })
                        .map(|text| text.ellipsis()),
                ),
        )
        .children(children)
}

/// A bordered surface with a title and one body element.
pub fn card(title: impl IntoReactive<SharedString>, body: impl IntoElement) -> impl IntoElement {
    card_with(title, None, body)
}

/// A card whose title carries a right-aligned caption.
pub fn card_with(
    title: impl IntoReactive<SharedString>,
    caption: Option<std::rc::Rc<dyn Fn() -> String>>,
    body: impl IntoElement,
) -> impl IntoElement {
    let title = title.into_reactive();
    view()
        .flex_col()
        .bg(move || ui().card)
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(10.0))
        .p(px(16.0))
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    ui_text(move || title.get(), 13.0, Weight::Fixed(600), |p| p.muted).ellipsis(),
                )
                .child(view().flex_1())
                .child(caption.map(|caption| {
                    ui_text(move || caption(), 12.0, Weight::Body, |p| p.muted).ellipsis()
                })),
        )
        .child(body)
}

/// A label on the left, a value on the right.
pub fn stat_row(
    label: impl IntoReactive<SharedString>,
    value: impl IntoReactive<SharedString>,
    strong: bool,
) -> impl IntoElement {
    let weight = if strong {
        Weight::Fixed(600)
    } else {
        Weight::Body
    };
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(ui_text(label, 12.0, Weight::Body, |p| p.muted).ellipsis())
        .child(
            ui_text(value, 13.0, weight, |p| p.text)
                .ellipsis()
                .flex_shrink_0(),
        )
}

/// A small tinted label.
pub fn pill(label: impl IntoReactive<SharedString>, active: bool) -> impl IntoElement {
    view()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(move || {
            if active {
                wash(ui().card, ui().accent, if ui().dark { 0.3 } else { 0.12 })
            } else {
                ui().subtle
            }
        })
        .child(ui_text(label, 11.0, Weight::Fixed(600), move |p| {
            if active { p.accent } else { p.muted }
        }))
}

/* ----------------------------------------------------------------- gauges */

/// A horizontal gauge: a track and a fill whose width follows `ratio`.
pub fn bar(
    ratio: impl Fn() -> f32 + Copy + 'static,
    height: f32,
    color: impl Fn(&Palette) -> Hsla + Copy + 'static,
) -> impl IntoElement {
    view()
        .h(px(height))
        .w_full()
        .rounded(px(height / 2.0))
        .bg(move || ui().track)
        .overflow_hidden()
        .child(
            view()
                .h(px(height))
                .rounded(px(height / 2.0))
                .w(move || relative(ratio().clamp(0.0, 1.0).max(0.015)))
                .bg(move || color(&ui())),
        )
}

/// A big percentage with its label, for the CPU and GPU cards.
pub fn gauge(
    value: impl Fn() -> f32 + Copy + 'static,
    detail: impl IntoReactive<SharedString>,
    color: impl Fn(&Palette) -> Hsla + Copy + 'static,
) -> impl IntoElement {
    view()
        .gap(px(6.0))
        .child(
            view()
                .flex_row()
                .items_baseline()
                .gap(px(4.0))
                .child(ui_text(
                    move || format!("{:.0}", value()),
                    26.0,
                    Weight::Fixed(650),
                    move |p| color(p),
                ))
                .child(ui_text("%", 12.0, Weight::Body, |p| p.muted))
                .child(view().flex_1())
                .child(ui_text(detail, 11.0, Weight::Body, |p| p.muted).ellipsis()),
        )
        .child(bar(value, 6.0, color))
}

/* -------------------------------------------------------------- controls */

/// A segmented button: the selected one fills with the accent.
pub fn segment(
    label: impl IntoReactive<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let label = label.into_reactive();
    view()
        .role(AccessibilityRole::Button)
        .h(px(32.0))
        .px(px(14.0))
        .rounded(px(7.0))
        .items_center()
        .justify_center()
        .bg(move || if selected() { ui().accent } else { ui().subtle })
        .motion(140.0)
        .hover(move |s| s.bg(move || if selected() { ui().accent } else { ui().hover }))
        .active(|s| s.opacity(0.75))
        .on_press(on_press)
        .child(ui_text(
            move || label.get(),
            12.0,
            Weight::Fixed(600),
            move |p| if selected() { p.accent_text } else { p.text },
        ))
}

/// A minus/value/plus stepper with a unit.
pub fn stepper(
    value: impl Fn() -> f32 + Copy + 'static,
    unit: &'static str,
    step: f32,
    min: f32,
    max: f32,
    on_change: impl Fn(f32) + Copy + 'static,
) -> impl IntoElement {
    let round = move |v: f32| (v / step).round() * step;
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            view()
                .role(AccessibilityRole::Button)
                .w(px(26.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .bg(move || ui().subtle)
                .motion(120.0)
                .hover(move |s| s.bg(move || ui().hover))
                .active(|s| s.opacity(0.7))
                .on_press(move || on_change(round((value() - step).clamp(min, max))))
                .child(icon(glyph::MINUS, 12.0, |p| p.text)),
        )
        .child(view().w(px(62.0)).items_center().child(ui_text(
            move || {
                let v = value();
                if (v.fract()).abs() < 0.01 {
                    format!("{v:.0} {unit}")
                } else {
                    format!("{v:.1} {unit}")
                }
            },
            13.0,
            Weight::Fixed(600),
            |p| p.text,
        )))
        .child(
            view()
                .role(AccessibilityRole::Button)
                .w(px(26.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .bg(move || ui().subtle)
                .motion(120.0)
                .hover(move |s| s.bg(move || ui().hover))
                .active(|s| s.opacity(0.7))
                .on_press(move || on_change(round((value() + step).clamp(min, max))))
                .child(icon(glyph::PLUS, 12.0, |p| p.text)),
        )
}

/// A primary action button.
pub fn button(
    label: impl IntoReactive<SharedString>,
    primary: bool,
    enabled: impl IntoReactive<bool>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let enabled = enabled.into_reactive();
    let for_press = enabled.clone();
    let for_hover = enabled.clone();
    let for_style = enabled;
    view()
        .role(AccessibilityRole::Button)
        .h(px(32.0))
        .px(px(16.0))
        .rounded(px(7.0))
        .items_center()
        .justify_center()
        .bg(move || if primary { ui().accent } else { ui().subtle })
        .style_when(move || !for_style.get(), |s| s.opacity(0.45))
        .motion(140.0)
        .hover(move |s| {
            s.bg(move || {
                if !for_hover.get() {
                    ui().subtle
                } else if primary {
                    ui().accent
                } else {
                    ui().hover
                }
            })
        })
        .active(|s| s.opacity(0.75))
        .on_press(move || {
            if for_press.get() {
                on_press();
            }
        })
        .child(ui_text(label, 12.0, Weight::Fixed(600), move |p| {
            if primary { p.accent_text } else { p.text }
        }))
}

/// A switch: a 40×22 track with a 18 px thumb.
pub fn toggle(
    on: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Switch)
        .w(px(40.0))
        .h(px(22.0))
        .rounded(px(11.0))
        .p(px(2.0))
        .bg(move || if on() { ui().accent } else { ui().track })
        .motion(160.0)
        .on_press(on_press)
        .child(
            view()
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(9.0))
                .bg(move || col(0xFFFFFF))
                .translate_x(move || px(if on() { 18.0 } else { 0.0 }))
                .style_with(move |s| transition_style(s, 160.0, false)),
        )
}

/* --------------------------------------------------------------- tooltip */

/// A real tooltip surface: a bare `text()` tooltip has no chrome at all.
pub fn hint(content: impl IntoReactive<SharedString>) -> AnyElement {
    let content = content.into_reactive();
    view()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .bg(move || {
            if ui().dark {
                col(0x3A3A3A)
            } else {
                col(0x2B2B2B)
            }
        })
        .border_1()
        .border_color(move || ui().border)
        .shadow([BoxShadow {
            offset_y: px(2.0),
            blur: px(8.0),
            color: col(0x000000).opacity(0.28).into(),
            ..BoxShadow::default()
        }])
        .child(ui_text(
            move || content.get(),
            12.0,
            Weight::Body,
            |_| col(0xFFFFFF),
        ))
        .into_element()
}

/// A drop-down: the trigger shows the current choice with a chevron, the
/// open list offers the rest. `value` is the stored choice's slug, `label`
/// what the trigger shows for it.
pub fn combo(
    test_id: &'static str,
    accessibility_label: impl Fn() -> String + Copy + 'static,
    value: impl Fn() -> String + Copy + 'static,
    label: impl Fn() -> String + Copy + 'static,
    items: impl Fn() -> Vec<SelectItem> + Copy + 'static,
    on_pick: impl Fn(&str) + 'static,
) -> impl IntoElement {
    select()
        .test_id(test_id)
        .accessibility_label(move || Some(SharedString::from(accessibility_label())))
        .items(items)
        .value(move || SelectValue::from(value()))
        .on_change(move |next: &Option<SharedString>| {
            if let Some(next) = next {
                on_pick(next.as_ref());
            }
        })
        .render_item(move |entry: &SelectEntry| {
            let slug = entry.value.to_string();
            let slug_for_bg = slug.clone();
            let title = entry.title.to_string();
            view()
                .test_id(&format!("{test_id}-{slug}"))
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    if value() == slug_for_bg {
                        ui().subtle
                    } else {
                        transparent_black()
                    }
                })
                .child(ui_text(
                    move || title.clone(),
                    12.0,
                    Weight::Fixed(600),
                    move |p| {
                        if value() == slug { p.accent } else { p.text }
                    },
                ))
        })
        .trigger(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .w(px(190.0))
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(7.0))
                .bg(move || ui().subtle)
                .border_1()
                .border_color(move || ui().border)
                .child(ui_text(label, 12.0, Weight::Fixed(600), |p| p.text))
                .child(icon(glyph::CHEVRON_DOWN, 11.0, |p| p.muted)),
        )
        .popup_style(move |s| {
            s.bg(ui().card)
                .border_1()
                .border_color(ui().border)
                .rounded(px(8.0))
                .p(px(4.0))
        })
        .list_style(move |s| s.gap(px(1.0)))
}

/// A toast pinned to the bottom of the window.
pub fn toast_bubble(
    text: impl IntoReactive<SharedString>,
    error: impl IntoReactive<bool>,
) -> impl IntoElement {
    let enter = if crate::theme::animations_enabled() {
        motion().entering(MotionPreset::FadeInUp.spec().timing(with_duration))
    } else {
        motion()
    };
    let text = text.into_reactive();
    let error = error.into_reactive();
    view()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(20.0))
        .items_center()
        .child(
            view()
                .px(px(16.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(move || {
                    if ui().dark {
                        col(0x3A3A3A)
                    } else {
                        col(0x2B2B2B)
                    }
                })
                .border_1()
                .border_color(move || {
                    if error.get() {
                        ui().danger
                    } else {
                        ui().border
                    }
                })
                .bind_motion(&enter)
                .child(ui_text(
                    move || text.get(),
                    13.0,
                    Weight::Body,
                    |_| col(0xFFFFFF),
                )),
        )
}

/// A keyframe timing preset with a 180 ms duration.
pub fn with_duration(mut timing: KeyframeTiming) -> KeyframeTiming {
    timing.duration_ms = 180.0;
    timing
}
