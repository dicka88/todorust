//! The open view: title, tools, and its tasks as a list, a board or a calendar.

use chrono::{Duration, NaiveDate};
use nsh_base::{input, title_bar};
use nsh_core::prelude::*;

use crate::api::priority_color_hex;
use crate::dates::duration_label;
use crate::markdown::plain;
use crate::lists::{self, Group, GroupBy, Layout, Place, Row, SortBy};
use crate::state::{
    ActiveView, AppState, DateTarget, active_view_title, date_offset_ymd, inbox_project_id, short_date,
    today_ymd,
};
use crate::ui::kit::{self, body, chip, heading, icon_button, row, small};
use crate::ui::{BAR, icons, month, pages, palette, profile, quick_add, sidebar, task_menu};

pub fn main_pane(state: AppState) -> impl IntoElement {
    let groups = computed(move || state.groups());
    let layout = computed(move || state.options().layout);
    view()
        .flex_1()
        .h_full()
        .relative()
        .flex_col()
        .bg(palette::BG)
        .child(top_bar(state))
        // Over the details while they are open.
        .child(when(
            move || state.error_banner.get().is_some() && state.selected_task_id.get().is_none(),
            move || error_banner(state),
        ))
        .child(
            when(
                move || state.active_view.get() == ActiveView::Completed,
                move || pages::completed(state),
            )
            .otherwise(move || {
                when(
                    move || state.active_view.get() == ActiveView::FiltersLabels,
                    move || pages::filters_and_labels(state),
                )
                .otherwise(move || {
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(when(move || layout.get() != Layout::List, move || {
                            view().px(px(MARGIN)).child(view_header(state))
                        }))
                        .child(when(
                            move || state.active_view.get() == ActiveView::Upcoming
                                && layout.get() == Layout::Board,
                            move || view().px(px(MARGIN)).child(week_strip(state)),
                        ))
                        .child(when(move || layout.get() == Layout::List, move || list(state, groups)))
                        .child(when(move || layout.get() == Layout::Board, move || board(state, groups)))
                        .child(when(
                            move || layout.get() == Layout::Calendar,
                            move || month::calendar_view(state),
                        ))
                })
            }),
        )
        .child(when(
            move || !state.selection.get().is_empty() && state.undo_toast.get().is_none(),
            move || task_menu::selection_bar(state),
        ))
        .child(when(move || state.view_menu_open.get(), move || view_options(state)))
}

/// How far the content of a board is from the edges.
const MARGIN: f32 = 24.0;
/// The width of a list, and the room in it left of the checkboxes, for the arrows that fold.
const LIST: f32 = 848.0;
const GUTTER: f32 = 24.0;

fn top_bar(state: AppState) -> impl IntoElement {
    let lists_tasks = computed(move || state.active_view.get().is_task_list());
    title_bar().h(px(BAR)).child(
        row()
            .flex_1()
            .justify_between()
            .px_4()
            .gap_2()
            .child(row().child(when(move || !state.sidebar_beside(), move || {
                row()
                    .gap(px(4.0))
                    .child(sidebar::navigation(state, "sidebar-expand", "Show sidebar"))
                    .child(sidebar::search_button(state))
            })))
            .child(
                row()
                    .gap_2()
                    .child(when(move || lists_tasks.get() && state.find_open.get(), move || find_box(state)))
                    .child(when(move || lists_tasks.get(), move || display_button(state)))
                    .child(when(move || lists_tasks.get(), move || {
                        kit::more_button("view-menu-btn", "More", move || view_menu(state))
                    })),
            ),
    )
}

