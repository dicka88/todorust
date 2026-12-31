use nsh_base::input;
use nsh_core::prelude::*;

use crate::api::{priority_color_hex, priority_label};
use crate::dates::duration_label;
use crate::state::{AppState, DateTarget, short_date, today_ymd};
use crate::ui::kit::{self, row};
use crate::ui::main_pane::day_color;
use crate::ui::{icons, palette};

/// The Quick Add dialog (`Q` / `Cmd+N` / Sidebar "+ Add task").
pub fn quick_add_modal(state: AppState) -> impl IntoElement {
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(100)
        .items_center()
        .justify_start()
        .px(px(16.0))
        .pt(px(72.0))
        // Translucent backdrop — click outside to dismiss
        .bg(AdaptiveColor::new(rgba(0x00000040), rgba(0x00000070)))
        .on_press(move || state.close_quick_add_modal())
        // Stop backdrop press propagation on the card itself
        .child(
            view()
                .test_id("quick-add-modal")
                .w_full()
                .max_w(px(620.0))
                .rounded(px(12.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .overflow_hidden()
                .on_press(|| {})
                .child(composer(state)),
        )
}

/// The editor "Add task" opens into, at the end of a list or a column.
pub fn inline_editor(state: AppState) -> impl IntoElement {
    view()
        .test_id("inline-add-card")
        .my_1()
        .rounded(px(10.0))
        .bg(palette::SURFACE)
        .border_1()
        .border_color(palette::BORDER_STRONG)
        .p(px(12.0))
        .gap(px(9.0))
        .child(name_input(state, 14.5))
        .child(suggestions(state))
        .child(when(move || state.quick_add_expanded.get(), move || description_input(state)))
        .child(detected(state))
        .child(
            row()
                .flex_wrap()
                .gap(px(6.0))
                .child(more_chip(state))
                .child(project_chip(state))
                .child(date_chip(state))
                .child(priority_picked(state))
                // At the end of this line, or of the next one when a column is too narrow.
                .child(
                    row()
                        .flex_grow(1.0)
                        .justify_end()
                        .gap(px(6.0))
                        .child(
                            kit::icon_button(
                                "quick-add-cancel",
                                "Cancel",
                                icons::x(16.0, palette::TEXT_SECONDARY),
                                move || state.cancel_quick_add(),
                            )
                            .size(px(30.0)),
                        )
                        .child(
                            kit::icon_button(
                                "quick-add-submit",
                                "Add task",
                                icons::arrow_up(16.0, palette::ON_BRAND),
                                move || state.add_task(),
                            )
                            .size(px(30.0))
                            .bg(palette::brand())
                            .hover(|s| s.bg(palette::brand_hover()))
                            .opacity(move || if can_add(state) { 1.0_f32 } else { 0.55_f32 }),
                        ),
                ),
        )
        .child(when(move || state.quick_add_expanded.get(), move || more_fields(state)))
        .child(deadline_hint(state))
}

fn can_add(state: AppState) -> bool {
    !state.quick_add_busy.get() && !state.quick_add_content.get().trim().is_empty()
}

fn composer(state: AppState) -> impl IntoElement {
    view()
        .child(
            view()
                .p_4()
                .gap(px(9.0))
                .child(name_input(state, 17.0))
                .child(suggestions(state))
                .child(description_input(state))
                .child(detected(state))
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(more_chip(state))
                        .child(date_chip(state))
                        .child(priority_picked(state)),
                )
                .child(when(move || state.quick_add_expanded.get(), move || more_fields(state)))
                .child(deadline_hint(state)),
        )
        .child(
            row()
                .justify_between()
                .gap_3()
                .px_4()
                .py_3()
                .border_t_1()
                .border_t_color(palette::BORDER)
                .child(project_chip(state))
                .child(
                    row()
                        .gap_2()
                        .child(kit::button("quick-add-cancel", "Cancel", move || state.cancel_quick_add()))
                        .child(
                            kit::primary_button("quick-add-submit", "Add task", move || state.add_task())
                                .opacity(move || if can_add(state) { 1.0_f32 } else { 0.55_f32 }),
                        ),
                ),
        )
}

fn name_input(state: AppState, size: f32) -> impl IntoElement {
    input()
        .test_id("quick-add-title")
        .element_ref(&state.quick_add_ref)
        .value(move || state.quick_add_content.get())
        .placeholder("Task name")
        .placeholder_color(color(palette::TEXT_MUTED))
        .text_size(px(size))
        .text_color(palette::TEXT)
        .auto_focus(true)
        .on_change(move |v: &str| state.quick_add_content.set(v.to_owned()))
        .on_submit(move |_: &str| state.submit_quick_add())
}

fn description_input(state: AppState) -> impl IntoElement {
    input()
        .test_id("quick-add-description")
        .value(move || state.quick_add_description.get())
        .placeholder("Description")
        .placeholder_color(color(palette::TEXT_MUTED))
        .text_size(px(13.0))
        .text_color(palette::TEXT_SECONDARY)
        .on_change(move |v: &str| state.quick_add_description.set(v.to_owned()))
        .on_submit(move |_: &str| state.add_task())
}

/// What the name says about the date, the project and the rest.
fn detected(state: AppState) -> impl IntoElement {
                    let parsed = computed(move || {
                        state.parse_draft(&state.quick_add_content.get())
                    });
                    when(
                        move || {
                            let p = parsed.get();
                            p.due_string.is_some()
                                || p.deadline_date.is_some()
                                || p.priority.is_some()
                                || p.duration_minutes.is_some()
                                || p.project_name.is_some()
                                || p.section_name.is_some()
                                || !p.labels.is_empty()
                        },
                        move || {
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(5.0))
                                .pt_1()
                                .child(
                                    text("Detected:")
                                        .text_size(px(10.5))
                                        .text_color(palette::TEXT_MUTED),
                                )
                                .child(when(
                                    move || parsed.get().due_string.is_some(),
                                    move || {
                                        view()
                                            .test_id("quick-add-plain")
                                            .label("Keep these words in the name")
                                            .cursor_pointer()
                                            .on_press(move || state.quick_add_plain.set(true))
                                            .child(nlp_pill(
                                                move || {
                                                    let due = parsed.get().due_string;
                                                    format!("{} ×", due.unwrap_or_default())
                                                },
                                                palette::DATE_TODAY,
                                            ))
                                    },
                                ))
                                .child(when(
                                    move || parsed.get().deadline_date.is_some(),
                                    move || {
                                        nlp_pill(
                                            move || {
                                                format!(
                                                    "Due by {}",
                                                    parsed.get().deadline_date.unwrap_or_default()
                                                )
                                            },
                                            palette::DEADLINE_TEXT,
                                        )
                                    },
                                ))
                                .child(when(
                                    move || parsed.get().duration_minutes.is_some(),
                                    move || {
                                        nlp_pill(
                                            move || {
                                                duration_label(
                                                    parsed.get().duration_minutes.unwrap_or(0),
                                                )
                                            },
                                            palette::TEXT_SECONDARY,
                                        )
                                    },
                                ))
                                .child(when(
                                    move || parsed.get().priority.is_some(),
                                    move || {
                                        nlp_pill(
                                            move || {
                                                priority_label(parsed.get().priority.unwrap_or(1))
                                                    .to_owned()
                                            },
                                            palette::brand(),
                                        )
                                    },
                                ))
                                .child(when(
                                    move || parsed.get().project_name.is_some(),
                                    move || {
                                        nlp_pill(
                                            move || {
                                                format!(
                                                    "#{}",
                                                    parsed.get().project_name.unwrap_or_default()
                                                )
                                            },
                                            palette::DATE_UPCOMING,
                                        )
                                    },
                                ))
                                .child(when(
                                    move || parsed.get().section_name.is_some(),
                                    move || {
                                        nlp_pill(
                                            move || {
                                                format!(
                                                    "/{}",
                                                    parsed.get().section_name.unwrap_or_default()
                                                )
                                            },
                                            AdaptiveColor::rgb(0x2563eb, 0x60a5fa),
                                        )
                                    },
                                ))
                                .child(each(
                                    move || parsed.get().labels,
                                    |l| l.clone(),
                                    move |l_sig, _| {
                                        nlp_pill(
                                            move || format!("@{}", l_sig.get()),
                                            palette::TEXT_SECONDARY,
                                        )
                                    },
                                ))
                        },
                    )
                }

