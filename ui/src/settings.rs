//! The persisted settings: appearance, accent, language, animations, the
//! sampling interval and the custom tier's power limits.

use nsh_core::prelude::*;
use nsh_core::storage::Storage;
use serde::{Deserialize, Serialize};

use crate::i18n;
use crate::nav::Page;
use crate::theme;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `system`, `light` or `dark`.
    pub appearance: String,
    /// The accent's slug (`teal`, `blue`, …).
    pub theme_color: String,
    /// A language tag, or `None` to follow Windows.
    pub language: Option<String>,
    pub animations: bool,
    pub start_page: String,
    /// Milliseconds between dashboard samples.
    pub interval: u64,
    /// The power limits the Custom tier writes.
    pub custom_pl1: u8,
    pub custom_pl2: u8,
    pub custom_pl4: u8,
    /// The brightness step the keyboard page starts from (`1..=4`).
    pub kb_level: u8,
    /// The colour it applies, packed `0xRRGGBB`.
    pub kb_colour: u32,
    /// `solid`, `breathing` or `rainbow`.
    pub kb_effect: String,
    /// The carousel speed, `1..=8`.
    pub kb_speed: u8,
    /// The software colour preset the display page has applied.
    pub colour_preset: String,
    /// What the window's close button does: `ask` (once), `minimize` (to the
    /// tray) or `quit` (leave the app).
    pub close_action: String,
    /// Whether the system starts the app when the user logs in.
    pub launch_at_login: bool,
    /// Interface zoom: `system` (the default, 100 % on top of Windows' own
    /// scaling) or one of `50`, `75`, `100`, `150`, `175`, `200`.
    pub zoom: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: "system".to_owned(),
            theme_color: "orange".to_owned(),
            language: None,
            animations: true,
            start_page: "dashboard".to_owned(),
            interval: 1000,
            custom_pl1: 100,
            custom_pl2: 100,
            custom_pl4: 150,
            kb_level: 3,
            kb_colour: 0xFFFFFF,
            kb_effect: "solid".to_owned(),
            kb_speed: 3,
            colour_preset: "Off".to_owned(),
            close_action: "ask".to_owned(),
            launch_at_login: false,
            zoom: "system".to_owned(),
        }
    }
}

impl Settings {
    fn sanitize(&mut self) {
        if !matches!(self.appearance.as_str(), "system" | "light" | "dark") {
            self.appearance = "system".to_owned();
        }
        if theme::is_theme_color(&self.theme_color).is_none() {
            self.theme_color = "orange".to_owned();
        }
        if Page::from_id(&self.start_page).is_none() {
            self.start_page = "dashboard".to_owned();
        }
        self.interval = self.interval.clamp(500, 10_000);
        self.kb_level = self.kb_level.clamp(1, rm_types::KEYBOARD_MAX_LEVEL);
        self.kb_colour &= 0x00FF_FFFF;
        if rm_types::KeyboardEffect::from_slug(&self.kb_effect).is_none() {
            self.kb_effect = rm_types::KeyboardEffect::Solid.slug().to_owned();
        }
        self.kb_speed = self.kb_speed.clamp(1, 8);
        if !matches!(self.close_action.as_str(), "ask" | "minimize" | "quit") {
            self.close_action = "ask".to_owned();
        }
        if !matches!(
            self.zoom.as_str(),
            "system" | "50" | "75" | "100" | "150" | "175" | "200"
        ) {
            self.zoom = "system".to_owned();
        }
        if rm_core::colour::preset(&self.colour_preset).is_none() && self.colour_preset != "Off" {
            self.colour_preset = "Off".to_owned();
        }
    }

    /// The zoom the interface is drawn at: `system` is 1.0 because nsh
    /// already follows the display's DPI and Windows' text scale.
    pub fn zoom_factor(&self) -> f32 {
        match self.zoom.as_str() {
            "50" => 0.5,
            "75" => 0.75,
            "100" | "system" => 1.0,
            "150" => 1.5,
            "175" => 1.75,
            "200" => 2.0,
            _ => 1.0,
        }
    }

    /// The keyboard effect the lighting page applies.
    pub fn kb_effect(&self) -> rm_types::KeyboardEffect {
        rm_types::KeyboardEffect::from_slug(&self.kb_effect)
            .unwrap_or(rm_types::KeyboardEffect::Solid)
    }

    pub fn start_page(&self) -> Page {
        Page::from_id(&self.start_page).unwrap_or(Page::Dashboard)
    }

    pub fn theme_color(&self) -> theme::ThemeColor {
        theme::is_theme_color(&self.theme_color).unwrap_or_default()
    }

    pub fn load() -> Settings {
        let mut settings = Storage::get_item("settings")
            .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
            .unwrap_or_default();
        settings.sanitize();
        settings
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string(self) {
            let _ = Storage::set_item("settings", json);
        }
    }
}

pub fn settings() -> Signal<Settings> {
    global::<Settings>()
}

/// Applies `settings` to the whole interface and persists them.
pub fn update(next: Settings) {
    settings().set(next.clone());
    apply(&next);
    next.save();
}

pub fn change(f: impl FnOnce(&mut Settings)) {
    let mut next = settings().get();
    f(&mut next);
    update(next);
}

/// Switches between the light and the dark theme in one press, from whichever
/// of the two the interface is drawn in now.
pub fn toggle_theme() {
    let dark = theme::ui().dark;
    change(|settings| {
        settings.appearance = if dark { "light" } else { "dark" }.to_owned();
    });
}

/// Applies every setting to the live app.
pub fn apply(settings: &Settings) {
    nsh_core::prelude::set_color_scheme(match settings.appearance.as_str() {
        "dark" => Appearance::Dark,
        "light" => Appearance::Light,
        _ => Appearance::System,
    });
    theme::set_theme_color(settings.theme_color());
    theme::set_animations(settings.animations);
    i18n::apply_locale(settings.language.as_deref());
}
