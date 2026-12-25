//! The pieces every page is built from: the Fluent icon font, headings, cards,
//! gauges, segmented buttons, sliders, pills and the toast.

use nsh_base::{SliderValue, slider};
use nsh_core::BoxShadow;
use nsh_core::TransformKind;
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

use crate::state::ComboKind;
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
    /// A sun: the theme is dark, so the press goes to the light one.
    pub const SUN: &str = "\u{E706}";
    /// A moon: the theme is light, so the press goes to the dark one.
    pub const MOON: &str = "\u{E708}";
}

/// The four performance tiers' icons, drawn as inline SVG so they sit beside
/// their labels at any size and follow the segment's text color (`currentColor`).
pub mod tier_icon {
    /// A moon: the quiet tier.
    pub const SILENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>"##;
    /// A half-lit disc: the middle tier, neither cool nor loud.
    pub const BALANCED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="8.5"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor" stroke="none"/></svg>"##;
    /// A bolt: the fast tier.
    pub const TURBO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M13.2 2.5 5 13.8h5.4L9.6 21.5 18.5 10h-5.6z" fill="currentColor"/></svg>"##;
    /// Three sliders: the tier of your own numbers.
    pub const CUSTOM: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M6 3.5v4.9M6 12.6v7.9M12 3.5v8.9M12 16.6v3.9M18 3.5v2.9M18 10.6v9.9"/><circle cx="6" cy="10.5" r="2.1"/><circle cx="12" cy="14.5" r="2.1"/><circle cx="18" cy="8.5" r="2.1"/></svg>"##;
}

pub fn icon(
    glyph: impl IntoReactive<SharedString>,
    size: f32,
    color: impl Fn(&Palette) -> Hsla + 'static,
) -> Text {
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
            // The heading's accent bar: a gradient whose brightest stop slides
            // along while animations are on.
            view()
                .w(px(4.0))
                .h(px(34.0))
                .rounded(px(2.0))
                .flex_shrink_0()
                .bg_linear_to_b()
                .gradient_from(move || ui().accent)
                .gradient_via(move || wash(ui().accent, col(0xFFFFFF), 0.55))
                .gradient_to(move || ui().accent)
                .gradient_via_position(move || percentage(crate::state::phase()))
                .child(view()),
        )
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
    surface(title, caption, body, None)
}

/// A card that takes the height of the row it sits in, so the cards of one row
/// end flush at any window size. `id` is the id tests measure it by.
pub fn card_fill(
    id: &'static str,
    title: impl IntoReactive<SharedString>,
    caption: Option<std::rc::Rc<dyn Fn() -> String>>,
    body: impl IntoElement,
) -> impl IntoElement {
    surface(title, caption, body, Some(id))
}

fn surface(
    title: impl IntoReactive<SharedString>,
    caption: Option<std::rc::Rc<dyn Fn() -> String>>,
    body: impl IntoElement,
    id: Option<&'static str>,
) -> impl IntoElement {
    let title = title.into_reactive();
    let mut card = view();
    if let Some(id) = id {
        // A stretching card is a flex item of its row: `flex_1` makes it fill
        // the height the row settled on, whatever the window is.
        card = card.test_id(id).flex_1().min_h(px(0.0));
    }
    card.flex_col()
        .bg(move || ui().card)
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(10.0))
        .p(px(16.0))
        .gap(px(12.0))
        .motion(220.0)
        .hover(|style| {
            style
                .border_color(move || wash(ui().border, ui().accent, 0.55))
                .bg(move || wash(ui().card, ui().accent, 0.035))
        })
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

/// A percentage (0..100) as the bar's ratio (0..1).
fn percent_ratio(percent: f32) -> f32 {
    (percent / 100.0).clamp(0.0, 1.0)
}

