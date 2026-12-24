//! RMechrevo's palette and typography.
//!
//! A quiet, dark-capable shell: one accent for emphasis and for the live
//! gauges, muted surfaces for the cards and a border that stays visible in
//! both appearances.

use nsh_core::EllipsizeMode;
use nsh_core::element::StyleRefinement;
use nsh_core::prelude::*;

/// The colors one frame draws with.
#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub shell: Hsla,
    pub page: Hsla,
    pub card: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub subtle: Hsla,
    pub hover: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub track: Hsla,
    pub danger: Hsla,
    pub success: Hsla,
}

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// A palette color from a packed `0xRRGGBB` value.
pub fn rgb_hex(hex: u32) -> Hsla {
    col(hex)
}

fn light() -> Palette {
    Palette {
        dark: false,
        shell: col(0xF4F4F5),
        page: col(0xFAFAFA),
        card: col(0xFFFFFF),
        border: col(0xE4E4E7),
        text: col(0x18181B),
        muted: col(0x71717A),
        subtle: col(0xF1F1F3),
        hover: col(0xEFEFF1),
        accent: col(0x0E7490),
        accent_text: col(0xFFFFFF),
        track: col(0xE8E8EB),
        danger: col(0xB91C1C),
        success: col(0x15803D),
    }
}

fn dark_palette() -> Palette {
    Palette {
        dark: true,
        shell: col(0x18181B),
        page: col(0x1C1C1F),
        card: col(0x232327),
        border: col(0x303036),
        text: col(0xF4F4F5),
        muted: col(0x9C9CA6),
        subtle: col(0x2A2A2F),
        hover: col(0x303036),
        accent: col(0x22D3EE),
        accent_text: col(0x083344),
        track: col(0x2E2E34),
        danger: col(0xF87171),
        success: col(0x4ADE80),
    }
}

/* ------------------------------------------------------------ accents */

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ThemeColor {
    #[default]
    Teal,
    Blue,
    Green,
    Orange,
    Purple,
    Pink,
    Red,
}

#[derive(Clone, Copy)]
pub struct ThemeColorOption {
    pub id: ThemeColor,
    pub name: &'static str,
    pub slug: &'static str,
    pub light: u32,
    pub dark: u32,
}

pub const THEME_COLORS: [ThemeColorOption; 7] = [
    ThemeColorOption {
        id: ThemeColor::Teal,
        name: "Teal",
        slug: "teal",
        light: 0x0E7490,
        dark: 0x22D3EE,
    },
    ThemeColorOption {
        id: ThemeColor::Blue,
        name: "Blue",
        slug: "blue",
        light: 0x1D4ED8,
        dark: 0x60A5FA,
    },
    ThemeColorOption {
        id: ThemeColor::Green,
        name: "Green",
        slug: "green",
        light: 0x15803D,
        dark: 0x4ADE80,
    },
    ThemeColorOption {
        id: ThemeColor::Orange,
        name: "Orange",
        slug: "orange",
        light: 0xC2410C,
        dark: 0xFB923C,
    },
    ThemeColorOption {
        id: ThemeColor::Purple,
        name: "Purple",
        slug: "purple",
        light: 0x6D28D9,
        dark: 0xA78BFA,
    },
    ThemeColorOption {
        id: ThemeColor::Pink,
        name: "Pink",
        slug: "pink",
        light: 0xBE185D,
        dark: 0xF472B6,
    },
    ThemeColorOption {
        id: ThemeColor::Red,
        name: "Red",
        slug: "red",
        light: 0xB91C1C,
        dark: 0xF87171,
    },
];

pub fn is_theme_color(id: &str) -> Option<ThemeColor> {
    THEME_COLORS
        .iter()
        .find(|option| option.slug == id)
        .map(|option| option.id)
}

pub fn theme_color() -> Signal<ThemeColor> {
    global::<ThemeColor>()
}

pub fn set_theme_color(color: ThemeColor) {
    theme_color().set(color);
}