/// The layout, and how many display options differ from the usual.
fn display_button(state: AppState) -> impl IntoElement {
    let tint = palette::TEXT_SECONDARY;
    row()
        .test_id("view-options-btn")
        .label("Display options")
        .h(px(28.0))
        .px_2()
        .gap(px(7.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .bg(move || if state.view_menu_open.get() { palette::CHIP_BG } else { AdaptiveColor::TRANSPARENT })
        .on_press(move || state.toggle_view_menu())
        .child(when(move || state.options().layout == Layout::List, move || icons::list_icon(16.0, tint)))
        .child(when(move || state.options().layout == Layout::Board, move || icons::columns_3(16.0, tint)))
        .child(when(move || state.options().layout == Layout::Calendar, move || icons::calendar(16.0, tint)))
        // In a narrow window the icon has to do, with the number.
        .child(when(move || !state.is_narrow() || state.options().changes() > 0, move || {
            body(move || match (state.options().changes(), state.is_narrow()) {
                (0, _) => "Display".to_owned(),
                (n, true) => n.to_string(),
                (n, false) => format!("Display: {n}"),
            })
            .font_weight(FontWeight::MEDIUM)
            .text_color(tint)
        }))
}

fn find_box(state: AppState) -> impl IntoElement {
    row()
        .w(px(220.0))
        .h(px(28.0))
        .pl_2()
        .gap(px(6.0))
        .rounded(px(6.0))
        .bg(palette::MUTED_BG)
        .child(icons::search(13.0, palette::TEXT_MUTED))
        .child(
            input()
                .test_id("search-input")
                .element_ref(&state.search_ref)
                .flex_1()
                .value(move || state.search_query.get())
                .placeholder("Find in this view")
                .placeholder_color(color(palette::TEXT_MUTED))
                .text_size(px(13.0))
                .text_color(palette::TEXT)
                .auto_correct(false)
                .auto_focus(true)
                .on_change(move |v: &str| state.search_query.set(v.to_owned())),
        )
        .child(icon_button("search-close", "Close search", icons::x(12.0, palette::TEXT_MUTED), move || {
            state.close_find();
        }))
}

/// What can be done with the view on screen.
fn view_menu(state: AppState) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let view = state.active_view.get_untracked();
    let project = untracked(move || open_project(state));
    if let Some(project) = &project {
        let (edit, favorite) = (project.clone(), project.id.clone());
        out.push(kit::item("Edit project…", move || state.open_edit_project(edit.clone())).into_element());
        out.push(
            kit::item(
                if project.is_favorite { "Remove from favorites" } else { "Add to favorites" },
                move || state.toggle_project_favorite(favorite.clone()),
            )
            .into_element(),
        );
    }
    if let ActiveView::Filter(id) = &view
        && let Some(filter) = state.filters.get_untracked().into_iter().find(|f| f.id == *id)
    {
        out.push(kit::item("Edit filter…", move || state.edit_filter(filter.clone())).into_element());
    }
    if let ActiveView::Label(name) = view {
        out.push(kit::item("Edit label…", move || state.edit_label(&name)).into_element());
    }
    if untracked(move || state.section_project()).is_some() {
        out.push(kit::item("Add section", move || state.open_new_section()).into_element());
    }
    out.push(kit::item("Find in this view", move || state.open_find()).into_element());
    out.push(kit::item("Print", move || profile::print(state)).into_element());
    if let Some(project) = project {
        out.push(kit::separator().into_element());
        out.push(
            kit::danger_item("Delete project…", move || state.confirm_delete_project(project.clone()))
                .into_element(),
        );
    }
    out
}

pub fn error_banner(state: AppState) -> impl IntoElement {
    row()
        .test_id("error-banner")
        .mx_6()
        .mt_2()
        .p_3()
        .gap_3()
        .rounded(px(8.0))
        .bg(palette::DATE_OVERDUE.opacity(0.10))
        .child(icons::alert_circle(15.0, palette::DATE_OVERDUE))
        .child(
            body(move || state.error_banner.get().unwrap_or_default())
                .flex_1()
                .text_color(palette::DATE_OVERDUE),
        )
        .child(icon_button(
            "error-dismiss",
            "Dismiss",
            icons::x(14.0, palette::DATE_OVERDUE),
            move || state.error_banner.set(None),
        ))
}

fn open_project(state: AppState) -> Option<crate::api::Project> {
    let ActiveView::Project(id) = state.active_view.get() else { return None };
    state.projects.get().into_iter().find(|p| p.id == id)
}

fn view_header(state: AppState) -> impl IntoElement {
    let count = computed(move || state.count(&state.active_view.get()));
    let red = palette::brand();
    view()
        .pt_4()
        .pb_3()
        .gap(px(6.0))
        .child(
            row()
                .gap(px(10.0))
                .child(when(move || state.active_view.get() == ActiveView::Inbox, move || icons::inbox(20.0, red)))
                .child(when(move || state.active_view.get() == ActiveView::Today, move || {
                    icons::today_calendar(chrono::Datelike::day(&chrono::Local::now()), 21.0, red)
                }))
                .child(when(move || state.active_view.get() == ActiveView::Upcoming, move || {
                    icons::calendar_days(20.0, red)
                }))
                .child(heading(move || active_view_title(state)).test_id("view-title"))
                .child(view().flex_1())
                .child(when(
                    move || matches!(state.active_view.get(), ActiveView::Query(_)),
                    move || {
                        kit::button("save-query-btn", "Save as filter", move || {
                            if let ActiveView::Query(query) = state.active_view.get_untracked() {
                                state.new_filter(&query);
                            }
                        })
                    },
                )),
        )
        .child(when(
            move || !matches!(
                state.active_view.get(),
                ActiveView::Project(_) | ActiveView::Inbox | ActiveView::Upcoming
            ),
            move || {
                row()
                    .gap(px(5.0))
                    .child(icons::check_circle_2(13.0, palette::TEXT_MUTED))
                    .child(
                        body(move || match count.get() {
                            1 => "1 task".to_owned(),
                            n => format!("{n} tasks"),
                        })
                        .test_id("view-count")
                        .text_color(palette::TEXT_MUTED),
                    )
            },
        ))
}

/// Jumps Upcoming to a day; the arrows move a week.
fn week_strip(state: AppState) -> impl IntoElement {
    let from = move || state.week_from.get().parse::<NaiveDate>().unwrap_or_default();
    row()
        .test_id("upcoming-week-strip")
        .pb_3()
        .gap_1()
        .child(icon_button("week-prev", "Previous week", icons::chevron_left(14.0, palette::TEXT_SECONDARY), move || state.move_week(-7)))
        .child(each(
            move || (0..7).map(|n| from() + Duration::days(n)).collect::<Vec<_>>(),
            |day| *day,
            move |day, _| {
                let day = day.get_untracked();
                let key = day.format("%Y-%m-%d").to_string();
                let id = format!("day-tab-{key}");
                let first = key.clone();
                chip(
                    &id,
                    // Under each other where they do not fit beside each other.
                    move || day.format(if state.is_narrow() { "%a\n%-d" } else { "%a %-d" }).to_string(),
                    move || state.upcoming_from.get() == first,
                    move || {
                        AppState::animate_ui();
                        state.upcoming_from.set(key.clone());
                    },
                )
                .h(move || px(if state.is_narrow() { 40.0 } else { 26.0 }))
                .flex_1()
            },
        ))
        .child(icon_button("week-next", "Next week", icons::chevron_right(14.0, palette::TEXT_SECONDARY), move || state.move_week(7)))
        .child(chip("week-today", "Today", || false, move || state.show_today()))
}

// List

fn list(state: AppState, groups: Memo<Vec<Group>>) -> impl IntoElement {
    let is_upcoming = computed(move || state.active_view.get() == ActiveView::Upcoming);
    let has_one_adder = move || {
        !state.adds_per_group() && !matches!(state.active_view.get(), ActiveView::Query(_))
    };
    scroll().flex_1().child(
        view().items_center().child(
            view()
                .test_id("task-list")
                .w_full()
                .max_w(px(LIST))
                .pr(px(GUTTER))
                .pb_16()
                .child(view().pl(px(GUTTER)).child(view_header(state)))
                .child(when(move || is_upcoming.get(), move || {
                    view().pl(px(GUTTER)).child(week_strip(state))
                }))
                .child(when(
                    move || !is_upcoming.get() && groups.get().iter().all(|g| g.rows.is_empty()),
                    move || empty_state(state),
                ))
                .child(each(
                    move || groups.get(),
                    |g| g.id.clone(),
                    move |group, _| group_block(state, group),
                ))
                .child(when(has_one_adder, move || {
                    view()
                        .pl(px(GUTTER))
                        .child(add_here(state, "inline-add-trigger", String::new(), Place::Nowhere))
                }))
                .child(when(move || state.section_project().is_some(), move || {
                    view().pl(px(GUTTER)).child(add_section(state))
                }))
                .child(when(move || state.options().show_completed, move || {
                    view().pl(px(GUTTER)).child(completed_here(state))
                })),
        ),
    )
}

/// The completed tasks of the project or label on screen.
fn completed_here(state: AppState) -> impl IntoElement {
    let tasks = computed(move || {
        let view = state.active_view.get();
        let inbox = inbox_project_id(&state.projects.get()).map(str::to_owned);
        let mut tasks = state.completed_tasks.get();
        tasks.retain(|t| match &view {
            ActiveView::Project(id) => t.project_id == *id,
            ActiveView::Inbox => Some(&t.project_id) == inbox.as_ref(),
            ActiveView::Label(name) => t.labels.contains(name),
            _ => false,
        });
        tasks
    });
    view().test_id("completed-here").mb_3().child(each(
        move || tasks.get(),
        |t| (t.id.clone(), t.completed_at.clone()),
        move |task, _| super::pages::completed_row(state, task.get_untracked()),
    ))
}

fn group_header(state: AppState, group: ReadSignal<Group>) -> View {
    let snapshot = group.get_untracked();
    let id = snapshot.id.clone();
    let section = id.strip_prefix("sec-").map(str::to_owned);
    let title = move || {
        row()
            .flex_1()
            .gap_2()
            .child(
                body(move || group.get().title)
                    .text_size(px(14.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || {
                        if group.get().is_overdue { palette::DATE_OVERDUE } else { palette::TEXT }
                    }),
            )
            .child(
                body(move || group.get().rows.iter().filter(|r| r.depth == 0).count().to_string())
                    .text_color(palette::TEXT_MUTED),
            )
    };
    let mut el = row().test_id(&format!("group-{id}")).min_h(px(34.0));
    if let Some(section) = section {
        let editing = section.clone();
        let (fold, folded) = (id.clone(), id.clone());
        el = el
            .child(
                view()
                    .test_id(&format!("fold-{fold}"))
                    .label("Show or hide section")
                    .w(px(GUTTER))
                    .h(px(24.0))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_press(move || state.toggle_collapsed(&fold))
                    .child(
                        when(
                            move || state.collapsed.get().contains(&folded),
                            || icons::chevron_right(15.0, palette::TEXT_SECONDARY),
                        )
                        .otherwise(|| icons::chevron_down(15.0, palette::TEXT_SECONDARY)),
                    ),
            )
            .child(
                when(
                    move || state.editing_section_id.get().as_ref() == Some(&editing),
                    move || {
                        view().flex_1().child(kit::text_field(
                            "section-name",
                            state.editing_section_name,
                            "Section name",
                            move || state.save_section_rename(),
                        ))
                    },
                )
                .otherwise(title),
            )
            .child(kit::more_button(&format!("section-menu-{section}"), "Section actions", move || {
                let Some(open) = state.sections.get_untracked().into_iter().find(|s| s.id == section) else {
                    return Vec::new();
                };
                let gone = open.clone();
                vec![
                    kit::item("Edit section", move || {
                        state.editing_section_name.set(open.name.clone());
                        state.editing_section_id.set(Some(open.id.clone()));
                    })
                    .into_element(),
                    kit::separator().into_element(),
                    kit::danger_item("Delete section…", move || state.confirm_delete_section(gone.clone()))
                        .into_element(),
                ]
            }));
    } else {
        el = el.pl(move || px(if state.options().layout == Layout::List { GUTTER } else { 0.0 })).child(title());
    }
    if snapshot.is_overdue {
        el = el.child(
            view()
                .test_id("reschedule-overdue")
                .px_2()
                .py_1()
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(palette::ROW_HOVER))
                .on_press(move || {
                    // What is on screen, and no more: a search or a project narrows it.
                    let shown: Vec<String> =
                        group.with_untracked(|g| g.rows.iter().map(|r| r.task.id.clone()).collect());
                    state.reschedule_overdue(&shown);
                })
                .child(body("Move to today").text_color(palette::accent_ink())),
        );
    }
    el
}

/// "Add task" at the end of a list, which opens into an editor.
fn add_here(state: AppState, id: &str, group: String, place: Place) -> impl IntoElement {
    let id = id.to_owned();
    let here = group.clone();
    when(
        move || state.inline_add_open.get() && state.inline_at.with(|(at, _)| *at == here),
        move || quick_add::inline_editor(state),
    )
    .otherwise(move || {
        let (group, place) = (group.clone(), place.clone());
        kit::add_line(&id, "Add task", move || state.open_inline_add_at(&group, &place))
    })
}

/// The id of the "Add task" of a group. The one outside the sections is also the project's.
fn adder_id(group: &str) -> String {
    if group == "unsectioned" { "inline-add-trigger".to_owned() } else { format!("add-to-{group}") }
}

fn group_block(state: AppState, group: ReadSignal<Group>) -> impl IntoElement {
    let snapshot = group.get_untracked();
    let mut el = view().mb_4();
    if !snapshot.title.is_empty() {
        let header = group_header(state, group).border_1().rounded(px(6.0));
        let (key, place) = (format!("head-{}", snapshot.id), snapshot.place.clone());
        el = el
            .child(if place == Place::Nowhere {
                header.border_color(AdaptiveColor::TRANSPARENT)
            } else {
                kit::drop_target(state, key, header, move |ids, _| state.drop_on_place(&ids, &place))
            })
            .child(divider(0));
    }
    let (place, id) = (snapshot.place, snapshot.id);
    let (hidden, adder) = (id.clone(), adder_id(&id));
    let folded = computed(move || state.collapsed.get().contains(&hidden));
    let rows = place.clone();
    el.child(each(
        move || if folded.get() { Vec::new() } else { group.get().rows },
        |r| r.task.id.clone(),
        move |r, _| task_row(state, r, rows.clone()),
    ))
    .child(when(
        {
            let nowhere = place == Place::Nowhere;
            move || !nowhere && !folded.get() && state.adds_per_group()
        },
        move || view().pl(px(GUTTER)).child(add_here(state, &adder, id.clone(), place.clone())),
    ))
}

/// The line under a row, from its checkbox on.
fn divider(depth: usize) -> View {
    view().h(px(1.0)).ml(px(GUTTER + depth as f32 * 28.0)).bg(palette::BORDER)
}

fn checkbox(state: AppState, row: ReadSignal<Row>, size: f32) -> impl IntoElement {
    let id = row.get_untracked().task.id;
    let ink = move || {
        let (light, dark) = priority_color_hex(row.get().task.priority);
        AdaptiveColor::rgb(light, dark)
    };
    view()
        .test_id(&format!("check-{id}"))
        .label("Complete task")
        .group()
        .mt(px(1.0))
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .border(px(1.5))
        .border_color(ink)
        .bg(move || ink().opacity(if row.get().task.priority > 1 { 0.12 } else { 0.0 }))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .active(|s| s.scale(0.84))
        .opacity(move || if row.get().task.is_note() { 0.0_f32 } else { 1.0_f32 })
        // With Shift, a repeating task ends for good.
        .on_press(move |event: &PressEvent| {
            let ids = std::slice::from_ref(&id);
            if event.modifiers.shift {
                state.complete_forever(ids);
            } else {
                state.complete_tasks(ids);
            }
        })
        .child(
            view()
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .child(icons::check(size * 0.6, ink)),
        )
}

/// "1/16": the completed sub-tasks of a task and all it has. A press folds them.
fn subtask_count(state: AppState, row_of: ReadSignal<Row>) -> impl IntoElement {
    let id = row_of.get_untracked().task.id;
    let fold = id.clone();
    row()
        .test_id(&format!("subtasks-{id}"))
        .label("Show or hide sub-tasks")
        .gap(px(3.0))
        .cursor_pointer()
        .on_press(move || state.toggle_collapsed(&fold))
        .child(icons::git_branch(12.0, palette::TEXT_SECONDARY))
        .child(
            small(move || {
                let row = row_of.get();
                format!("{}/{}", row.done, row.done + row.children)
            })
            .text_color(palette::TEXT_SECONDARY),
        )
        .child(when(move || state.options().layout == Layout::Board && row_of.get().children > 0, move || {
            when(move || row_of.get().collapsed, || icons::chevron_right(12.0, palette::TEXT_SECONDARY))
                .otherwise(|| icons::chevron_down(12.0, palette::TEXT_SECONDARY))
        }))
}

/// The color a day is written in.
pub fn day_color(day: &str) -> AdaptiveColor {
    if day < today_ymd().as_str() {
        palette::DATE_OVERDUE
    } else if day == today_ymd() {
        palette::DATE_TODAY
    } else if day == date_offset_ymd(1) {
        palette::DATE_TOMORROW
    } else {
        palette::DATE_UPCOMING
    }
}

/// Due date, deadline, duration, sub-task count and labels of a task, and where it lives.
fn details(state: AppState, row_of: ReadSignal<Row>) -> impl IntoElement {
    let task = move || row_of.get().task;
    let shows_project = move || {
        !matches!(state.active_view.get(), ActiveView::Project(_) | ActiveView::Inbox)
    };
    let date_color = move || day_color(task().due_date_ymd().unwrap_or_default());
    // On Today, that a task is for today goes without saying.
    let day = move || {
        let task = task();
        let day = task.due_date_ymd()?.to_owned();
        (state.active_view.get() != ActiveView::Today || day != today_ymd())
            .then(|| short_date(&day, &today_ymd()))
    };
    let shows_date = move || {
        let task = task();
        day().is_some() || task.due_time().is_some() || task.due.is_some_and(|d| d.is_recurring)
    };
    let project = move || {
        let id = task().project_id;
        state.projects.with(|all| all.iter().find(|p| p.id == id).cloned())
    };
    let left = row()
        .flex_wrap()
        .flex_1()
        .gap(px(10.0))
        .child(when(move || row_of.get().children + row_of.get().done > 0, move || subtask_count(state, row_of)))
        .child(when(shows_date, move || {
            row()
                .gap(px(4.0))
                .child(when(move || day().is_some() || task().due_time().is_some(), move || {
                    row().gap(px(4.0)).child(icons::calendar(12.0, date_color)).child(
                        small(move || {
                            let time = task().due_time().map(str::to_owned);
                            [day(), time].into_iter().flatten().collect::<Vec<_>>().join(" ")
                        })
                        .text_color(date_color),
                    )
                }))
                .child(when(
                    move || task().due.is_some_and(|d| d.is_recurring),
                    move || icons::repeat(11.0, date_color),
                ))
        }))
        .child(when(move || task().duration_minutes().is_some(), move || {
            small(move || duration_label(task().duration_minutes().unwrap_or_default()))
        }))
        .child(when(move || task().deadline.is_some(), move || {
            row()
                .gap(px(3.0))
                .child(icons::target(12.0, palette::DEADLINE_TEXT))
                .child(
                    small(move || {
                        short_date(task().deadline_date_ymd().unwrap_or_default(), &today_ymd())
                    })
                    .text_color(palette::DEADLINE_TEXT),
                )
        }))
        .child(each(
            move || task().labels,
            |l| l.clone(),
            move |label, _| {
                let name = label.get_untracked();
                let open = name.clone();
                let color = state
                    .labels
                    .with_untracked(|all| all.iter().find(|l| l.name == name).and_then(|l| l.color.clone()));
                row()
                    .gap(px(3.0))
                    .cursor_pointer()
                    .on_press(move || state.set_view(ActiveView::Label(open.clone())))
                    .child(icons::tag(11.0, kit::swatch(color.as_deref())))
                    .child(small(name))
            },
        ));
    row().gap_3().child(left).child(when(shows_project, move || {
        row()
            .gap(px(5.0))
            .child(small(move || project().map(|p| p.name).unwrap_or_default()))
            .child(
                when(move || project().is_some_and(|p| p.is_inbox_project), || {
                    icons::inbox(12.0, palette::TEXT_MUTED)
                })
                .otherwise(move || {
                    icons::hash(12.0, move || kit::swatch(project().and_then(|p| p.color).as_deref()))
                }),
            )
    }))
}

fn press_row(state: AppState, row: ReadSignal<Row>) -> impl Fn(&PressEvent) + 'static {
    move |event: &PressEvent| {
        let task = row.get_untracked().task;
        if event.modifiers.cmd || event.modifiers.ctrl {
            state.toggle_selected(&task.id);
        } else if event.modifiers.shift {
            state.select_to(&task.id);
        } else if !state.selection.get_untracked().is_empty() {
            state.toggle_selected(&task.id);
        } else {
            state.close_empty_inline_add();
            state.highlight(task.id.clone());
            state.open_inspector(task);
        }
    }
}