/// A horizontal gauge: a track and a fill whose width follows `ratio`, which is
/// 0..1 — a load or a duty percentage goes through [`percent_ratio`] first.
/// A new ratio eases in over [`BAR_EASE_MS`] instead of jumping.
pub fn bar(
    ratio: impl Fn() -> f32 + Copy + 'static,
    height: f32,
    color: impl Fn(&Palette) -> Hsla + Copy + 'static,
) -> impl IntoElement {
    let target = move || ratio().clamp(0.0, 1.0).max(0.015);
    // The fill spans the track and is scaled from its left edge by an animated
    // value: the width moves on the animation graph, so a sample that lands
    // mid-way continues from where the fill is on screen.
    let scale = animated_value(target());
    effect(move || {
        let next = target();
        untracked(|| {
            if reduce_motion() || !crate::theme::animations_enabled() {
                scale.set(next);
            } else {
                let _ = scale.timing(next, BAR_EASE_MS, Easing::EaseOut);
            }
        });
    });
    view()
        .h(px(height))
        .w_full()
        .rounded(px(height / 2.0))
        .bg(move || ui().track)
        .overflow_hidden()
        .child(
            view()
                .h(px(height))
                .w(relative(1.0))
                .origin_left()
                .bind_transform(TransformKind::ScaleX, &scale)
                .rounded(px(height / 2.0))
                .bg(move || color(&ui())),
        )
}

/// How long a gauge's fill takes to reach a new ratio. The dashboard samples
/// once a second, so the move settles before the next value arrives.
const BAR_EASE_MS: f32 = 450.0;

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
        // `value` is a percentage, the bar wants a 0..1 ratio.
        .child(bar(move || percent_ratio(value()), 6.0, color))
}

/* -------------------------------------------------------------- controls */

/// A segmented button: the selected one fills with the accent. `icon` is an SVG
/// document drawn before the label (the tier icons), in the label's color.
pub fn segment(
    icon: Option<&'static str>,
    label: impl IntoReactive<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let label = label.into_reactive();
    let tint = move |p: &Palette| if selected() { p.accent_text } else { p.text };
    let mut parts: Vec<AnyElement> = Vec::new();
    if let Some(markup) = icon {
        parts.push(
            svg(ImageSrc::svg_markup(markup))
                .w(px(15.0))
                .h(px(15.0))
                .flex_shrink_0()
                .text_color(move || AdaptiveColor::from(tint(&ui())))
                .into_element(),
        );
    }
    parts.push(ui_text(move || label.get(), 12.0, Weight::Fixed(600), tint).into_element());
    view()
        .role(AccessibilityRole::Button)
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(7.0))
        .items_center()
        .justify_center()
        .bg(move || if selected() { ui().accent } else { ui().subtle })
        .motion(140.0)
        .hover(move |s| s.bg(move || if selected() { ui().accent } else { ui().hover }))
        .active(|s| s.opacity(0.75))
        .on_press(on_press)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .children(parts),
        )
}

