//! The app root: the window, boot, and the page switch.

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes, WindowPosition};
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::nav::page;
use crate::pages;
use crate::settings::{Settings, apply, settings};
use crate::shell;
use crate::state;
use crate::theme::ui;

/// Loads the persisted settings, applies them and starts sampling.
fn boot() {
    let loaded = Settings::load();
    settings().set(loaded.clone());
    apply(&loaded);
    page().set(loaded.start_page());
    state::start_polling();
}

#[component]
pub fn App() -> impl IntoElement {
    boot();
    let content = move || {
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .bg(move || ui().page)
            .child(shell::title_bar_view())
            .child(
                view()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .child(shell::rail_view())
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .flex_col()
                            .child(pages::page_content()),
                    ),
            )
            .child(shell::hud_layer())
            .child(shell::toast_layer())
    };
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(52.0));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(820.0), px(560.0))));
    window()
        .id("main")
        .title(move || tr("RMechrevo"))
        .default_size(size(px(1040.0), px(720.0)))
        .default_position(WindowPosition::Center)
        .attributes(attributes)
        .content(content)
}