fn row_background(state: AppState, id: String) -> impl Fn() -> AdaptiveColor {
    move || {
        if state.selection.get().contains(&id)
            || state.cursor.get().as_ref() == Some(&id)
            || state.selected_task_id.get().as_ref() == Some(&id)
        {
            palette::row_selected()
        } else {
            AdaptiveColor::TRANSPARENT
        }
    }
}

/// Dropping on a row: beside it where tasks have an order of their own, else into its group.
fn drop_on_row(state: AppState, id: String, place: Place) -> impl Fn(Vec<String>, bool) + 'static {
    move |ids, after| {
        if ids.contains(&id) {
            return;
        }
        let ordered = matches!(place, Place::Section { .. })
            && state.options().sort_by == SortBy::Manual;
        if ordered {
            state.drop_beside(&ids, &id, after);
        } else {
            state.drop_on_place(&ids, &place);
        }
    }
}

fn task_row(state: AppState, row_of: ReadSignal<Row>, place: Place) -> impl IntoElement {
    let snapshot = row_of.get_untracked();
    let id = snapshot.task.id.clone();
    let (fold, schedule, delete, menu) = (id.clone(), id.clone(), id.clone(), id.clone());
    let depth = move || row_of.get().depth;
    let el = row()
        .group()
        .items_start()
        .pl(move || px(depth() as f32 * 28.0))
        .pr_1()
        .py(px(9.0))
        // Room for the fold arrow, so names line up with and without one.
        .child(
            view().w(px(GUTTER)).h(px(20.0)).items_center().justify_center().child(when(
                move || row_of.get().children > 0,
                move || {
                    let fold = fold.clone();
                    view()
                        .test_id(&format!("fold-{fold}"))
                        .label("Show or hide sub-tasks")
                        .cursor_pointer()
                        .on_press(move || state.toggle_collapsed(&fold))
                        .child(
                            when(
                                move || row_of.get().collapsed,
                                || icons::chevron_right(15.0, palette::TEXT_SECONDARY),
                            )
                            .otherwise(|| icons::chevron_down(15.0, palette::TEXT_SECONDARY)),
                        )
                },
            )),
        )
        .child(checkbox(state, row_of, 18.0))
        .child(
            view()
                .flex_1()
                .ml(px(9.0))
                .gap(px(4.0))
                .child(body(move || plain(&row_of.get().task.content)).text_size(px(14.0)))
                .child(when(
                    move || !row_of.get().task.description.trim().is_empty(),
                    move || {
                        small(move || row_of.get().task.description)
                            .number_of_lines(1)
                            .truncate()
                            .text_color(palette::TEXT_SECONDARY)
                    },
                ))
                .child(details(state, row_of)),
        )
        // Over the corner of the row: they take no room from the rest.
        .child(
            row()
                .absolute()
                .top(px(4.0))
                .right(px(4.0))
                .opacity(0.0)
                .group_hover(|s| s.opacity(1.0))
                .child(icon_button(
                    &format!("schedule-{id}"),
                    "Schedule",
                    icons::calendar(15.0, palette::TEXT_SECONDARY),
                    move || state.pick_date(DateTarget::Tasks(vec![schedule.clone()])),
                ))
                .child(icon_button(
                    &format!("delete-{id}"),
                    "Delete",
                    icons::trash_2(15.0, palette::TEXT_SECONDARY),
                    move || state.delete_tasks(std::slice::from_ref(&delete)),
                )),
        );
    let el = view()
        .test_id(&format!("task-{id}"))
        .rounded(px(6.0))
        .border_1()
        .cursor_pointer()
        .bg(row_background(state, id.clone()))
        .hover(|s| s.bg(palette::ROW_HOVER))
        .drag_value(DragValue::new(kit::DraggedTask(id.clone())))
        .drag_preview(super::drag_chip(&snapshot.task.content))
        .on_press(press_row(state, row_of))
        .child(el);
    let el = kit::drop_target(state, format!("task-{id}"), el, drop_on_row(state, id, place));
    view()
        .child(kit::with_menu(el, move || task_menu::items(state, &menu)))
        .child(each(move || vec![depth()], |d| *d, |d, _| divider(d.get_untracked())))
}

