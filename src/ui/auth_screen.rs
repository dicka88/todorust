use nsh_base::{input, title_bar};
use nsh_core::prelude::*;

use crate::state::{AppState, AppearanceMode};
use crate::ui::{icons, palette};

pub fn auth_screen(state: AppState) -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .bg(palette::SIDEBAR_BG)
        .child(
            title_bar().h(px(38.0)).child(
                view()
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .px_4()
                    .child(theme_pill(state)),
            ),
        )
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .p_6()
                .child(
                    view()
                        .w(px(420.0))
                        .p_7()
                        .gap_4()
                        .rounded(px(14.0))
                        .bg(palette::SURFACE)
                        .border_1()
                        .border_color(palette::BORDER)
                        .shadow_lg()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .child(icons::logo(44.0))
                                .child(
                                    view()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            text("Todorust")
                                                .text_size(px(22.0))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(palette::TEXT),
                                        )
                                        .child(
                                            text("A fast, native client for your Todoist account")
                                                .text_size(px(12.5))
                                                .text_color(palette::TEXT_SECONDARY),
                                        ),
                                ),
                        )
                        .child(
                            text(
                                "Paste your API token. You find it in Todoist under Settings → Integrations → Developer.",
                            )
                            .text_size(px(13.0))
                            .text_color(palette::TEXT_SECONDARY),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(icons::key_round(13.0, palette::TEXT_MUTED))
                                        .child(
                                            text("API token")
                                                .text_size(px(12.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette::TEXT),
                                        ),
                                )
                                .child(
                                    view()
                                        .test_id("auth-token-input")
                                        .h(px(40.0))
                                        .px_3()
                                        .rounded(px(8.0))
                                        .bg(palette::INPUT_BG)
                                        .border_1()
                                        .border_color(palette::BORDER_STRONG)
                                        .justify_center()
                                        .child(
                                            input()
                                                .value(move || state.auth_input.get())
                                                .placeholder("Paste your token")
                                                .placeholder_color(color(palette::TEXT_MUTED))
                                                .text_size(px(13.0))
                                                .text_color(palette::TEXT)
                                                .masked(true)
                                                .auto_focus(true)
                                                .auto_correct(false)
                                                .auto_capitalize(AutoCapitalize::None)
                                                .on_change(move |v: &str| {
                                                    state.auth_input.set(v.to_owned());
                                                })
                                                .on_submit(move |_: &str| state.connect_token()),
                                        ),
                                ),
                        )
                        .child(when(
                            move || state.auth_error.get().is_some(),
                            move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .p_3()
                                    .rounded(px(8.0))
                                    .bg(palette::DATE_OVERDUE.opacity(0.10))
                                    .border_1()
                                    .border_color(palette::DATE_OVERDUE.opacity(0.35))
                                    .child(icons::alert_circle(15.0, palette::DATE_OVERDUE))
                                    .child(
                                        text(move || {
                                            state.auth_error.get().unwrap_or_default()
                                        })
                                        .flex_1()
                                        .text_size(px(12.0))
                                        .text_color(palette::DATE_OVERDUE),
                                    )
                            },
                        ))
                        .child(
                            view()
                                .test_id("auth-submit-btn")
                                .h(px(40.0))
                                .rounded(px(8.0))
                                .bg(palette::brand())
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .transition_colors()
                                .duration(120.0)
                                .opacity(move || {
                                    if state.auth_busy.get() {
                                        0.65_f32
                                    } else {
                                        1.0_f32
                                    }
                                })
                                .hover(|s| s.bg(palette::brand_hover()))
                                .active(|s| s.scale(0.98))
                                .on_press(move || state.connect_token())
                                .child(
                                    text(move || {
                                        if state.auth_busy.get() {
                                            "Memverifikasi..."
                                        } else {
                                            "Log in with token"
                                        }
                                    })
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette::ON_BRAND),
                                ),
                        )
                        .child(
                            text("Kept in the macOS Keychain on this Mac")
                                .text_size(px(11.0))
                                .text_color(palette::TEXT_MUTED),
                        ),
                ),
        )
}

pub fn theme_pill(state: AppState) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded(px(7.0))
        .bg(palette::MUTED_BG)
        .border_1()
        .border_color(palette::BORDER)
        .child(mode_btn(state, AppearanceMode::System))
        .child(mode_btn(state, AppearanceMode::Light))
        .child(mode_btn(state, AppearanceMode::Dark))
}

fn mode_btn(state: AppState, mode: AppearanceMode) -> impl IntoElement {
    let icon_color = move || {
        if state.appearance_mode.get() == mode {
            palette::TEXT
        } else {
            palette::TEXT_MUTED
        }
    };

    view()
        .test_id(match mode {
            AppearanceMode::System => "theme-system",
            AppearanceMode::Light => "theme-light",
            AppearanceMode::Dark => "theme-dark",
        })
        .h(px(22.0))
        .px(px(7.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .transition_colors()
        .duration(120.0)
        .bg(move || {
            if state.appearance_mode.get() == mode {
                palette::SEGMENT_ACTIVE
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .border_1()
        .border_color(move || {
            if state.appearance_mode.get() == mode {
                palette::BORDER_STRONG
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|s| s.bg(palette::SEGMENT_ACTIVE.opacity(0.65)))
        .on_press(move || state.set_appearance(mode))
        .child(match mode {
            AppearanceMode::System => icons::monitor(12.0, icon_color).into_element(),
            AppearanceMode::Light => icons::sun(12.0, icon_color).into_element(),
            AppearanceMode::Dark => icons::moon(12.0, icon_color).into_element(),
        })
}
