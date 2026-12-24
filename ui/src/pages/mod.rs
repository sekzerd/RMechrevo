//! The pages, one module each, and the switch the window renders.

use nsh_core::prelude::*;

use crate::nav::{Page, page};

mod battery;
mod dashboard;
mod display;
mod graphics;
mod lighting;
mod performance;
mod preferences;

pub fn page_content() -> AnyElement {
    dynamic(move || match page().get() {
        Page::Dashboard => dashboard::content().into_element(),
        Page::Performance => performance::content().into_element(),
        Page::Battery => battery::content().into_element(),
        Page::Display => display::content().into_element(),
        Page::Lighting => lighting::content().into_element(),
        Page::Graphics => graphics::content().into_element(),
        Page::Settings => preferences::content().into_element(),
    })
}