fn add_section(state: AppState) -> impl IntoElement {
    when(move || state.new_section_open.get(), move || {
        let form = element_ref();
        let shown = form.clone();
        let is_new = std::cell::Cell::new(true);
        row()
            .element_ref(&form)
            // The menu and the shortcut open it from anywhere in a long list. It can only be
            // scrolled to once it has a place.
            .on_layout(move |_: &nsh_core::Bounds<nsh_core::Points>| {
                if is_new.replace(false) {
                    shown.reveal(
                        nsh_core::RevealOptions::default()
                            .vertical(nsh_core::ScrollAlignment::Nearest)
                            .horizontal(nsh_core::ScrollAlignment::Nearest)
                            .animated(false),
                    );
                }
            })
            .mt_2()
            .gap_2()
            .child(view().flex_1().child(kit::text_field(
                "new-section-name",
                state.new_section_name,
                "Section name",
                move || state.create_section(),
            )))
            .child(kit::primary_button("new-section-save", "Add section", move || state.create_section()))
            .child(kit::button("new-section-cancel", "Cancel", move || state.new_section_open.set(false)))
    })
    .otherwise(move || {
        row()
            .test_id("add-section-btn")
            .h(px(34.0))
            .gap(px(10.0))
            .rounded(px(7.0))
            .cursor_pointer()
            .hover(|s| s.bg(palette::ROW_HOVER))
            .on_press(move || state.open_new_section())
            .child(icons::layers(17.0, palette::TEXT_MUTED))
            .child(body("Add section").text_size(px(14.0)).text_color(palette::TEXT_MUTED))
    })
}

