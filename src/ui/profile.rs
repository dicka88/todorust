//! The account at the foot of the sidebar: its menu, the settings, and printing.

use std::time::Duration;

use chrono::Local;
use nsh_base::{menu, menu_item};
use nsh_core::prelude::*;

use crate::print::{Line, Sheet, SheetGroup};
use crate::state::{ActiveView, AppState, SettingsPage, active_view_title, ago, clock_label, short_date, today_ymd};
use crate::ui::about_modal::APP_VERSION;
use crate::ui::kit::{self, body, icon_button, row, small};
use crate::ui::{icons, palette};

/// How much of the daily goal is done, from 0 to 1.
fn progress(state: AppState) -> f32 {
    let goal = state.daily_goal.get().max(1) as f32;
    (state.done_today().unwrap_or(0) as f32 / goal).min(1.0)
}

fn goal_line(state: AppState) -> String {
    let goal = state.daily_goal.get();
    match state.done_today() {
        Some(done) if goal > 0 => format!("{done}/{goal} tasks"),
        Some(done) => format!("{done} tasks today"),
        None => format!("Daily goal: {goal}"),
    }
}

/// What to call the account: its name, or its address.
pub fn name(state: AppState) -> String {
    let profile = state.profile.get();
    [profile.full_name, profile.email]
        .into_iter()
        .find(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Account".to_owned())
}

/// The account's picture, or its first letter.
pub fn face(state: AppState, size: f32) -> impl IntoElement {
    let photo = computed(move || state.profile.with(|p| p.avatar.clone()));
    view()
        .size(px(size))
        .flex_shrink_0()
        .relative()
        .rounded_full()
        .overflow_hidden()
        .bg(palette::CHIP_BG)
        .items_center()
        .justify_center()
        // Under the picture, for while it loads or cannot.
        .child(
            text(move || name(state).trim().chars().next().unwrap_or('A').to_uppercase().to_string())
                .text_size(px(size * 0.46))
                .font_weight(FontWeight::BOLD)
                .text_color(palette::TEXT),
        )
        .child(each(
            move || photo.get().into_iter().collect::<Vec<_>>(),
            |url| url.clone(),
            move |url, _| {
                image(nsh_core::element::ImageSrc::from(url.get_untracked()))
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .size(px(size))
                    .rounded_full()
            },
        ))
}

/// The same with the day's progress around it.
fn avatar(state: AppState) -> impl IntoElement {
    view()
        .size(px(28.0))
        .flex_shrink_0()
        .relative()
        .items_center()
        .justify_center()
        .child(
            view()
                .absolute()
                .inset(px(0.0))
                .child(icons::progress_ring(28.0, move || progress(state))),
        )
        .child(face(state, 21.0))
}

pub fn footer(state: AppState) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .gap_1()
        .child(when(move || state.offline.get(), move || {
            small(move || match state.last_synced_at.get() {
                Some(at) => format!("Offline · synced at {}", clock_label(at, Local::now())),
                None => "Offline".to_owned(),
            })
            .test_id("sync-status")
            .px_2()
        }))
        .child(
            row()
                .justify_between()
                .gap_1()
                .child(account_menu(state))
                .child(help_menu(state)),
        )
}

fn help_menu(state: AppState) -> impl IntoElement {
    let tint = palette::TEXT_SECONDARY;
    menu()
        .placement(Placement::Top)
        .align(Align::End)
        .offset(px(6.0))
        .popup_style(|s| kit::popup_style(s).w(px(230.0)))
        .trigger(icon_button("help-btn", "Help", icons::circle_help(18.0, tint), || {}))
        .child(when(|| true, move || {
            view()
                .child(line("shortcuts-btn", icons::keyboard(16.0, tint), "Keyboard shortcuts", "?", move || {
                    state.open_shortcuts();
                }))
                .child(line("about-btn", icons::info(16.0, tint), "About Todorust", "", move || state.open_about()))
        }))
}

fn line(
    id: &str,
    icon: impl IntoElement,
    label: &'static str,
    hint: impl IntoReactive<SharedString>,
    on_select: impl Fn() + 'static,
) -> impl IntoElement {
    menu_item()
        .test_id(id)
        .accessibility_label(label)
        .on_select(on_select)
        .px_2()
        .py(px(6.0))
        .rounded(px(5.0))
        .focus(|s| s.bg(palette::SIDEBAR_HOVER))
        .child(
            row()
                .gap(px(10.0))
                .child(icon)
                .child(body(label).flex_1())
                .child(small(hint)),
        )
}

fn account_menu(state: AppState) -> impl IntoElement {
    menu()
        .placement(Placement::Top)
        .offset(px(6.0))
        .popup_style(|s| kit::popup_style(s).w(px(264.0)))
        .trigger(
            row()
                .test_id("profile-btn")
                .label("Account")
                .h(px(34.0))
                .px(px(6.0))
                .gap_2()
                .flex_shrink(1.0)
                .rounded(px(7.0))
                .cursor_pointer()
                .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                .child(avatar(state))
                .child(
                    body(move || name(state).split_whitespace().next().unwrap_or("Account").to_owned())
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .max_w(px(130.0))
                        .number_of_lines(1)
                        .truncate(),
                )
                .child(icons::chevron_down(13.0, palette::TEXT_SECONDARY)),
        )
        .child(items(state))
}

