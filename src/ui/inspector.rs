//! The open task, in a dialog: what it is on the left, where and when on the right.

use nsh_base::input;
use nsh_core::prelude::*;

use crate::api::{Task, priority_color_hex, priority_label};
use crate::dates::duration_label;
use crate::lists::{self, subtasks_of};
use crate::markdown::plain;
use crate::state::{AppState, DateTarget, Picker, parse_labels_csv};
use crate::ui::kit::{self, body, icon_button, row, small};
use crate::ui::{icons, main_pane, palette, profile};

pub fn inspector_dialog(state: AppState) -> impl IntoElement {
    view()
        .absolute()
        .inset(px(0.0))
        // Over the window, and under the dialogs that open from here.
        .z_index(95)
        .items_center()
        .justify_center()
        .px(px(16.0))
        .py(px(40.0))
        .bg(palette::scrim())
        .on_press(move || state.close_inspector())
        .child(
            view()
                .test_id("inspector-pane")
                .w_full()
                .max_w(px(864.0))
                .flex_1()
                .max_h(px(906.0))
                .rounded(px(12.0))
                .overflow_hidden()
                .bg(palette::BG)
                .border_1()
                .border_color(palette::BORDER)
                .shadow_2xl()
                .on_press(|| {})
                .child(header(state))
                .child(when(
                    move || state.error_banner.get().is_some(),
                    move || main_pane::error_banner(state),
                ))
                .child(
                    view()
                        .flex_row()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    scroll().flex_1().child(
                                        // Without room for them beside the task, below it.
                                        view().child(task_side(state)).child(when(
                                            move || state.is_narrow(),
                                            move || view().bg(palette::SIDEBAR_BG).child(properties(state)),
                                        )),
                                    ),
                                )
                                .child(comment_bar(state)),
                        )
                        .child(when(move || !state.is_narrow(), move || {
                            view()
                                .w(px(260.0))
                                .flex_shrink_0()
                                .bg(palette::SIDEBAR_BG)
                                .child(scroll().flex_1().child(properties(state)))
                        })),
                ),
        )
}

fn open_task(state: AppState) -> Option<Task> {
    let id = state.selected_task_id.get()?;
    state.tasks.with(|all| all.iter().find(|t| t.id == id).cloned())
}

/// The icon and name of the open task's project.
fn project_line(state: AppState, with_section: bool) -> impl IntoElement {
    let project = computed(move || {
        let id = state.edit_project_id.get();
        state.projects.with(|all| all.iter().find(|p| p.id == id).cloned())
    });
    let section = move || {
        let id = state.edit_section_id.get().filter(|_| with_section)?;
        state.sections.with(|all| all.iter().find(|s| s.id == id).map(|s| s.name.clone()))
    };
    row()
        .gap(px(7.0))
        .child(
            when(move || project.get().is_some_and(|p| p.is_inbox_project), || {
                icons::inbox(14.0, palette::TEXT_SECONDARY)
            })
            .otherwise(move || {
                icons::hash(14.0, move || kit::swatch(project.get().and_then(|p| p.color).as_deref()))
            }),
        )
        .child(
            body(move || {
                let name = project.get().map(|p| p.name).unwrap_or_default();
                match section() {
                    Some(section) => format!("{name} / {section}"),
                    None => name,
                }
            })
            .number_of_lines(1)
            .truncate(),
        )
}