fn empty_state(state: AppState) -> impl IntoElement {
    let error = computed(move || {
        let view = state.active_view.get();
        state.with_data(|data| lists::query_error(data, &view))
    });
    view()
        .test_id("empty-state")
        .items_center()
        .gap_2()
        .py_16()
        .child(icons::check_circle_2(30.0, palette::DONE))
        .child(body(move || {
            if let Some(error) = error.get() {
                return error;
            }
            if !state.search_query.get().trim().is_empty() || state.options().is_filtering() {
                return "No task here matches".to_owned();
            }
            match state.active_view.get() {
                ActiveView::Today => "Nothing left for today".to_owned(),
                ActiveView::Inbox => "Your inbox is empty".to_owned(),
                _ => "No tasks yet".to_owned(),
            }
        }))
}

// Board

const COLUMN: f32 = 270.0;

fn board(state: AppState, groups: Memo<Vec<Group>>) -> impl IntoElement {
    scroll().horizontal().flex_1().min_h(px(0.0)).test_id("board").child(
        row()
            .h_full()
            .items_start()
            .gap(px(24.0))
            .px(px(MARGIN))
            .pb_4()
            .child(each(
                move || groups.get(),
                |g| g.id.clone(),
                move |group, _| board_column(state, group),
            ))
            .child(when(move || state.section_project().is_some(), move || {
                view().w(px(COLUMN)).child(add_section(state))
            })),
    )
}