fn items(state: AppState) -> impl IntoElement {
    // "10 seconds ago" goes on counting while the menu is open.
    let now = signal(Local::now());
    let _ = set_interval(Duration::from_secs(1), move || now.set(Local::now()));
    let tint = palette::TEXT_SECONDARY;
    view()
        .test_id("account-menu")
        .child(
            menu_item()
                .test_id("menu-goal")
                .accessibility_label("Daily goal")
                .on_select(move || state.set_view(ActiveView::Completed))
                .px_2()
                .py(px(6.0))
                .rounded(px(5.0))
                .focus(|s| s.bg(palette::SIDEBAR_HOVER))
                .child(
                    row()
                        .gap(px(10.0))
                        .child(icons::progress_ring(17.0, move || progress(state)))
                        .child(
                            view()
                                .flex_1()
                                .child(
                                    body(move || name(state))
                                        .test_id("menu-name")
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .number_of_lines(1)
                                        .truncate(),
                                )
                                .child(small(move || goal_line(state)).test_id("menu-goal-line")),
                        )
                        .child(small("O then P")),
                ),
        )
        .child(kit::separator())
        .child(line("menu-settings", icons::settings(16.0, tint), "Settings", "O then S", move || {
            state.open_settings(SettingsPage::Account);
        }))
        .child(kit::separator())
        .child(line("menu-completed", icons::activity(16.0, tint), "Reporting", "G then A", move || {
            state.set_view(ActiveView::Completed);
        }))
        .child(line("menu-performance", icons::gauge(16.0, tint), "Performance", "⌥⌘P", move || {
            state.performance_open.set(true);
        }))
        .child(line("menu-print", icons::printer(16.0, tint), "Print", "⌘P", move || print(state)))
        .child(kit::separator())
        .child(line(
            "menu-sync",
            icons::refresh_cw(16.0, tint),
            "Sync",
            move || match state.last_synced_at.get() {
                _ if state.syncing.get() => "Syncing…".to_owned(),
                Some(at) => ago(at, now.get()),
                None => "Never".to_owned(),
            },
            move || state.sync_now(),
        ))
        .child(kit::separator())
        .child(line("menu-log-out", icons::log_out(16.0, tint), "Log out", "", move || {
            state.confirm_disconnect();
        }))
        .child(kit::separator())
        .child(small(format!("Todorust {APP_VERSION}")).px_2().py(px(5.0)))
}

/// Prints the view on screen.
pub fn print(state: AppState) {
    let sheet = sheet(state);
    if sheet.groups.is_empty() {
        state.error_banner.set(Some("There are no tasks in this view to print.".to_owned()));
        return;
    }
    if let Err(error) = state.config.get_untracked().printer.print(sheet) {
        state.error_banner.set(Some(error));
    }
}

/// The view on screen, for paper: a list, also of a board or a calendar.
fn sheet(state: AppState) -> Sheet {
    let title = active_view_title(state);
    let today = today_ymd();
    if state.active_view.get_untracked() == ActiveView::Completed {
        let lines = state.completed_tasks.get_untracked().into_iter().map(|task| {
            let day = task.completed_at.as_deref().and_then(|at| at.parse::<chrono::DateTime<Local>>().ok());
            Line {
                done: true,
                text: crate::markdown::plain(&task.content),
                note: day.map(|d| short_date(&d.format("%Y-%m-%d").to_string(), &today)).unwrap_or_default(),
                depth: 0,
            }
        });
        let lines: Vec<Line> = lines.collect();
        let groups = if lines.is_empty() { Vec::new() } else { vec![SheetGroup { title: String::new(), lines }] };
        return Sheet { title, groups };
    }
    if !state.active_view.get_untracked().is_task_list() {
        return Sheet { title, groups: Vec::new() };
    }
    let mut groups = Vec::new();
    for group in state.groups() {
        let lines: Vec<Line> = group
            .rows
            .iter()
            .map(|row| {
                let task = &row.task;
                let mut notes = Vec::new();
                if let Some(day) = task.due_date_ymd() {
                    let time = task.due_time().map(|t| format!(" {t}")).unwrap_or_default();
                    notes.push(format!("{}{time}", short_date(day, &today)));
                }
                if task.priority > 1 {
                    notes.push(format!("P{}", 5 - task.priority));
                }
                notes.extend(task.labels.iter().map(|l| format!("@{l}")));
                Line {
                    depth: row.depth,
                    done: false,
                    text: crate::markdown::plain(&task.content),
                    note: notes.join(" · "),
                }
            })
            .collect();
        if !lines.is_empty() {
            groups.push(SheetGroup { title: group.title, lines });
        }
    }
    Sheet { title, groups }
}
