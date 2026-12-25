//! The app root: the window, boot, and the page switch.

use nsh_core::desktop::{
    CloseReason, TitleBarOptions, TitleBarStyle, WindowAttributes, WindowPosition,
};
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::nav::page;
use crate::pages;
use crate::settings::{Settings, apply, settings};
use crate::shell;
use crate::state;
use crate::theme::{Weight, ui};
use crate::ui::button;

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
        // The window's handle, kept for the tray and the close button: it is
        // only reachable while rendering inside the window.
        state::remember_window(nsh_core::element::desktop::current_window());
        // The outer root takes the window's size; the stage inside is laid out
        // at size / zoom and scaled back up, so everything (title bar, rail,
        // pages, dialogs, the drop-downs) scales together.
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .relative()
            .overflow_hidden()
            .bg(move || ui().page)
            .on_layout(move |bounds: &Bounds<Points>| {
                state::set_viewport(bounds.size.width.0, bounds.size.height.0);
            })
            .child(
                view()
                    .flex_col()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(move || px(state::stage_size().0))
                    .h(move || px(state::stage_size().1))
                    .origin_top_left()
                    .scale(state::zoom_factor)
                    .child(
                        view()
                            .flex_col()
                            .flex_1()
                            .min_h(px(0.0))
                            .min_w(px(0.0))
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
                            .child(close_dialog())
                            .child(crate::ui::dropdown_layer())
                            .child(shell::toast_layer()),
                    ),
            )
    };
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(52.0));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    // The close button is answered by `request_close`: it either asks once,
    // hides the window in the tray or quits.
    attributes.close_on_press = Some(false);
    attributes.min_size = Some(Some(size(px(820.0), px(560.0))));
    window()
        .id("main")
        .title(move || tr("RMechrevo"))
        // `default_size` is in logical points, and this display runs at 150 %:
        // 946.7 x 666.7 pt is the 1420 x 1000 px window the design asks for.
        .default_size(size(px(946.7), px(666.7)))
        .default_position(WindowPosition::Center)
        .attributes(attributes)
        .on_close_press(|_: CloseReason| state::request_close())
        .content(content)
}

/// The question the first close press asks: stay in the tray or leave.
fn close_dialog() -> impl IntoElement {
    when(state::close_asking, move || {
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .justify_center()
            .bg(move || {
                if ui().dark {
                    crate::theme::rgb_hex(0x000000).opacity(0.45)
                } else {
                    crate::theme::rgb_hex(0x101318).opacity(0.32)
                }
            })
            .test_id("close-dialog")
            .child(
                view()
                    .flex_col()
                    .gap(px(14.0))
                    .w(px(400.0))
                    .p(px(20.0))
                    .rounded(px(12.0))
                    .bg(move || ui().card)
                    .border_1()
                    .border_color(move || ui().border)
                    .child(
                        crate::theme::ui_text(
                            move || tr("What should the close button do?"),
                            16.0,
                            Weight::Fixed(600),
                            |p| p.text,
                        )
                        .test_id("close-dialog-title"),
                    )
                    .child(
                        crate::theme::ui_text(
                            move || {
                                tr(
                                    "Minimizing keeps the app in the tray; quitting stops sampling and the tray icon goes away",
                                )
                            },
                            12.0,
                            Weight::Body,
                            |p| p.muted,
                        )
                        .number_of_lines(3),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(button(
                                move || tr("Minimize to tray"),
                                true,
                                true,
                                || state::answer_close(true),
                            ))
                            .child(button(
                                move || tr("Quit"),
                                false,
                                true,
                                || state::answer_close(false),
                            ))
                            .child(view().flex_1())
                            .child(button(
                                move || tr("Cancel"),
                                false,
                                true,
                                state::dismiss_close_question,
                            )),
                    ),
            )
    })
}