/// A slider's ends and the step it snaps to.
#[derive(Clone, Copy)]
pub struct SliderRange {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

pub const fn slider_range(min: f32, max: f32, step: f32) -> SliderRange {
    SliderRange { min, max, step }
}

/// A labelled slider with its reading on the right; the track fills the row.
/// The row follows the pointer while it drags and calls `on_commit` once, when
/// the pointer is released: a drag writes nothing until it ends.
pub fn slider_row(
    id: &'static str,
    label: impl IntoReactive<SharedString>,
    value: impl Fn() -> f32 + Copy + 'static,
    range: SliderRange,
    unit: &'static str,
    on_commit: impl Fn(f32) + Copy + 'static,
) -> impl IntoElement {
    let label = label.into_reactive();
    let named = label.clone();
    // What the row shows: the value under the pointer while a drag is in
    // flight, the applied one otherwise.
    let shown = move || crate::state::slider_value(id, value());
    view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            ui_text(move || label.get(), 12.0, Weight::Body, |p| p.muted)
                .w(px(140.0))
                .flex_shrink_0()
                .ellipsis(),
        )
        .child(
            view().flex_1().child(
                slider()
                    .min(f64::from(range.min))
                    .max(f64::from(range.max))
                    .step(f64::from(range.step))
                    .value(move || SliderValue::Single(f64::from(shown())))
                    .accessibility_label(move || Some(named.get()))
                    .track_style(move |style| style.w(relative(1.0)).h(px(18.0)).justify_center())
                    .indicator_style(move |style| style.h(px(4.0)).rounded(px(2.0)).bg(ui().accent))
                    .thumb_style(move |style| {
                        style
                            .size(px(14.0))
                            .rounded(px(7.0))
                            .bg(ui().accent)
                            .border_2()
                            .border_color(ui().card)
                    })
                    // Every move of the drag only moves the row.
                    .on_change(move |next: &SliderValue| {
                        if let SliderValue::Single(next) = next {
                            crate::state::drag_slider(id, *next as f32);
                        }
                    })
                    // The pointer lifted (or a key stepped): the one command.
                    .on_change_end(move |next: &SliderValue| {
                        if let SliderValue::Single(next) = next {
                            crate::state::release_slider(id);
                            on_commit(*next as f32);
                        }
                    }),
            ),
        )
        .child(
            ui_text(
                move || {
                    let value = shown();
                    if (value.fract()).abs() < 0.01 {
                        format!("{value:.0} {unit}")
                    } else {
                        format!("{value:.1} {unit}")
                    }
                },
                12.0,
                Weight::Fixed(600),
                |p| p.text,
            )
            .w(px(72.0))
            .flex_shrink_0()
            .justify_end(),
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
        .bg_linear_to_r()
        .gradient_from(move || {
            if primary {
                wash(ui().accent, col(0xFFFFFF), 0.16)
            } else {
                ui().subtle
            }
        })
        .gradient_via(move || if primary { ui().accent } else { ui().subtle })
        .gradient_to(move || {
            if primary {
                wash(ui().accent, col(0x000000), 0.10)
            } else {
                ui().subtle
            }
        })
        .style_when(move || !for_style.get(), |s| s.opacity(0.45))
        .motion(160.0)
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

/// A drop-down trigger: shows the current choice and a chevron; pressing it
/// measures its own frame and opens the list drawn by [`dropdown_layer`],
/// which lives inside the zoom stage so it scales with the page.
pub fn combo(kind: ComboKind, test_id: &'static str) -> impl IntoElement {
    let anchor = element_ref();
    view()
        .role(AccessibilityRole::Button)
        .test_id(test_id)
        .label(move || crate::state::combo_label(kind))
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.has_popup = true;
            state.expanded = Some(
                crate::state::open_combo()
                    .map(|(open, ..)| open == kind)
                    .unwrap_or(false),
            );
            state
        })
        .element_ref(&anchor)
        .on_press(move || {
            spawn(async move {
                if let Some(measure) = anchor.measure().await {
                    let x = measure.page.x.0;
                    let top = measure.page.y.0;
                    let height = measure.frame.size.height.0;
                    let width = measure.frame.size.width.0;
                    crate::state::show_combo(kind, x, top, top + height + 4.0, width);
                }
            });
        })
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
        .motion(160.0)
        .hover(|style| style.border_color(move || wash(ui().border, ui().accent, 0.55)))
        .child(ui_text(
            move || crate::state::combo_label(kind),
            12.0,
            Weight::Fixed(600),
            |p| p.text,
        ))
        .child(icon(glyph::CHEVRON_DOWN, 11.0, |p| p.muted))
}