/// A column scrolls by itself, with its "Add task" always in sight.
fn board_column(state: AppState, group: ReadSignal<Group>) -> impl IntoElement {
    let snapshot = group.get_untracked();
    let (key, place, id) = (format!("column-{}", snapshot.id), snapshot.place.clone(), snapshot.id);
    let mut column = view()
        .test_id(&key)
        .w(px(COLUMN))
        .flex_shrink_0()
        .min_h(px(160.0))
        .max_h_full()
        .rounded(px(10.0))
        .border_1();
    if !snapshot.title.is_empty() {
        column = column.child(group_header(state, group).pb_1());
    }
    let hidden = id.clone();
    let folded = computed(move || state.collapsed.get().contains(&hidden));
    let row_place = place.clone();
    column = column.child(when(move || !folded.get() && !group.get().rows.is_empty(), move || {
        let row_place = row_place.clone();
        scroll().flex_shrink(1.0).min_h(px(0.0)).child(view().gap(px(10.0)).px(px(2.0)).py_1().child(each(
            move || lists::cards(group.get().rows),
            |(row, _)| row.task.id.clone(),
            move |card, _| board_card(state, card, row_place.clone()),
        )))
    }));
    if place == Place::Nowhere {
        return column.border_color(AdaptiveColor::TRANSPARENT);
    }
    let (adder, at) = (adder_id(&id), place.clone());
    let column = column.child(when(move || !folded.get(), move || {
        let editing = {
            let id = id.clone();
            move || state.inline_add_open.get() && state.inline_at.with(|(open, _)| *open == id)
        };
        view()
            .flex_shrink_0()
            .px(px(2.0))
            .pl(move || px(if editing() { 2.0 } else { 14.0 }))
            .child(add_here(state, &adder, id.clone(), at.clone()))
    }));
    kit::drop_target(state, key, column, move |ids, _| state.drop_on_place(&ids, &place))
}

