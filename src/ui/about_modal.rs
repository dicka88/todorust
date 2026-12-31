//! The About dialog.

use nsh_core::prelude::*;

use crate::state::{AppState, clock_label};
use crate::ui::{icons, palette};

pub const APP_NAME: &str = "Todorust";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_BUILD: &str = "1";

pub fn about_modal(state: AppState) -> impl IntoElement {
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(130)
        .items_center()
        .justify_start()
        .pt(px(110.0))
        .bg(AdaptiveColor::new(rgba(0x00000044), rgba(0x00000074)))
        .on_press(move || state.close_about())
        .child(
            view()
                .test_id("about-modal")
                .w(px(390.0))
                .rounded(px(14.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .overflow_hidden()
                .flex_col()
                .on_press(|| {})
                // Close button corner
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .px_3()
                        .pt_3()
                        .child(
                            view()
                                .test_id("about-close")
                                .size(px(26.0))
                                .rounded(px(6.0))
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                                .on_press(move || state.close_about())
                                .child(icons::x(14.0, palette::TEXT_SECONDARY)),
                        ),
                )
                // Logo + title + version hero
                .child(
                    view()
                        .flex_col()
                        .items_center()
                        .px_6()
                        .pb_4()
                        .gap(px(6.0))
                        .child(icons::logo(72.0))
                        .child(
                            text(APP_NAME)
                                .mt_2()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette::TEXT),
                        )
                        .child(
                            view()
                                .px_2()
                                .py(px(3.0))
                                .rounded(px(6.0))
                                .bg(palette::accent_tint())
                                .child(
                                    text(format!("Version {APP_VERSION} (Build {APP_BUILD})"))
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette::accent_ink()),
                                ),
                        )
                        .child(
                            text("An independent client for Todoist, written in Rust. Not affiliated with Doist.")
                                .text_size(px(12.0))
                                .text_color(palette::TEXT_SECONDARY),
                        ),
                )
                // Specs / architecture card
                .child(
                    view()
                        .mx_5()
                        .p_3()
                        .gap(px(6.0))
                        .flex_col()
                        .rounded(px(10.0))
                        .bg(palette::SIDEBAR_BG)
                        .border_1()
                        .border_color(palette::BORDER)
                        .child(info_row("API", "Todoist API v1"))
                        .child(info_row("Storage", "SQLite local cache"))
                        .child(info_row("Security", "macOS Keychain"))
                        .child(info_row("Engine", "Single-process native AppKit")),
                )
                // Compact keyboard shortcuts strip
                .child(
                    view()
                        .px_5()
                        .pt_3()
                        .pb_4()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            text("SHORTCUTS")
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::TEXT_MUTED),
                        )
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(6.0))
                                .child(shortcut_chip("Q", "Quick Add"))
                                .child(shortcut_chip("⌘K", "Commands"))
                                .child(shortcut_chip("⇧V", "Board"))
                                .child(shortcut_chip("M", "Sidebar"))
                                .child(shortcut_chip("⌘R", "Sync"))
                                .child(shortcut_chip("⌘⇧L", "Theme")),
                        ),
                )
                // Footer
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_5()
                        .py_3()
                        .border_t_1()
                        .border_t_color(palette::BORDER)
                        .child(
                            text(move || {
                                if let Some(ts) = state.last_synced_at.get() {
                                    format!("Last synced {}", clock_label(ts, chrono::Local::now()))
                                } else {
                                    "Offline / not synced".to_owned()
                                }
                            })
                            .text_size(px(11.5))
                            .text_color(palette::TEXT_MUTED),
                        )
                        .child(
                            view()
                                .h(px(28.0))
                                .px_4()
                                .rounded(px(6.0))
                                .bg(palette::brand())
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette::brand_hover()))
                                .on_press(move || state.close_about())
                                .child(
                                    text("Done")
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette::ON_BRAND),
                                ),
                        ),
                ),
        )
}

fn info_row(label: &'static str, value: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            text(label)
                .text_size(px(12.0))
                .text_color(palette::TEXT_SECONDARY),
        )
        .child(
            text(value)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette::TEXT),
        )
}

fn shortcut_chip(key: &'static str, desc: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .bg(palette::MUTED_BG)
        .child(
            text(key)
                .text_size(px(10.5))
                .font_weight(FontWeight::BOLD)
                .text_color(palette::TEXT),
        )
        .child(
            text(desc)
                .text_size(px(10.5))
                .text_color(palette::TEXT_SECONDARY),
        )
}
