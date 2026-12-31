//! What can be done with tasks: the menu of a task, and the bar shown while several are selected.

use nsh_core::prelude::*;

use crate::lists;
use crate::state::{AppState, DateTarget, date_offset_ymd, today_ymd};
use crate::ui::kit::{self, body, check_item, danger_item, icon_button, item, nested, row, separator};
use crate::ui::{icons, palette};

/// The next Saturday or Monday after today, as an offset in days.
fn days_until(weekday: chrono::Weekday) -> i64 {
    let today = chrono::Local::now().date_naive();
    (crate::dates::next_weekday(today, weekday) - today).num_days()
}

/// Quick dates: label, date phrase or `YYYY-MM-DD`.
pub fn quick_dates() -> Vec<(&'static str, String)> {
    vec![
        ("Today", today_ymd()),
        ("Tomorrow", date_offset_ymd(1)),
        ("This weekend", date_offset_ymd(days_until(chrono::Weekday::Sat))),
        ("Next week", date_offset_ymd(days_until(chrono::Weekday::Mon))),
    ]
}

/// The menu for a task, which acts on the whole selection when the task is part of it.
pub fn items(state: AppState, id: &str) -> Vec<AnyElement> {
    let ids = state.with_selection(id);
    let Some(task) = state.task(id) else { return Vec::new() };
    let one = ids.len() == 1;
    // Runs `f` on the tasks the menu was opened for.
    let act = |f: Box<dyn Fn(&[String])>| {
        let ids = ids.clone();
        move || f(&ids)
    };
    let mut out: Vec<AnyElement> = Vec::new();
    if one {
        let open = task.clone();
        out.push(item("Open", move || state.open_inspector(open.clone())).into_element());
    }
    out.push(item("Complete", act(Box::new(move |ids| state.complete_tasks(ids)))).into_element());
    if task.due.as_ref().is_some_and(|d| d.is_recurring) {
        out.push(
            item("Complete for good", act(Box::new(move |ids| state.complete_forever(ids))))
                .into_element(),
        );
    }
    if let Some(link) = crate::markdown::first_link(&task.content).filter(|_| one) {
        let link = link.to_owned();
        out.push(item("Open web link", move || drop(open_url(&link))).into_element());
    }
    out.push(separator().into_element());

    let mut dates: Vec<AnyElement> = quick_dates()
        .into_iter()
        .map(|(label, day)| {
            check_item(
                label,
                one && task.due_date_ymd() == Some(&day),
                act(Box::new(move |ids| state.move_to_day(ids, &day))),
            )
            .into_element()
        })
        .collect();
    dates.push(separator().into_element());
    dates.push(
        item(
            "Pick a date…",
            act(Box::new(move |ids| state.pick_date(DateTarget::Tasks(ids.to_vec())))),
        )
        .into_element(),
    );
    dates.push(item("No date", act(Box::new(move |ids| state.set_due(ids, None)))).into_element());
    out.push(nested("Schedule", dates).into_element());

    let priorities = (1..=4).rev().map(|p| {
        check_item(
            lists::priority_name(p),
            one && task.priority == p,
            act(Box::new(move |ids| state.set_priority(ids, p))),
        )
        .into_element()
    });
    out.push(nested("Priority", priorities.collect()).into_element());

    let labels: Vec<AnyElement> =
        lists::label_names(&state.labels.get_untracked(), &state.tasks.get_untracked())
            .into_iter()
            .map(|name| {
                let has = one && task.labels.contains(&name);
                let toggled = name.clone();
                check_item(name, has, act(Box::new(move |ids| state.toggle_label(ids, &toggled))))
                    .into_element()
            })
            .collect();
    if !labels.is_empty() {
        out.push(nested("Labels", labels).into_element());
    }

    let sections = state.sections.get_untracked();
    let mut places: Vec<AnyElement> = Vec::new();
    for project in state.projects.get_untracked() {
        let own = sections.iter().filter(|s| s.project_id == project.id);
        let entries = std::iter::once((project.name.clone(), None))
            .chain(own.map(|s| (format!("{} / {}", project.name, s.name), Some(s.id.clone()))));
        for (label, section_id) in entries {
            let here = one && task.project_id == project.id && task.section_id == section_id;
            let place = lists::Place::Section { project_id: project.id.clone(), section_id };
            places.push(
                check_item(label, here, act(Box::new(move |ids| state.drop_on_place(ids, &place))))
                    .into_element(),
            );
        }
    }
    out.push(nested("Move to", places).into_element());
    out.push(separator().into_element());

    out.push(
        item("Make a sub-task", act(Box::new(move |ids| state.indent(ids)))).into_element(),
    );
    if task.parent_id.is_some() {
        out.push(
            item("Move up a level", act(Box::new(move |ids| state.outdent(ids)))).into_element(),
        );
    }
    if one {
        let (copy, link, home) = (task.clone(), task.id.clone(), task.id.clone());
        out.push(item("Show in project", move || state.open_in_project(&home)).into_element());
        out.push(item("Duplicate", move || state.duplicate_task(copy.clone())).into_element());
        out.push(
            item("Copy link", move || state.copy_link(&link))
            .into_element(),
        );
    }
    out.push(separator().into_element());
    out.push(danger_item("Delete", act(Box::new(move |ids| state.delete_tasks(ids)))).into_element());
    out
}

/// Actions for the selected tasks.
pub fn selection_bar(state: AppState) -> impl IntoElement {
    let count = computed(move || state.selection.get().len());
    let act = move |f: fn(AppState, &[String])| move || f(state, &state.targets());
    view()
        .absolute()
        .bottom(px(20.0))
        .left(px(0.0))
        .right(px(0.0))
        .z_index(70)
        .items_center()
        .child(
            row()
                .test_id("selection-bar")
                .gap_2()
                .p_2()
                .pl_3()
                .rounded(px(10.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_xl()
                .child(
                    body(move || match count.get() {
                        1 => "1 selected".to_owned(),
                        n => format!("{n} selected"),
                    })
                    .font_weight(FontWeight::SEMIBOLD),
                )
                .child(kit::button("bulk-complete", "Complete", act(|s, ids| s.complete_tasks(ids))))
                .child(kit::button("bulk-today", "Today", act(|s, ids| s.move_to_day(ids, &today_ymd()))))
                .child(kit::button(
                    "bulk-schedule",
                    "Schedule",
                    act(|s, ids| s.pick_date(DateTarget::Tasks(ids.to_vec()))),
                ))
                .children((1..=4).rev().map(|p| {
                    icon_button(
                        &format!("bulk-p{}", 5 - p),
                        lists::priority_name(p),
                        crate::ui::priority_flag(p, 13.0),
                        move || state.set_priority(&state.targets(), p),
                    )
                }))
                .child(icon_button(
                    "bulk-delete",
                    "Delete",
                    icons::trash_2(14.0, palette::DATE_OVERDUE),
                    act(|s, ids| s.delete_tasks(ids)),
                ))
                .child(icon_button(
                    "bulk-clear",
                    "Clear selection",
                    icons::x(14.0, palette::TEXT_SECONDARY),
                    move || state.selection.set(Default::default()),
                )),
        )
}