/// A task with its sub-tasks in it.
fn board_card(state: AppState, card: ReadSignal<(Row, Vec<Row>)>, place: Place) -> impl IntoElement {
    let under = place.clone();
    view()
        .rounded(px(10.0))
        .border_1()
        .border_color(palette::CARD_BORDER)
        .bg(palette::CARD)
        .shadow_sm()
        .overflow_hidden()
        .child(each(
            move || vec![card.get().0],
            |r| r.task.id.clone(),
            move |r, _| card_row(state, r, place.clone()),
        ))
        .child(each(
            move || card.get().1,
            |r| (r.task.id.clone(), r.depth),
            move |r, _| {
                let depth = r.get_untracked().depth as f32;
                view()
                    .child(view().h(px(1.0)).ml(px(depth * 14.0)).bg(palette::CARD_BORDER))
                    .child(card_row(state, r, under.clone()))
            },
        ))
}

fn card_row(state: AppState, row_of: ReadSignal<Row>, place: Place) -> impl IntoElement {
    let snapshot = row_of.get_untracked();
    let id = snapshot.task.id.clone();
    let menu = id.clone();
    let el = row()
        .test_id(&format!("task-{id}"))
        .items_start()
        .gap(px(8.0))
        .py(px(10.0))
        .pr(px(10.0))
        .pl(px(13.0 + (snapshot.depth.saturating_sub(1)) as f32 * 18.0))
        .rounded(px(9.0))
        .border_1()
        .cursor_pointer()
        .bg(row_background(state, id.clone()))
        .hover(|s| s.bg(palette::ROW_HOVER))
        .drag_value(DragValue::new(kit::DraggedTask(id.clone())))
        .drag_preview(super::drag_chip(&snapshot.task.content))
        .on_press(press_row(state, row_of))
        .child(checkbox(state, row_of, 17.0))
        .child(
            view()
                .flex_1()
                .gap(px(5.0))
                .child(body(move || plain(&row_of.get().task.content)).text_size(px(14.0)))
                .child(details(state, row_of)),
        );
    let el = kit::drop_target(state, format!("task-{id}"), el, drop_on_row(state, id, place));
    kit::with_menu(el, move || task_menu::items(state, &menu))
}

// Display options

/// The queries the date and deadline choices stand for.
const ONLY: [&str; 6] =
    ["date: today", "7 days", "overdue", "no date", "!no deadline", "deadline before: today"];

