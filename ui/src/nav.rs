//! Pages and the shared signal that says which one is open.

use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Dashboard,
    Performance,
    Battery,
    Display,
    Lighting,
    Graphics,
    Settings,
}

impl Page {
    pub fn from_id(id: &str) -> Option<Page> {
        Some(match id {
            "dashboard" => Page::Dashboard,
            "performance" => Page::Performance,
            "battery" => Page::Battery,
            "display" => Page::Display,
            "lighting" => Page::Lighting,
            "graphics" => Page::Graphics,
            "settings" => Page::Settings,
            _ => return None,
        })
    }
}

pub fn page() -> Signal<Page> {
    global::<Page>()
}