/// The open drop-down's list, laid over the page inside the zoom stage: a
/// click-catcher that closes it and the list itself, placed at the trigger's
/// measured position (below it, or above when there is no room below).
pub fn dropdown_layer() -> impl IntoElement {
    when(crate::state::combo_visible, move || {
        let Some((kind, x, top, bottom, width)) = crate::state::open_combo() else {
            return view().into_element();
        };
        // The list fades in as it appears and out again while the ticker
        // keeps it around for the length of the exit.
        let fade = if crate::theme::animations_enabled() {
            motion().entering(MotionPreset::FadeIn.spec().timing(with_duration))
        } else {
            motion()
        };
        effect(move || {
            if crate::state::combo_leaving() {
                let _ = fade.play(MotionPreset::FadeOut.spec().timing(with_duration));
            }
        });
        let options = crate::state::combo_options(kind);
        let current = crate::state::combo_value(kind);
        let list_height = options.len() as f32 * 33.0 + 8.0;
        let (_, stage_height) = crate::state::stage_size();
        let above = bottom + list_height > stage_height - 8.0;
        let y = if above {
            (top - list_height - 4.0).max(4.0)
        } else {
            bottom
        };
        view()
            .absolute()
            .left(px(0.0))
            .top(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            // A press that lands while the list fades out belongs to the page:
            // the catcher stops taking presses with the first frame.
            .child(
                view()
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .test_id("dropdown-catcher")
                    .pointer_events(move || {
                        if crate::state::combo_leaving() {
                            PointerEvents::None
                        } else {
                            PointerEvents::Auto
                        }
                    })
                    .on_press(crate::state::close_combo),
            )
            .child(
                view()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(width.max(120.0)))
                    .p(px(4.0))
                    .rounded(px(8.0))
                    .bg(move || ui().card)
                    .border_1()
                    .border_color(move || ui().border)
                    .shadow([BoxShadow {
                        offset_y: px(6.0),
                        blur: px(16.0),
                        color: col(0x000000).opacity(0.22).into(),
                        ..BoxShadow::default()
                    }])
                    .flex_col()
                    .gap(px(1.0))
                    .bind_motion(&fade)
                    // Fading out, the list takes no presses either.
                    .pointer_events(move || {
                        if crate::state::combo_leaving() {
                            PointerEvents::None
                        } else {
                            PointerEvents::Auto
                        }
                    })
                    .test_id("dropdown-list")
                    .children(options.into_iter().map(|(value, label)| {
                        let chosen = value == current;
                        let for_pick = value.clone();
                        let for_label = label.clone();
                        view()
                            .role(AccessibilityRole::Button)
                            .test_id(&format!("{}-{}", kind.id(), value))
                            .label(move || for_label.clone())
                            .on_press(move || crate::state::combo_pick(kind, &for_pick))
                            .h(px(32.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .items_center()
                            .justify_center()
                            .bg(move || {
                                if chosen {
                                    ui().subtle
                                } else {
                                    transparent_black()
                                }
                            })
                            .hover(move |style| style.bg(move || ui().hover))
                            .motion(120.0)
                            .child(ui_text(
                                move || label.clone(),
                                12.0,
                                Weight::Fixed(600),
                                move |p| {
                                    if chosen { p.accent } else { p.text }
                                },
                            ))
                    })),
            )
            .into_element()
    })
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

#[cfg(test)]
mod tests {
    use super::percent_ratio;

    /// The fill takes a 0..1 ratio: a percentage handed in as-is saturates the
    /// bar, which is how a 7 % load used to draw a full gauge.
    #[test]
    fn a_single_digit_load_is_a_sliver_of_the_bar() {
        assert!((percent_ratio(7.0) - 0.07).abs() < 1e-6);
        assert!(percent_ratio(1.0) < 0.02);
        assert_eq!(percent_ratio(0.0), 0.0);
        assert_eq!(percent_ratio(50.0), 0.5);
        assert_eq!(percent_ratio(100.0), 1.0);
        // Out of range values settle at the ends instead of overflowing.
        assert_eq!(percent_ratio(140.0), 1.0);
        assert_eq!(percent_ratio(-5.0), 0.0);
    }
}