fn header(state: AppState) -> impl IntoElement {
    let parent = computed(move || {
        let id = open_task(state)?.parent_id?;
        state.tasks.with(|all| all.iter().find(|t| t.id == id).cloned())
    });
    let tint = palette::TEXT_SECONDARY;
    let step = move |id: &str, label: &'static str, by: isize, icon: AnyElement| {
        icon_button(id, label, icon, move || state.open_neighbor(by)).opacity(move || {
            // Reads the list, so that the arrows know its ends.
            if state.neighbor(by).is_some() { 1.0_f32 } else { 0.35_f32 }
        })
    };
    row()
        .h(px(48.0))
        .flex_shrink_0()
        .pl(px(18.0))
        .pr_3()
        .gap(px(6.0))
        .border_b_1()
        .border_b_color(palette::BORDER)
        .child(
            view()
                .test_id("inspector-project")
                .label("Show in project")
                .cursor_pointer()
                .on_press(move || {
                    if let Some(id) = state.selected_task_id.get_untracked() {
                        state.open_in_project(&id);
                    }
                })
                .child(project_line(state, false)),
        )
        .child(when(move || parent.get().is_some(), move || {
            row()
                .test_id("inspector-parent")
                .flex_shrink(1.0)
                .gap(px(6.0))
                .cursor_pointer()
                .on_press(move || {
                    if let Some(task) = parent.get_untracked() {
                        state.open_inspector(task);
                    }
                })
                .child(icons::chevron_right(12.0, palette::TEXT_MUTED))
                .child(
                    body(move || parent.get().map(|t| plain(&t.content)).unwrap_or_default())
                        .number_of_lines(1)
                        .truncate(),
                )
        }))
        .child(view().flex_1())
        .child(when(move || state.writes.get().0 > 0, || small("Saving…").test_id("inspector-status")))
        .child(step("inspector-prev", "Previous task", -1, icons::chevron_up(18.0, tint).into_element()))
        .child(step("inspector-next", "Next task", 1, icons::chevron_down(18.0, tint).into_element()))
        .child(kit::more_button("inspector-menu", "More actions", move || {
            let Some(id) = state.selected_task_id.get_untracked() else { return Vec::new() };
            let (copy, link, delete) = (id.clone(), id.clone(), id);
            vec![
                kit::item("Duplicate", move || {
                    state.save_inspector();
                    if let Some(task) = state.task(&copy) {
                        state.duplicate_task(task);
                    }
                })
                .into_element(),
                kit::item("Copy link", move || state.copy_link(&link)).into_element(),
                kit::separator().into_element(),
                kit::danger_item("Delete", move || state.delete_tasks(std::slice::from_ref(&delete)))
                    .into_element(),
            ]
        }))
        .child(icon_button("inspector-close", "Close", icons::x(18.0, tint), move || {
            state.close_inspector();
        }))
}

/// A round checkbox in the color of a priority.
fn check(id: &str, size: f32, priority: impl Fn() -> u8 + Copy + 'static, on_press: impl Fn() + 'static) -> View {
    let ink = move || {
        let (light, dark) = priority_color_hex(priority());
        AdaptiveColor::rgb(light, dark)
    };
    view()
        .test_id(id)
        .label("Complete task")
        .group()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .border(px(1.5))
        .border_color(ink)
        .bg(move || ink().opacity(if priority() > 1 { 0.12 } else { 0.0 }))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_press(on_press)
        .child(view().opacity(0.0).group_hover(|s| s.opacity(1.0)).child(icons::check(size * 0.6, ink)))
}

