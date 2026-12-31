//! The pages that are not task lists: Filters & Labels, and Completed with the daily goal.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Local, NaiveDate};
use nsh_core::prelude::*;

use crate::api::{Filter, Task};
use crate::lists::{self, built_in_filters};
use crate::state::{ActiveView, AppState, Editor, friendly_date_heading, project_name, today_ymd};
use crate::ui::kit::{self, body, heading, icon_button, row, small};
use crate::ui::{icons, palette, sidebar};

fn page(children: View) -> impl IntoElement {
    scroll().flex_1().child(
        view().items_center().child(
            children.w_full().max_w(px(760.0)).px_6().pt_4().pb_16().gap_5(),
        ),
    )
}

fn list_header(title: &'static str, id: &str, label: &'static str, add: impl Fn() + 'static) -> impl IntoElement {
    row()
        .justify_between()
        .pb_1()
        .border_b_1()
        .border_b_color(palette::BORDER)
        .child(body(title).font_weight(FontWeight::SEMIBOLD))
        .child(icon_button(id, label, icons::plus(14.0, palette::TEXT_SECONDARY), add))
}

pub fn filters_and_labels(state: AppState) -> impl IntoElement {
    let names = computed(move || lists::label_names(&state.labels.get(), &state.tasks.get()));
    let new_label = move || {
        batch(|| {
            state.editor_name.set(String::new());
            state.editor_color.set("charcoal".to_owned());
            state
                .editor
                .set(Some(Editor::Label { id: String::new(), old_name: String::new() }));
        });
    };
    page(
        view()
            .test_id("filters-page")
            .child(heading("Filters & Labels").test_id("view-title"))
            .child(
                view()
                    .gap(px(2.0))
                    .child(list_header("Filters", "add-filter-btn", "Add filter", move || {
                        state.new_filter("");
                    }))
                    .child(each(
                        move || {
                            let mut all = state.filters.get();
                            all.extend(built_in_filters());
                            all
                        },
                        |f| (f.id.clone(), f.name.clone(), f.query.clone(), f.color.clone(), f.is_favorite),
                        move |f, _| filter_row(state, f.get_untracked()),
                    )),
            )
            .child(
                view()
                    .gap(px(2.0))
                    .child(list_header("Labels", "add-label-btn", "Add label", new_label))
                    .child(each(
                        move || names.get(),
                        |name| name.clone(),
                        move |name, _| sidebar::label_row(state, "page-label", name.get_untracked()),
                    ))
                    .child(when(move || names.get().is_empty(), || {
                        small("Labels you type as @label in a task show up here.").py_2()
                    })),
            ),
    )
}

fn filter_row(state: AppState, filter: Filter) -> impl IntoElement {
    let view_of = ActiveView::Filter(filter.id.clone());
    let counted = view_of.clone();
    let count = computed(move || state.count(&counted));
    let built_in = built_in_filters().iter().any(|f| f.id == filter.id);
    let mut el = row()
        .test_id(&format!("filter-{}", filter.id))
        .h(px(40.0))
        .px_2()
        .gap_3()
        .rounded(px(7.0))
        .cursor_pointer()
        .hover(|s| s.bg(palette::ROW_HOVER))
        .on_press(move || state.set_view(view_of.clone()))
        .child(icons::sliders_horizontal(14.0, kit::swatch(filter.color.as_deref())))
        .child(body(filter.name.clone()))
        .child(small(filter.query.clone()).flex_1().number_of_lines(1).truncate())
        .child(small(move || count.get().to_string()));
    if built_in {
        return el.into_element();
    }
    let edit = filter.clone();
    el = el.child(icon_button(
        &format!("filter-edit-{}", filter.id),
        "Edit filter",
        icons::pencil(13.0, palette::TEXT_SECONDARY),
        move || state.edit_filter(edit.clone()),
    ));
    kit::with_menu(el, move || {
        let (edit, delete) = (filter.clone(), filter.clone());
        let favorite = Filter { is_favorite: !filter.is_favorite, ..filter.clone() };
        vec![
            kit::item("Edit filter…", move || state.edit_filter(edit.clone())).into_element(),
            kit::item(
                if filter.is_favorite { "Remove from favorites" } else { "Add to favorites" },
                move || state.save_filter(favorite.clone()),
            )
            .into_element(),
            kit::separator().into_element(),
            kit::danger_item("Delete filter…", move || state.delete_filter(delete.clone())).into_element(),
        ]
    })
    .into_element()
}

/// The local day a task was completed.
fn completed_day(task: &Task) -> Option<NaiveDate> {
    let at = DateTime::parse_from_rfc3339(task.completed_at.as_deref()?).ok()?;
    Some(at.with_timezone(&Local).date_naive())
}