fn chip_frame(id: &str, label: &'static str) -> View {
    row()
        .test_id(id)
        .label(label)
        .h(px(28.0))
        .px_2()
        .gap(px(6.0))
        .flex_shrink_0()
        .rounded(px(6.0))
        .border_1()
        .border_color(palette::BORDER)
        .cursor_pointer()
        .hover(|s| s.bg(palette::CHIP_BG))
}

/// Shows the fields that are not needed every time.
fn more_chip(state: AppState) -> impl IntoElement {
    view()
        .test_id("quick-add-more")
        .label("More fields")
        .size(px(28.0))
        .flex_shrink_0()
        .rounded(px(6.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(palette::CHIP_BG)
        .hover(|s| s.bg(palette::BORDER_STRONG))
        .on_press(move || {
            AppState::animate_ui();
            state.quick_add_expanded.update(|v| *v = !*v);
        })
        .child(
            when(move || state.quick_add_expanded.get(), || icons::minus(15.0, palette::TEXT))
                .otherwise(|| icons::plus(15.0, palette::TEXT)),
        )
}

/// Where the task goes, with a menu of all places.
fn project_chip(state: AppState) -> impl IntoElement {
    let project = computed(move || {
        let id = state.quick_add_target();
        state.projects.with(|all| all.iter().find(|p| Some(&p.id) == id.as_ref()).cloned())
    });
    // The section belongs to the chosen project, not to one typed in the name.
    let section = move || {
        let id = state.quick_add_section_id.get()?;
        let home = project.get()?.id;
        state.sections.with(|all| {
            all.iter().find(|s| s.id == id && s.project_id == home).map(|s| s.name.clone())
        })
    };
    kit::dropdown(
        chip_frame("quick-add-project", "Project")
            .child(
                when(move || project.get().is_some_and(|p| p.is_inbox_project), || {
                    icons::inbox(14.0, palette::TEXT_SECONDARY)
                })
                .otherwise(move || {
                    icons::hash(14.0, move || kit::swatch(project.get().and_then(|p| p.color).as_deref()))
                }),
            )
            .child(
                kit::body(move || {
                    let name = project.get().map_or_else(|| "Inbox".to_owned(), |p| p.name);
                    match section() {
                        Some(section) => format!("{name} / {section}"),
                        None => name,
                    }
                })
                .max_w(px(200.0))
                .number_of_lines(1)
                .truncate()
                .text_color(palette::TEXT_SECONDARY),
            ),
        move || {
            let sections = state.sections.get_untracked();
            let mut out = Vec::new();
            for project in state.projects.get_untracked() {
                let own = sections.iter().filter(|s| s.project_id == project.id);
                let places = std::iter::once((project.name.clone(), None))
                    .chain(own.map(|s| (format!("{} / {}", project.name, s.name), Some(s.id.clone()))));
                for (label, section) in places {
                    let id = project.id.clone();
                    let here = state.quick_add_project_id.get_untracked().as_ref() == Some(&id)
                        && state.quick_add_section_id.get_untracked() == section;
                    out.push(
                        kit::check_item(label, here, move || {
                            batch(|| {
                                state.quick_add_project_id.set(Some(id.clone()));
                                state.quick_add_section_id.set(section.clone());
                            });
                        })
                        .into_element(),
                    );
                }
            }
            out
        },
    )
}

/// The date of the task: typed in its name, or picked here.
fn date_chip(state: AppState) -> impl IntoElement {
    let day = computed(move || {
        let typed = state.parse_draft(&state.quick_add_content.get()).due_string;
        let phrase = typed.unwrap_or_else(|| state.quick_add_due.get());
        let read = crate::dates::parse_due(&phrase, chrono::Local::now().date_naive());
        read.map(|due| due.date.format("%Y-%m-%d").to_string())
    });
    let tint = move || day.get().map_or(palette::TEXT_SECONDARY, |d| day_color(&d));
    row()
        .flex_shrink_0()
        .child(
            chip_frame("quick-add-date", "Date")
                .on_press(move || state.pick_date(DateTarget::QuickAdd))
                .child(icons::calendar(14.0, tint))
                .child(
                    kit::body(move || {
                        day.get().map_or_else(|| "Date".to_owned(), |d| short_date(&d, &today_ymd()))
                    })
                    .text_color(tint),
                )
                .child(when(move || day.get().is_some(), move || {
                    view()
                        .test_id("quick-add-date-clear")
                        .label("Remove date")
                        .cursor_pointer()
                        .on_press(move || {
                            batch(|| {
                                // What the name says about a date stays in the name.
                                if state.parse_draft(&state.quick_add_content.get_untracked()).due_string.is_some() {
                                    state.quick_add_plain.set(true);
                                }
                                state.quick_add_due.set(String::new());
                            });
                        })
                        .child(icons::x(13.0, palette::TEXT_SECONDARY))
                })),
        )
}

/// The priority, once it is not the usual one.
fn priority_picked(state: AppState) -> impl IntoElement {
    each(
        move || Some(effective_priority(state)).filter(|p| *p > 1).into_iter().collect::<Vec<_>>(),
        |p| *p,
        move |p, _| {
            let p = p.get_untracked();
            chip_frame("quick-add-priority", "Remove priority")
                .on_press(move || state.quick_add_priority.set(1))
                .child(super::priority_flag(p, 13.0))
                .child(kit::body(priority_label(p)).text_color(palette::TEXT_SECONDARY))
        },
    )
}

fn effective_priority(state: AppState) -> u8 {
    let typed = state.parse_draft(&state.quick_add_content.get()).priority;
    typed.unwrap_or_else(|| state.quick_add_priority.get())
}

/// Priority, deadline and labels.
fn more_fields(state: AppState) -> impl IntoElement {
    let field = |icon: AnyElement, id: &str, placeholder: &'static str, value: Signal<String>| {
        row()
            .flex_grow(1.0)
            .min_w(px(180.0))
            .h(px(30.0))
            .px_2()
            .gap(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(palette::BORDER)
            .child(icon)
            .child(
                input()
                    .test_id(id)
                    .flex_1()
                    .value(move || value.get())
                    .placeholder(placeholder)
                    .placeholder_color(color(palette::TEXT_MUTED))
                    .text_size(px(12.5))
                    .text_color(palette::TEXT)
                    .auto_correct(false)
                    .on_change(move |v: &str| value.set(v.to_owned())),
            )
    };
    let tint = palette::TEXT_MUTED;
    view()
        .gap(px(8.0))
        .child(row().gap(px(6.0)).children((1..=4).rev().map(move |p| priority_chip(state, p))))
        .child(
            row()
                .flex_wrap()
                .gap(px(6.0))
                .child(field(
                    icons::target(13.0, tint).into_element(),
                    "quick-add-deadline",
                    "Deadline: fri, 5 jan",
                    state.quick_add_deadline,
                ))
                .child(field(
                    icons::tag(13.0, tint).into_element(),
                    "quick-add-labels",
                    "Labels: a, b",
                    state.quick_add_labels,
                )),
        )
}

fn deadline_hint(state: AppState) -> impl IntoElement {
    when(
        move || {
            let typed = state.quick_add_deadline.get();
            !typed.trim().is_empty() && crate::dates::read_day(&typed).is_none()
        },
        || {
            kit::small("The deadline is not a day yet. Try fri, 5 jan or 2027-01-05.")
                .test_id("quick-add-deadline-hint")
                .text_color(palette::DATE_OVERDUE)
        },
    )
}

/// Names that complete the `#`, `@` or `/` word being typed.
fn suggestions(state: AppState) -> impl IntoElement {
    let tokens = computed(move || state.quick_add_suggestions());
    when(move || !tokens.get().is_empty(), move || {
        kit::row().test_id("quick-add-suggestions").flex_wrap().gap_1().child(each(
            move || tokens.get(),
            |t| t.clone(),
            move |token, _| {
                let token = token.get_untracked();
                let accept = token.clone();
                kit::chip(&format!("suggest-{token}"), token, || false, move || {
                    state.accept_suggestion(&accept);
                })
            },
        ))
    })
}

fn nlp_pill(label: impl Fn() -> String + 'static, color: AdaptiveColor) -> impl IntoElement {
    view()
        .px(px(6.0))
        .py(px(1.5))
        .rounded(px(4.0))
        .bg(color.opacity(0.14))
        .child(
            text(label)
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color),
        )
}

fn priority_chip(state: AppState, api_priority: u8) -> impl IntoElement {
    let (light_hex, dark_hex) = priority_color_hex(api_priority);
    let accent = AdaptiveColor::rgb(light_hex, dark_hex);
    let effective_prio = move || effective_priority(state);

    view()
        .h(px(26.0))
        .px_2()
        .rounded(px(6.0))
        .border_1()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .cursor_pointer()
        .transition_colors()
        .duration(120.0)
        .bg(move || {
            if effective_prio() == api_priority {
                accent.opacity(0.14)
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .border_color(move || {
            if effective_prio() == api_priority {
                accent
            } else {
                palette::BORDER
            }
        })
        .hover(|s| s.bg(palette::CHIP_BG))
        .on_press(move || state.quick_add_priority.set(api_priority))
        .child(if api_priority >= 2 {
            let (l, _) = priority_color_hex(api_priority);
            icons::flag_filled_hex(11.0, l).into_element()
        } else {
            icons::flag(11.0, accent).into_element()
        })
        .child(
            text(priority_label(api_priority))
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if effective_prio() == api_priority {
                        accent
                    } else {
                        palette::TEXT_SECONDARY
                    }
                }),
        )
}