fn task_side(state: AppState) -> impl IntoElement {
    view()
        .pl(px(18.0))
        .pr(px(26.0))
        .pt(px(16.0))
        .pb(px(20.0))
        .child(
            row()
                .gap(px(12.0))
                .child(check("inspector-done", 18.0, move || state.edit_priority.get(), move || {
                    if let Some(id) = state.selected_task_id.get_untracked() {
                        state.complete_tasks(std::slice::from_ref(&id));
                    }
                }))
                .child(
                    input()
                        .test_id("inspector-title")
                        .flex_1()
                        .value(move || state.edit_content.get())
                        .placeholder("Task name")
                        .placeholder_color(color(palette::TEXT_MUTED))
                        .text_size(px(19.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette::TEXT)
                        .on_blur(move || state.save_inspector())
                        .on_change(move |v: &str| {
                            state.edit_content.set(v.to_owned());
                            state.save_after_pause();
                        })
                        .on_submit(move |_: &str| state.save_inspector()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_start()
                .pl(px(32.0))
                .pt(px(8.0))
                .gap(px(7.0))
                .child(when(move || state.edit_description.get().is_empty(), || {
                    view().pt(px(3.0)).child(icons::align_left(13.0, palette::TEXT_MUTED))
                }))
                .child(
                    input()
                        .multiline(true)
                        .test_id("inspector-description")
                        .flex_1()
                        .min_h(px(22.0))
                        .value(move || state.edit_description.get())
                        .placeholder("Description")
                        .placeholder_color(color(palette::TEXT_MUTED))
                        .text_size(px(14.0))
                        .text_color(palette::TEXT)
                        .on_blur(move || state.save_inspector())
                        .on_change(move |v: &str| {
                            state.edit_description.set(v.to_owned());
                            state.save_after_pause();
                        }),
                ),
        )
        .child(subtasks(state))
        .child(comments(state))
}

fn line() -> View {
    view().h(px(1.0)).bg(palette::BORDER)
}

fn subtasks(state: AppState) -> impl IntoElement {
    let open = computed(move || {
        let id = state.selected_task_id.get().unwrap_or_default();
        state.tasks.with(|all| subtasks_of(all, &id))
    });
    let done = computed(move || {
        let id = state.selected_task_id.get().unwrap_or_default();
        state.profile.with(|p| p.done_subtasks.get(&id).copied().unwrap_or(0) as usize)
    });
    let total = move || done.get() + open.get().len();
    let folded = signal(false);
    view()
        .pt(px(20.0))
        .child(when(move || total() > 0, move || {
            row()
                .h(px(32.0))
                .gap(px(6.0))
                .child(icon_button(
                    "inspector-subtasks-fold",
                    "Show or hide sub-tasks",
                    when(move || folded.get(), || icons::chevron_right(16.0, palette::TEXT_SECONDARY))
                        .otherwise(|| icons::chevron_down(16.0, palette::TEXT_SECONDARY)),
                    move || folded.update(|v| *v = !*v),
                ))
                .child(body("Sub-tasks").font_weight(FontWeight::BOLD))
                .child(icons::progress_ring(14.0, move || done.get() as f32 / total().max(1) as f32))
                .child(
                    small(move || format!("{}/{}", done.get(), total()))
                        .test_id("inspector-subtask-count")
                        .flex_1()
                        .text_color(palette::TEXT_SECONDARY),
                )
                .child(when(move || !state.done_children.get().is_empty(), move || {
                    view()
                        .test_id("inspector-hide-done")
                        .px_2()
                        .cursor_pointer()
                        .on_press(move || state.done_children_hidden.update(|v| *v = !*v))
                        .child(
                            body(move || {
                                if state.done_children_hidden.get() { "Show completed" } else { "Hide completed" }
                            })
                            .font_weight(FontWeight::MEDIUM),
                        )
                }))
        }))
        .child(when(move || !folded.get(), move || {
            view()
                .pl(px(32.0))
                .child(line())
                .child(each(
                    move || open.get(),
                    |t| t.id.clone(),
                    move |sub, _| {
                        let id = sub.get_untracked().id;
                        let complete = id.clone();
                        view()
                            .child(
                                row()
                                    .test_id(&format!("subtask-{id}"))
                                    .min_h(px(42.0))
                                    .gap(px(9.0))
                                    .rounded(px(6.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(palette::ROW_HOVER))
                                    .on_press(move || state.open_inspector(sub.get_untracked()))
                                    .child(check(
                                        &format!("subtask-check-{id}"),
                                        17.0,
                                        move || sub.get().priority,
                                        move || state.complete_tasks(std::slice::from_ref(&complete)),
                                    ))
                                    .child(body(move || plain(&sub.get().content)).text_size(px(14.0)).flex_1())
                                    .child(when(move || sub.get().due.is_some(), move || {
                                        let day = move || sub.get().due_date_ymd().unwrap_or_default().to_owned();
                                        small(move || crate::state::short_date(&day(), &crate::state::today_ymd()))
                                            .text_color(move || main_pane::day_color(&day()))
                                    })),
                            )
                            .child(line())
                    },
                ))
                .child(
                    row()
                        .h(px(40.0))
                        .gap(px(9.0))
                        .child(icons::circle_plus(17.0, palette::brand()))
                        .child(
                            input()
                                .flex_1()
                                .test_id("inspector-new-subtask")
                                .value(move || state.new_subtask_text.get())
                                .placeholder("Add sub-task")
                                .placeholder_color(color(palette::TEXT_MUTED))
                                .text_size(px(14.0))
                                .text_color(palette::TEXT)
                                .on_change(move |v: &str| state.new_subtask_text.set(v.to_owned()))
                                .on_submit(move |_: &str| state.add_subtask()),
                        ),
                )
                .child(line())
                .child(each(
                    move || {
                        if state.done_children_hidden.get() { Vec::new() } else { state.done_children.get() }
                    },
                    |t| t.id.clone(),
                    move |sub, _| {
                        let task = sub.get_untracked();
                        let name = plain(&task.content);
                        view()
                            .child(
                                row()
                                    .min_h(px(42.0))
                                    .gap(px(9.0))
                                    .child(
                                        view()
                                            .test_id(&format!("subtask-reopen-{}", task.id))
                                            .label("Reopen task")
                                            .cursor_pointer()
                                            .on_press(move || state.reopen_completed_task(task.clone()))
                                            .child(icons::check_circle_2(17.0, palette::TEXT_MUTED)),
                                    )
                                    .child(
                                        body(name)
                                            .text_size(px(14.0))
                                            .flex_1()
                                            .line_through()
                                            .text_color(palette::TEXT_MUTED),
                                    ),
                            )
                            .child(line())
                    },
                ))
        }))
}

fn comments(state: AppState) -> impl IntoElement {
    let count = move || state.inspector_comments.get().len();
    view()
        .pt(px(18.0))
        .gap(px(4.0))
        .child(when(move || state.comments_loading.get() && count() == 0, || small("Loading comments…").pl(px(32.0))))
        .child(when(move || count() > 0, move || {
            row()
                .pl(px(32.0))
                .gap(px(6.0))
                .child(body("Comments").font_weight(FontWeight::BOLD))
                .child(small(move || count().to_string()))
        }))
        .child(each(
            move || state.inspector_comments.get(),
            |c| c.id.clone(),
            move |comment, _| {
                let id = comment.get_untracked().id;
                view()
                    .flex_row()
                    .items_start()
                    .group()
                    .py(px(6.0))
                    .gap(px(9.0))
                    .child(profile::face(state, 23.0))
                    .child(
                        body(move || comment.get().content).text_size(px(14.0)).flex_1().pt(px(2.0)),
                    )
                    .child(
                        view().opacity(0.0).group_hover(|s| s.opacity(1.0)).child(icon_button(
                            &format!("comment-delete-{id}"),
                            "Delete comment",
                            icons::trash_2(13.0, palette::TEXT_SECONDARY),
                            move || state.delete_comment(id.clone()),
                        )),
                    )
            },
        ))
}

/// Always in sight below the task.
fn comment_bar(state: AppState) -> impl IntoElement {
    let has_text = computed(move || !state.new_comment_text.get().trim().is_empty());
    row()
        .flex_shrink_0()
        .pl(px(18.0))
        .pr(px(18.0))
        .py(px(10.0))
        .gap(px(9.0))
        .child(profile::face(state, 28.0))
        .child(
            row()
                .flex_1()
                .h(px(34.0))
                .pl(px(16.0))
                .pr(px(4.0))
                .gap_2()
                .rounded_full()
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .child(
                    input()
                        .flex_1()
                        .test_id("inspector-new-comment")
                        .element_ref(&state.comment_ref)
                        .value(move || state.new_comment_text.get())
                        .placeholder("Comment")
                        .placeholder_color(color(palette::TEXT_MUTED))
                        .text_size(px(14.0))
                        .text_color(palette::TEXT)
                        .on_change(move |v: &str| state.new_comment_text.set(v.to_owned()))
                        .on_submit(move |_: &str| state.post_comment()),
                )
                .child(when(move || has_text.get(), move || {
                    icon_button("inspector-send", "Send comment", icons::arrow_up(14.0, palette::ON_BRAND), move || {
                        state.post_comment();
                    })
                    .rounded_full()
                    .bg(palette::brand())
                    .opacity(move || if state.comment_busy.get() { 0.45_f32 } else { 1.0_f32 })
                })),
        )
}

// The right side

/// A property: its name, a plus while it has no value, and the value below.
fn property(
    label: &'static str,
    add: Option<(&'static str, Box<dyn Fn()>)>,
    is_empty: impl Fn() -> bool + 'static,
    value: impl IntoElement,
) -> impl IntoElement {
    let is_empty = computed(is_empty);
    let press = std::rc::Rc::new(add);
    let id = press.as_ref().as_ref().map(|(id, _)| *id);
    let mut head = row()
        .min_h(px(28.0))
        .child(small(label).flex_1().font_weight(FontWeight::SEMIBOLD).text_color(palette::TEXT_SECONDARY));
    if let Some(id) = id {
        head = head.child(when(move || is_empty.get(), move || {
            let press = press.clone();
            icon_button(id, label, icons::plus(15.0, palette::TEXT_SECONDARY), move || {
                if let Some((_, add)) = press.as_ref() {
                    add();
                }
            })
        }));
    }
    view()
        .py(px(8.0))
        .gap(px(2.0))
        .border_b_1()
        .border_b_color(palette::BORDER)
        .child(head)
        .child(value)
}

/// A value that opens something when pressed.
fn value_line(id: &str, label: &'static str) -> View {
    row()
        .test_id(id)
        .label(label)
        .min_h(px(28.0))
        .gap(px(7.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
}

fn clear_button(id: &str, label: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    icon_button(id, label, icons::x(12.0, palette::TEXT_MUTED), on_press).size(px(22.0))
}

/// The open task for a dialog, once what is typed about it is saved.
fn target(state: AppState) -> Option<Vec<String>> {
    state.save_inspector();
    Some(vec![state.selected_task_id.get_untracked()?])
}

fn properties(state: AppState) -> impl IntoElement {
    let pick_date = move || {
        if let Some(ids) = target(state) {
            state.pick_date(DateTarget::Tasks(ids));
        }
    };
    let pick_labels = move || {
        if let Some(ids) = target(state) {
            state.picker.set(Some(Picker::Label(ids)));
        }
    };
    // An emptied field stays until it is left, so that something else can be typed.
    let no_date = move || state.edit_due.get().is_empty() && state.edit_base.with(|b| b.due.is_empty());
    let no_deadline = move || {
        state.edit_deadline.get().is_empty()
            && state.edit_base.with(|b| b.deadline.is_empty())
            && !state.deadline_open.get()
    };
    let labels = computed(move || parse_labels_csv(&state.edit_labels.get()));
    view()
        .px(px(24.0))
        .py(px(10.0))
        .child(property(
            "Project",
            None,
            || false,
            value_line("inspector-move", "Move to another project or section")
                .on_press(move || {
                    if let Some(ids) = target(state) {
                        state.picker.set(Some(Picker::Move(ids)));
                    }
                })
                .child(project_line(state, true)),
        ))
        .child(property(
            "Date",
            Some(("inspector-date-add", Box::new(pick_date))),
            no_date,
            when(move || !no_date(), move || {
                view()
                    .child(
                        row()
                            .gap(px(4.0))
                            .child(icon_button(
                                "inspector-date-pick",
                                "Pick a date",
                                icons::calendar(15.0, move || {
                                    let task = open_task(state);
                                    let day = task.as_ref().and_then(|t| t.due_date_ymd());
                                    day.map_or(palette::TEXT_SECONDARY, main_pane::day_color)
                                }),
                                pick_date,
                            ))
                            .child(property_input(state, "inspector-date", state.edit_due, false, |_| {}))
                            .child(clear_button("inspector-date-clear", "Remove date", move || {
                                state.edit_due.set(String::new());
                                state.save_inspector();
                            })),
                    )
                    .child(each(
                        move || open_task(state).and_then(|t| t.duration_minutes()).into_iter().collect::<Vec<_>>(),
                        |minutes| *minutes,
                        |minutes, _| small(format!("Takes {}", duration_label(minutes.get_untracked()))).pl(px(30.0)),
                    ))
            }),
        ))
        .child(property(
            "Deadline",
            Some(("inspector-deadline-add", Box::new(move || state.deadline_open.set(true)))),
            no_deadline,
            when(move || !no_deadline(), move || {
                row()
                    .gap(px(4.0))
                    .child(view().w(px(26.0)).items_center().child(icons::target(15.0, palette::DEADLINE_TEXT)))
                    .child(property_input(
                        state,
                        "inspector-deadline",
                        state.edit_deadline,
                        state.deadline_open.get_untracked(),
                        move |editing| state.deadline_open.set(editing),
                    ))
                    .child(clear_button("inspector-deadline-clear", "Remove deadline", move || {
                        state.edit_deadline.set(String::new());
                        state.deadline_open.set(false);
                        state.save_inspector();
                    }))
            }),
        ))
        .child(property(
            "Priority",
            None,
            || false,
            kit::dropdown(
                value_line("inspector-priority", "Change priority").child(each(
                    move || vec![state.edit_priority.get()],
                    |p| *p,
                    |p, _| {
                        let p = p.get_untracked();
                        row()
                            .gap(px(7.0))
                            .child(main_pane::priority_flag(p, 15.0))
                            .child(body(priority_label(p)))
                    },
                )),
                move || {
                    (1..=4)
                        .rev()
                        .map(|p| {
                            let is_set = state.edit_priority.get_untracked() == p;
                            kit::check_item(lists::priority_name(p), is_set, move || {
                                state.edit_priority.set(p);
                                state.save_inspector();
                            })
                            .into_element()
                        })
                        .collect()
                },
            ),
        ))
        .child(property(
            "Labels",
            Some(("inspector-label-add", Box::new(pick_labels))),
            || true,
            row().flex_wrap().gap(px(5.0)).child(each(
                move || labels.get(),
                |name| name.clone(),
                move |name, _| {
                    let name = name.get_untracked();
                    let gone = name.clone();
                    row()
                        .test_id(&format!("inspector-label-{name}"))
                        .h(px(24.0))
                        .pl_2()
                        .mb_1()
                        .rounded(px(5.0))
                        .bg(palette::CHIP_BG)
                        .child(small(name.clone()).text_color(palette::TEXT))
                        .child(clear_button(&format!("inspector-label-remove-{name}"), "Remove label", move || {
                            let mut names = labels.get_untracked();
                            names.retain(|n| *n != gone);
                            state.edit_labels.set(names.join(", "));
                            state.save_inspector();
                        }))
                },
            )),
        ))
}

/// A date in words. Saves when it is left: half a date is no date.
fn property_input(
    state: AppState,
    id: &str,
    value: Signal<String>,
    auto_focus: bool,
    on_editing: impl Fn(bool) + Clone + 'static,
) -> impl IntoElement {
    let on_leave = on_editing.clone();
    input()
        .test_id(id)
        .flex_1()
        .h(px(28.0))
        .value(move || value.get())
        .placeholder("fri, 5 jan, 2027-01-05")
        .placeholder_color(color(palette::TEXT_MUTED))
        .text_size(px(13.0))
        .text_color(palette::TEXT)
        .auto_correct(false)
        .auto_focus(auto_focus)
        .on_blur(move || {
            state.save_inspector();
            on_leave(false);
        })
        .on_change(move |v: &str| {
            on_editing(true);
            value.set(v.to_owned());
        })
        .on_submit(move |_: &str| state.save_inspector())
}