/// Tasks completed on each of the last seven days, oldest first.
fn last_week(tasks: &[Task], today: NaiveDate) -> Vec<(NaiveDate, usize)> {
    (0..7)
        .rev()
        .map(|n| today - Duration::days(n))
        .map(|day| (day, tasks.iter().filter(|t| completed_day(t) == Some(day)).count()))
        .collect()
}

pub fn completed(state: AppState) -> impl IntoElement {
    let days = computed(move || {
        let mut days: BTreeMap<NaiveDate, Vec<Task>> = BTreeMap::new();
        for task in state.completed_tasks.get() {
            days.entry(completed_day(&task).unwrap_or_default()).or_default().push(task);
        }
        days.into_iter().rev().collect::<Vec<_>>()
    });
    page(
        view()
            .test_id("completed-page")
            .child(heading("Reporting").test_id("view-title"))
            .child(goal_card(state))
            .child(when(
                move || state.completed_loading.get() && days.get().is_empty(),
                || small("Loading…"),
            ))
            .child(when(
                move || !state.completed_loading.get() && days.get().is_empty(),
                || small("Nothing completed in the last 60 days."),
            ))
            .child(each(
                move || days.get(),
                |(day, _)| *day,
                move |entry, _| {
                    let day = entry.get_untracked().0.format("%Y-%m-%d").to_string();
                    view()
                        .child(
                            body(friendly_date_heading(&day, &today_ymd()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .pb_1(),
                        )
                        .child(each(
                            move || entry.get().1,
                            |t| (t.id.clone(), t.completed_at.clone()),
                            move |task, _| completed_row(state, task.get_untracked()),
                        ))
                },
            )),
    )
}

pub fn completed_row(state: AppState, task: Task) -> impl IntoElement {
    let project = task.project_id.clone();
    let id = task.id.clone();
    let content = crate::markdown::plain(&task.content);
    row()
        .py_2()
        .gap_3()
        .border_b_1()
        .border_b_color(palette::BORDER)
        .child(icons::check_circle_2(16.0, palette::DONE))
        .child(body(content).flex_1().line_through().text_color(palette::TEXT_SECONDARY))
        .child(small(move || project_name(&state.projects.get(), &project).unwrap_or_default()))
        .child(icon_button(
            &format!("reopen-{id}"),
            "Reopen task",
            icons::rotate_ccw(13.0, palette::TEXT_SECONDARY),
            move || state.reopen_completed_task(task.clone()),
        ))
}

fn goal_card(state: AppState) -> impl IntoElement {
    const HEIGHT: f32 = 56.0;
    let week = computed(move || last_week(&state.completed_tasks.get(), Local::now().date_naive()));
    let done = computed(move || week.get().last().map_or(0, |(_, n)| *n));
    // The tallest bar, or the goal when no day reached it.
    let top = computed(move || {
        let most = week.get().iter().map(|(_, n)| *n).max().unwrap_or(0);
        most.max(state.daily_goal.get() as usize).max(1)
    });
    let change = move |by: i32| {
        move || state.change_daily_goal(by)
    };
    row()
        .test_id("goal-card")
        .justify_between()
        .p_4()
        .gap_4()
        .rounded(px(10.0))
        .bg(palette::SIDEBAR_BG)
        .child(
            view()
                .gap_1()
                .child(small("Done today"))
                .child(
                    body(move || format!("{} of {}", done.get(), state.daily_goal.get()))
                        .test_id("goal-progress")
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    row()
                        .gap_1()
                        .child(small("Daily goal"))
                        .child(kit::chip("goal-less", "−", || false, change(-1)))
                        .child(kit::chip("goal-more", "+", || false, change(1))),
                ),
        )
        .child(row().items_end().gap_2().child(each(
            move || week.get(),
            |(day, _)| *day,
            move |entry, _| {
                let day = entry.get_untracked().0;
                view()
                    .items_center()
                    .gap_1()
                    .child(small(move || entry.get().1.to_string()))
                    .child(
                        view()
                            .w(px(22.0))
                            .rounded(px(3.0))
                            .h(move || px((entry.get().1 as f32 / top.get() as f32 * HEIGHT).max(2.0)))
                            .bg(move || {
                                if entry.get().1 >= state.daily_goal.get() as usize {
                                    palette::brand()
                                } else {
                                    palette::BORDER_STRONG
                                }
                            }),
                    )
                    .child(small(day.format("%a").to_string()))
            },
        )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_completions_per_local_day() {
        let now = Local::now();
        let at = |days: i64| (now - Duration::days(days)).to_rfc3339();
        let tasks: Vec<Task> = [at(0), at(0), at(6), at(7)]
            .iter()
            .map(|at| serde_json::from_value(json!({"id": "1", "project_id": "p", "content": "x", "completed_at": at})).unwrap())
            .collect();
        let counts: Vec<usize> =
            last_week(&tasks, now.date_naive()).into_iter().map(|(_, n)| n).collect();
        assert_eq!(counts, [1, 0, 0, 0, 0, 0, 2]);
    }
}