/* ---------------------------------------------------------------- motion */

#[derive(Clone, Copy)]
struct Animations(bool);

impl Default for Animations {
    fn default() -> Self {
        Self(true)
    }
}

pub fn animations_enabled() -> bool {
    global::<Animations>().get().0
}

pub fn set_animations(enabled: bool) {
    global::<Animations>().set(Animations(enabled));
}

fn animated() -> bool {
    animations_enabled() && !reduce_motion()
}

/// Eases `s`'s colors (or every animated property) over `ms`.
pub fn transition_style(s: StyleRefinement, ms: f32, colors_only: bool) -> StyleRefinement {
    if !animated() {
        return s;
    }
    let s = if colors_only {
        s.transition_colors()
    } else {
        s.transition_all()
    };
    s.duration(ms).ease_out()
}

pub trait MotionStyle: Styled + Sized {
    fn motion(self, ms: f32) -> Self {
        self.style_with(move |s| transition_style(s, ms, false))
    }
}

impl<T: Styled> MotionStyle for T {}

/* ------------------------------------------------------------ typography */

pub const FONT_ICON: &str = "Segoe Fluent Icons";
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";

pub fn ui_font() -> Option<String> {
    None
}

pub fn body_weight() -> FontWeight {
    FontWeight(400)
}

/// A designed point size.
pub fn fs(size: f32) -> f32 {
    size
}

pub fn tracking() -> f32 {
    0.0
}

#[derive(Clone)]
pub enum Weight {
    Body,
    Fixed(u16),
}

pub fn apply_text_style(
    s: StyleRefinement,
    size: f32,
    weight: &Weight,
    color: impl Fn(&Palette) -> Hsla,
) -> StyleRefinement {
    let mut s = s
        .text_size(px(fs(size)))
        .letter_spacing(px(tracking()))
        .text_color(color(&ui()));
    if let Some(family) = ui_font() {
        s = s.font_family(SharedString::from(family));
    }
    let weight = match weight {
        Weight::Body => body_weight().0,
        Weight::Fixed(w) => *w,
    };
    s.font_weight(FontWeight(weight))
}

pub fn ui_text(
    content: impl IntoReactive<SharedString>,
    size: f32,
    weight: Weight,
    color: impl Fn(&Palette) -> Hsla + 'static,
) -> Text {
    text(content).style_with(move |s| apply_text_style(s, size, &weight, &color))
}

/// One line, ellipsis, able to shrink inside its row.
pub trait Ellipsis: Sized {
    fn ellipsis(self) -> Self;
}

impl Ellipsis for Text {
    fn ellipsis(self) -> Self {
        self.number_of_lines(1)
            .text_overflow(EllipsizeMode::Tail)
            .flex_shrink(1.0)
            .min_w(px(0.0))
    }
}

/* --------------------------------------------------------------- palette */

/// Mixes `color` into `base` by `amount` in sRGB.
pub fn wash(base: Hsla, color: Hsla, amount: f32) -> Hsla {
    let amount = amount.clamp(0.0, 1.0);
    let a: Rgba = base.into();
    let b: Rgba = color.into();
    let lerp = |x: f32, y: f32| (x + (y - x) * amount).clamp(0.0, 1.0);
    Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: a.a,
    }
    .into()
}

fn palette(option: ThemeColorOption, dark: bool) -> Palette {
    let base = if dark { dark_palette() } else { light() };
    let accent = col(if dark { option.dark } else { option.light });
    let accent_text = if dark {
        wash(col(0x000000), accent, 0.12)
    } else {
        col(0xFFFFFF)
    };
    Palette {
        dark,
        accent,
        accent_text,
        ..base
    }
}

pub fn ui() -> Palette {
    let option = THEME_COLORS
        .iter()
        .find(|option| option.id == theme_color().get())
        .copied()
        .unwrap_or(THEME_COLORS[0]);
    palette(option, dark())
}