/// List, board and calendar, each with its picture.
fn layouts(state: AppState) -> impl IntoElement {
    let tile = move |id: &str, label: &'static str, layout: Layout, icon: fn(Memo<AdaptiveColor>) -> AnyElement| {
        let chosen = computed(move || state.options().layout == layout);
        let ink = computed(move || if chosen.get() { palette::accent_ink() } else { palette::TEXT_SECONDARY });
        view()
            .test_id(id)
            .label(label)
            .flex_1()
            .h(px(54.0))
            .gap(px(4.0))
            .rounded(px(7.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(move || if chosen.get() { palette::accent_tint() } else { AdaptiveColor::TRANSPARENT })
            .on_press(move || state.set_options(|o| o.layout = layout))
            .child(icon(ink))
            .child(text(label).text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(move || ink.get()))
    };
    view().gap_1().child(small("Layout")).child(
        row()
            .p(px(3.0))
            .gap(px(2.0))
            .rounded(px(9.0))
            .bg(palette::MUTED_BG)
            .child(tile("layout-list", "List", Layout::List, |c| icons::list_icon(18.0, move || c.get()).into_element()))
            .child(tile("layout-board", "Board", Layout::Board, |c| {
                icons::columns_3(18.0, move || c.get()).into_element()
            }))
            .child(tile("layout-calendar", "Calendar", Layout::Calendar, |c| {
                icons::calendar(18.0, move || c.get()).into_element()
            })),
    )
}

fn view_options(state: AppState) -> impl IntoElement {
    fn choices<T: Copy + PartialEq + 'static>(
        state: AppState,
        prefix: &str,
        title: &'static str,
        all: &[(&'static str, T)],
        read: fn(&lists::ViewOptions) -> T,
        write: fn(&mut lists::ViewOptions, T),
    ) -> impl IntoElement {
        let prefix = prefix.to_owned();
        view().gap_1().child(small(title)).child(row().flex_wrap().gap_1().children(
            all.iter().copied().map(move |(label, value)| {
                chip(
                    &format!("{prefix}-{}", label.to_lowercase()),
                    label,
                    move || read(&state.options()) == value,
                    move || state.set_options(|o| write(o, value)),
                )
            }),
        ))
    }
    let labels = lists::label_names(&state.labels.get_untracked(), &state.tasks.get_untracked());
    view()
        .absolute()
        // Below the title bar, so the button that opened it still closes it.
        .top(px(BAR))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .z_index(90)
        .items_end()
        .on_press(move || state.close_view_menu())
        .child(
            view()
                .test_id("view-options-popover")
                .mt_1()
                .mr_4()
                .w(px(300.0))
                .max_h(|| px(nsh_core::element::window().height.0 - BAR - 16.0))
                .overflow_hidden()
                .rounded(px(10.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .on_press(|| {})
                .child(scroll().flex_shrink(1.0).child(view().p_3().gap_3()
                .child(layouts(state))
                .child(choices(
                    state,
                    "group",
                    "Group by",
                    &[
                        ("Default", GroupBy::Default),
                        ("None", GroupBy::None),
                        ("Date", GroupBy::Date),
                        ("Deadline", GroupBy::Deadline),
                        ("Priority", GroupBy::Priority),
                        ("Label", GroupBy::Label),
                        ("Project", GroupBy::Project),
                        ("Added", GroupBy::Added),
                    ],
                    |o| o.group_by,
                    |o, v| o.group_by = v,
                ))
                .child(choices(
                    state,
                    "sort",
                    "Sort by",
                    &[
                        ("Manual", SortBy::Manual),
                        ("Date", SortBy::Date),
                        ("Deadline", SortBy::Deadline),
                        ("Priority", SortBy::Priority),
                        ("Added", SortBy::Added),
                        ("Name", SortBy::Name),
                    ],
                    |o| o.sort_by,
                    |o, v| o.sort_by = v,
                ))
                .child(choices(
                    state,
                    "order",
                    "Order",
                    &[("Ascending", false), ("Descending", true)],
                    |o| o.descending,
                    |o, v| o.descending = v,
                ))
                .child(choices(
                    state,
                    "date",
                    "Only date",
                    &[
                        ("Any", None),
                        ("Today", Some("date: today")),
                        ("Week", Some("7 days")),
                        ("Overdue", Some("overdue")),
                        ("None", Some("no date")),
                    ],
                    |o| ONLY.into_iter().find(|q| o.only_date.as_deref() == Some(q)),
                    |o, v| o.only_date = v.map(str::to_owned),
                ))
                .child(choices(
                    state,
                    "deadline",
                    "Only deadline",
                    &[("Any", None), ("Set", Some("!no deadline")), ("Missed", Some("deadline before: today"))],
                    |o| ONLY.into_iter().find(|q| o.only_deadline.as_deref() == Some(q)),
                    |o, v| o.only_deadline = v.map(str::to_owned),
                ))
                .child(choices(
                    state,
                    "only",
                    "Only priority",
                    &[("Any", None), ("P1", Some(4)), ("P2", Some(3)), ("P3", Some(2)), ("P4", Some(1))],
                    |o| o.only_priority,
                    |o, v| o.only_priority = v,
                ))
                .child(view().gap_1().child(small("Only label")).child(
                    row().flex_wrap().gap_1().children(labels.into_iter().map(move |name| {
                        let shown = name.clone();
                        let set = name.clone();
                        chip(
                            &format!("only-label-{name}"),
                            format!("@{name}"),
                            move || state.options().only_label.as_ref() == Some(&shown),
                            move || {
                                state.set_options(|o| {
                                    let same = o.only_label.as_ref() == Some(&set);
                                    o.only_label = (!same).then(|| set.clone());
                                });
                            },
                        )
                    })),
                ))
                .child(when(
                    move || {
                        let view = state.active_view.get();
                        matches!(view, ActiveView::Project(_) | ActiveView::Inbox | ActiveView::Label(_))
                    },
                    move || {
                        chip(
                            "show-completed",
                            "Completed tasks",
                            move || state.options().show_completed,
                            move || {
                                state.set_options(|o| o.show_completed = !o.show_completed);
                                state.load_completed_tasks();
                            },
                        )
                    },
                ))
                .child(kit::button("options-reset", "Reset", move || {
                    state.set_options(|o| *o = lists::ViewOptions { layout: o.layout, ..Default::default() });
                }))
                )),
        )
}

pub fn undo_toast(state: AppState) -> impl IntoElement {
    row()
        .test_id("undo-toast")
        .absolute()
        .bottom(px(16.0))
        // Beside the sidebar, whose foot has the account.
        .left(move || px(if state.sidebar_beside() { 304.0 } else { 24.0 }))
        .z_index(130)
        .h(px(44.0))
        .pl_4()
        .pr_2()
        .gap_4()
        .rounded(px(8.0))
        .bg(palette::TOAST_BG)
        .shadow_xl()
        .child(
            body(move || state.undo_toast.get().map(|t| t.message).unwrap_or_default())
                .text_color(palette::TOAST_TEXT),
        )
        .child(
            view()
                .test_id("undo-btn")
                .px_2()
                .py_1()
                .rounded(px(5.0))
                .cursor_pointer()
                .on_press(move || state.trigger_undo())
                .child(
                    body("Undo")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::TOAST_UNDO),
                ),
        )
        .child(
            view()
                .test_id("undo-dismiss")
                .label("Dismiss")
                .p_1()
                .cursor_pointer()
                .on_press(move || state.dismiss_undo_toast())
                .child(icons::x(13.0, palette::TOAST_TEXT)),
        )
}

/// The task's name under the pointer while it is dragged.
pub fn drag_chip(content: &str) -> impl IntoElement {
    view()
        .max_w(px(260.0))
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .bg(palette::SURFACE)
        .border_1()
        .border_color(palette::brand())
        .shadow_xl()
        .child(body(content.to_owned()).number_of_lines(1).truncate())
}

/// A priority's flag in its color.
pub fn priority_flag(priority: u8, size: f32) -> AnyElement {
    let (light, dark) = priority_color_hex(priority);
    if priority > 1 {
        icons::flag_filled_hex(size, light).into_element()
    } else {
        icons::flag(size, AdaptiveColor::rgb(light, dark)).into_element()
    }
}
