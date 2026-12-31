//! Modal to create or edit a Todoist project with color swatch & favorite toggle.

use nsh_base::input;
use nsh_core::prelude::*;

use crate::api::project_color_hex;
use crate::state::AppState;
use crate::ui::{icons, palette};

const COLOR_CHOICES: &[(&str, &str)] = &[
    ("red", "Red"),
    ("orange", "Orange"),
    ("yellow", "Yellow"),
    ("green", "Green"),
    ("teal", "Teal"),
    ("blue", "Blue"),
    ("grape", "Grape"),
    ("magenta", "Magenta"),
    ("charcoal", "Charcoal"),
];

pub fn create_project_modal(state: AppState) -> impl IntoElement {
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(110)
        .items_center()
        .justify_start()
        .pt(px(120.0))
        .bg(AdaptiveColor::new(rgba(0x00000044), rgba(0x00000074)))
        .on_press(move || state.close_create_project())
        .child(
            view()
                .test_id("create-project-modal")
                .w(px(420.0))
                .rounded(px(12.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .overflow_hidden()
                .flex_col()
                .on_press(|| {})
                .child(
                    view()
                        .h(px(44.0))
                        .px_4()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_b_color(palette::BORDER)
                        .child(
                            text(move || {
                                let parent = state.new_project_parent.get().and_then(|id| {
                                    state.projects.get().into_iter().find(|p| p.id == id)
                                });
                                match parent {
                                    _ if state.edit_project_id_modal.get().is_some() => {
                                        "Edit project".to_owned()
                                    }
                                    Some(parent) => format!("Add project under {}", parent.name),
                                    None => "Add project".to_owned(),
                                }
                            })
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette::TEXT),
                        )
                        .child(
                            view()
                                .size(px(26.0))
                                .rounded(px(6.0))
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                                .on_press(move || state.close_create_project())
                                .child(icons::x(14.0, palette::TEXT_SECONDARY)),
                        ),
                )
                .child(
                    view()
                        .p_4()
                        .gap_4()
                        .flex_col()
                        .child(
                            view()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    text("Name")
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette::TEXT),
                                )
                                .child(
                                    view()
                                        .h(px(36.0))
                                        .px_3()
                                        .rounded(px(8.0))
                                        .bg(palette::INPUT_BG)
                                        .border_1()
                                        .border_color(palette::BORDER_STRONG)
                                        .justify_center()
                                        .child(
                                            input()
                                    .test_id("project-name")
                                                .value(move || state.new_project_name.get())
                                                .placeholder("Project name...")
                                                .placeholder_color(color(palette::TEXT_MUTED))
                                                .text_size(px(13.0))
                                                .text_color(palette::TEXT)
                                                .auto_focus(true)
                                                .on_change(move |v: &str| {
                                                    state.new_project_name.set(v.to_owned());
                                                })
                                                .on_submit(move |_: &str| state.create_project()),
                                        ),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    text("Color")
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette::TEXT),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap(px(8.0))
                                        .children(COLOR_CHOICES.iter().map(|&(key, _label)| {
                                            let hex = project_color_hex(Some(key));
                                            let swatch = AdaptiveColor::from(rgb(hex));
                                            view()
                                                .size(px(28.0))
                                                .rounded_full()
                                                .bg(swatch)
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .border_2()
                                                .border_color(move || {
                                                    if state.new_project_color.get() == key {
                                                        palette::TEXT
                                                    } else {
                                                        AdaptiveColor::TRANSPARENT
                                                    }
                                                })
                                                .on_press(move || {
                                                    state.new_project_color.set(key.to_owned());
                                                })
                                                .child(when(
                                                    move || state.new_project_color.get() == key,
                                                    || icons::check(12.0, palette::ON_BRAND),
                                                ))
                                        })),
                                ),
                        )
                        // Add to Favorites toggle row
                        .child(
                            view()
                                .h(px(36.0))
                                .px_3()
                                .rounded(px(8.0))
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .cursor_pointer()
                                .bg(palette::MUTED_BG)
                                .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                                .on_press(move || state.new_project_favorite.update(|v| *v = !*v))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            when(
                                                move || state.new_project_favorite.get(),
                                                || icons::star_filled_gold(14.0),
                                            )
                                            .otherwise(|| {
                                                icons::star(14.0, palette::TEXT_SECONDARY)
                                            }),
                                        )
                                        .child(
                                            text("Add to favorites")
                                                .text_size(px(12.5))
                                                .text_color(palette::TEXT),
                                        ),
                                )
                                .child(
                                    view()
                                        .w(px(34.0))
                                        .h(px(20.0))
                                        .p(px(2.0))
                                        .rounded_full()
                                        .flex_row()
                                        .items_center()
                                        .justify_start()
                                        .bg(move || {
                                            if state.new_project_favorite.get() {
                                                palette::brand()
                                            } else {
                                                palette::BORDER_STRONG
                                            }
                                        })
                                        .child(
                                            view()
                                                .size(px(16.0))
                                                .rounded_full()
                                                .bg(white())
                                                .ml(move || {
                                                    if state.new_project_favorite.get() {
                                                        px(14.0)
                                                    } else {
                                                        px(0.0)
                                                    }
                                                }),
                                        ),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_4()
                        .py_3()
                        .border_t_1()
                        .border_t_color(palette::BORDER)
                        .child(when(
                            move || state.edit_project_id_modal.get().is_some(),
                            move || {
                                view()
                                    .h(px(30.0))
                                    .px_2()
                                    .rounded(px(6.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette::DATE_OVERDUE.opacity(0.10)))
                                    .on_press(move || {
                                        if let Some(pid) =
                                            state.edit_project_id_modal.get_untracked()
                                            && let Some(p) = state
                                                .projects
                                                .get_untracked()
                                                .into_iter()
                                                .find(|x| x.id == pid)
                                            {
                                                state.close_create_project();
                                                state.confirm_delete_project(p);
                                            }
                                    })
                                    .child(icons::trash_2(13.0, palette::DATE_OVERDUE))
                                    .child(
                                        text("Delete")
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette::DATE_OVERDUE),
                                    )
                            },
                        ))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    view()
                                        .h(px(30.0))
                                        .px_3()
                                        .rounded(px(6.0))
                                        .bg(palette::CHIP_BG)
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_press(move || state.close_create_project())
                                        .child(
                                            text("Cancel")
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette::TEXT),
                                        ),
                                )
                                .child(
                                    view()
                                        .h(px(30.0))
                                        .px_3()
                                        .rounded(px(6.0))
                                        .bg(palette::brand())
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .opacity(move || {
                                            if state.new_project_busy.get()
                                                || state.new_project_name.get().trim().is_empty()
                                            {
                                                0.65_f32
                                            } else {
                                                1.0_f32
                                            }
                                        })
                                        .on_press(move || state.create_project())
                                        .child(
                                            text(move || {
                                                if state.new_project_busy.get() {
                                                    "Saving..."
                                                } else if state.edit_project_id_modal.get().is_some()
                                                {
                                                    "Save"
                                                } else {
                                                    "Add"
                                                }
                                            })
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette::ON_BRAND),
                                        ),
                                ),
                        ),
                ),
        )
}
