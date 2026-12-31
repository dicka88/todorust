//! Floating command palette / Quick Find (`Cmd+K`).

use chrono::{Datelike, Local};
use nsh_base::input;
use nsh_core::prelude::*;

use crate::api::project_color_hex;
use crate::lists::{find_filter, label_names, query_error};
use crate::state::{ActiveView, AppState};
use crate::ui::{icons, kit, palette};

#[derive(Clone, PartialEq, Eq)]
enum PaletteAction {
    View(ActiveView),
    OpenTask(String),
    AddTask,
    ToggleLayout,
    ToggleSidebar,
    CycleTheme,
    SyncNow,
    RescheduleOverdue,
    NewProject,
    Shortcuts,
    ToggleP1Filter,
    Settings,
    Performance,
    Print,
    About,
}

#[derive(Clone, PartialEq, Eq)]
struct PaletteItem {
    id: String,
    title: String,
    subtitle: String,
    kind: PaletteKind,
    action: PaletteAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaletteKind {
    ActionAdd,
    ActionLayout,
    ActionSidebar,
    ActionTheme,
    ActionSync,
    ActionReschedule,
    ActionNewProject,
    ActionShortcuts,
    ActionP1Filter,
    ActionSettings,
    ActionPerformance,
    ActionPrint,
    ActionAbout,
    ViewInbox,
    ViewToday,
    ViewUpcoming,
    ViewFilters,
    /// With its color.
    Filter(u32),
    ViewCompleted,
    Project(u32),
    Label,
    Task,
}

fn build_palette_items(state: AppState, raw_query: &str) -> Vec<PaletteItem> {
    let q = raw_query.trim().to_lowercase();
    let matches = |title: &str, sub: &str| {
        q.is_empty()
            || title.to_lowercase().contains(&q)
            || sub.to_lowercase().contains(&q)
    };

    let mut out = Vec::new();

    // Quick actions
    let actions = [
        ("act-add", "Add task", "Open Quick Add modal · Q", PaletteKind::ActionAdd, PaletteAction::AddTask),
        ("act-layout", "Switch between list, board and calendar", "Switch layout · ⇧V", PaletteKind::ActionLayout, PaletteAction::ToggleLayout),
        ("act-sidebar", "Toggle sidebar", "Collapse or expand · M", PaletteKind::ActionSidebar, PaletteAction::ToggleSidebar),
        ("act-theme", "Cycle theme (Auto / Light / Dark)", "Shortcut · ⌘⇧L", PaletteKind::ActionTheme, PaletteAction::CycleTheme),
        ("act-sync", "Sync now", "Fetch the latest tasks · ⌘R", PaletteKind::ActionSync, PaletteAction::SyncNow),
        ("act-resched", "Move all overdue tasks to today", "In every project", PaletteKind::ActionReschedule, PaletteAction::RescheduleOverdue),
        ("act-proj", "Create new project", "Add a project to sidebar", PaletteKind::ActionNewProject, PaletteAction::NewProject),
        ("act-p1filter", "Toggle P1-only filter", "Show only highest-priority tasks", PaletteKind::ActionP1Filter, PaletteAction::ToggleP1Filter),
        ("act-settings", "Settings", "Account, theme and daily goal · O S", PaletteKind::ActionSettings, PaletteAction::Settings),
        ("act-performance", "Performance", "CPU and memory this app uses · ⌥⌘P", PaletteKind::ActionPerformance, PaletteAction::Performance),
        ("act-print", "Print", "Print this view · ⌘P", PaletteKind::ActionPrint, PaletteAction::Print),
        ("act-shortcuts", "Keyboard shortcuts", "Open cheat sheet · ?", PaletteKind::ActionShortcuts, PaletteAction::Shortcuts),
        ("act-about", "About Todorust", concat!("Version ", env!("CARGO_PKG_VERSION")), PaletteKind::ActionAbout, PaletteAction::About),
    ];
    for (id, title, sub, kind, action) in actions {
        if matches(title, sub) {
            out.push(PaletteItem {
                id: id.to_owned(),
                title: title.to_owned(),
                subtitle: sub.to_owned(),
                kind,
                action,
            });
        }
    }

    // Core views
    let views = [
        ("v-inbox", "Inbox", "Go to view", PaletteKind::ViewInbox, ActiveView::Inbox),
        ("v-today", "Today", "Go to view", PaletteKind::ViewToday, ActiveView::Today),
        ("v-upcoming", "Upcoming", "Go to view", PaletteKind::ViewUpcoming, ActiveView::Upcoming),
        ("v-filters", "Filters & Labels", "Go to view", PaletteKind::ViewFilters, ActiveView::FiltersLabels),
        ("v-done", "Reporting", "What you completed, and the daily goal", PaletteKind::ViewCompleted, ActiveView::Completed),
    ];
    for (id, title, sub, kind, view) in views {
        if matches(title, sub) {
            out.push(PaletteItem {
                id: id.to_owned(),
                title: title.to_owned(),
                subtitle: sub.to_owned(),
                kind,
                action: PaletteAction::View(view),
            });
        }
    }

    // Projects
    for proj in state.projects.get() {
        if proj.is_inbox_project {
            continue;
        }
        if matches(&proj.name, "project") {
            out.push(PaletteItem {
                id: format!("p-{}", proj.id),
                title: proj.name.clone(),
                subtitle: "Project".to_owned(),
                kind: PaletteKind::Project(project_color_hex(proj.color.as_deref())),
                action: PaletteAction::View(ActiveView::Project(proj.id)),
            });
        }
    }

    // Labels
    for lbl in label_names(&state.labels.get(), &state.tasks.get()) {
        if matches(&lbl, "label") {
            out.push(PaletteItem {
                id: format!("l-{lbl}"),
                title: format!("@{lbl}"),
                subtitle: "Label".to_owned(),
                kind: PaletteKind::Label,
                action: PaletteAction::View(ActiveView::Label(lbl)),
            });
        }
    }

    // Filters, saved and built in
    let mut filters = state.filters.get();
    filters.extend(["p1", "undated"].iter().filter_map(|id| find_filter(&[], id)));
    for filter in filters {
        if matches(&filter.name, &filter.query) {
            out.push(PaletteItem {
                id: format!("f-{}", filter.id),
                title: filter.name,
                subtitle: format!("Filter · {}", filter.query),
                kind: PaletteKind::Filter(project_color_hex(filter.color.as_deref())),
                action: PaletteAction::View(ActiveView::Filter(filter.id)),
            });
        }
    }

    // What is typed may itself be a query: "today & p1"
    let typed = ActiveView::Query(raw_query.trim().to_owned());
    if !q.is_empty() && state.with_data(|data| query_error(data, &typed)).is_none() {
        out.insert(
            0,
            PaletteItem {
                id: "query".to_owned(),
                title: raw_query.trim().to_owned(),
                subtitle: "Show the tasks this query matches".to_owned(),
                kind: PaletteKind::Filter(project_color_hex(None)),
                action: PaletteAction::View(typed),
            },
        );
    }

    // Matching tasks (up to 8 when searching, or top 4 otherwise)
    let max_tasks = if q.is_empty() { 4 } else { 10 };
    let mut added_tasks = 0;
    for task in state.tasks.get() {
        if task.is_deleted || task.is_completed || task.checked {
            continue;
        }
        if matches(&task.content, &task.description) {
            out.push(PaletteItem {
                id: format!("t-{}", task.id),
                title: task.content,
                subtitle: "Task · open details".to_owned(),
                kind: PaletteKind::Task,
                action: PaletteAction::OpenTask(task.id),
            });
            added_tasks += 1;
            if added_tasks >= max_tasks {
                break;
            }
        }
    }

    out.truncate(18);
    out
}

fn run_action(state: AppState, action: PaletteAction) {
    state.close_command_palette();
    match action {
        PaletteAction::View(v) => state.set_view(v),
        PaletteAction::OpenTask(tid) => {
            if let Some(t) = state
                .tasks
                .get_untracked()
                .into_iter()
                .find(|x| x.id == tid)
            {
                state.open_inspector(t);
            }
        }
        PaletteAction::AddTask => state.open_quick_add_modal(),
        PaletteAction::ToggleLayout => state.toggle_layout(),
        PaletteAction::ToggleSidebar => state.toggle_sidebar(),
        PaletteAction::CycleTheme => state.cycle_appearance(),
        PaletteAction::SyncNow => state.sync_now(),
        PaletteAction::RescheduleOverdue => state.reschedule_all_overdue(),
        PaletteAction::NewProject => state.open_create_project(None),
        PaletteAction::ToggleP1Filter => state.set_options(|o| {
            o.only_priority = o.only_priority.is_none().then_some(4);
        }),
        PaletteAction::Shortcuts => state.open_shortcuts(),
        PaletteAction::Settings => state.open_settings(crate::state::SettingsPage::Account),
        PaletteAction::Performance => state.performance_open.set(true),
        PaletteAction::Print => crate::ui::profile::print(state),
        PaletteAction::About => state.open_about(),
    }
}

pub fn command_palette_modal(state: AppState) -> impl IntoElement {
    let items = computed(move || build_palette_items(state, &state.command_query.get()));
    let at = kit::chosen_row(state.command_query, move || items.with_untracked(Vec::len));

    view()
        .absolute()
        .inset(px(0.0))
        .z_index(120)
        .items_center()
        .justify_start()
        .px(px(16.0))
        .pt(px(72.0))
        .bg(AdaptiveColor::new(rgba(0x00000048), rgba(0x00000078)))
        .on_press(move || state.close_command_palette())
        .child(
            view()
                .test_id("command-palette")
                .w_full()
                .max_w(px(560.0))
                .rounded(px(12.0))
                .bg(palette::SURFACE)
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .shadow_2xl()
                .overflow_hidden()
                .flex_col()
                .on_press(|| {})
                // Search header
                .child(
                    view()
                        .h(px(48.0))
                        .px_4()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .border_b_1()
                        .border_b_color(palette::BORDER)
                        .child(icons::search(16.0, palette::TEXT_MUTED))
                        .child(
                            input()
                                .test_id("command-palette-input")
                                .element_ref(&state.command_input_ref)
                                .flex_1()
                                .value(move || state.command_query.get())
                                .placeholder("Jump to view, project, task, or action...")
                                .placeholder_color(color(palette::TEXT_MUTED))
                                .text_size(px(14.0))
                                .text_color(palette::TEXT)
                                .auto_focus(true)
                                .auto_correct(false)
                                .on_change(move |v: &str| {
                                    state.command_query.set(v.to_owned());
                                })
                                .on_submit(move |_: &str| {
                                    let list = build_palette_items(
                                        state,
                                        &state.command_query.get_untracked(),
                                    );
                                    if let Some(chosen) = list.into_iter().nth(at.get_untracked()) {
                                        run_action(state, chosen.action);
                                    }
                                }),
                        )
                        .child(
                            view()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(palette::CHIP_BG)
                                .cursor_pointer()
                                .on_press(move || state.close_command_palette())
                                .child(
                                    text("ESC")
                                        .text_size(px(10.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(palette::TEXT_MUTED),
                                ),
                        ),
                )
                // Results list (explicit height prevents flex collapse in Taffy)
                .child(
                    scroll().h(px(368.0)).child(
                        view()
                            .flex_col()
                            .p_2()
                            .pb_3()
                            .gap(px(2.0))
                            .child(each(
                                move || items.get(),
                                |it| it.id.clone(),
                                move |item_sig, idx_sig| {
                                    let snap = item_sig.get_untracked();
                                    let action = snap.action.clone();
                                    let day = Local::now().day();
                                    let is_chosen = computed(move || idx_sig.get() == at.get());
                                    let line = element_ref();
                                    kit::follow(&line, is_chosen);
                                    view()
                                        .element_ref(&line)
                                        .h(px(33.0))
                                        .px_3()
                                        .rounded(px(7.0))
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .cursor_pointer()
                                        .transition_colors()
                                        .duration(100.0)
                                        .bg(move || {
                                            if is_chosen.get() {
                                                palette::SIDEBAR_HOVER
                                            } else {
                                                AdaptiveColor::TRANSPARENT
                                            }
                                        })
                                        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
                                        .on_press(move || run_action(state, action.clone()))
                                        .child(
                                            view()
                                                .flex_1()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .overflow_hidden()
                                                .child(match snap.kind {
                                                    PaletteKind::ActionAdd => icons::plus(
                                                        14.0,
                                                        palette::brand(),
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ActionLayout => icons::columns_3(
                                                        14.0,
                                                        palette::TEXT_SECONDARY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ActionSidebar => {
                                                        icons::panel_left(
                                                            14.0,
                                                            palette::TEXT_SECONDARY,
                                                        )
                                                        .into_element()
                                                    }
                                                    PaletteKind::ActionTheme => icons::sun(
                                                        14.0,
                                                        palette::DATE_TOMORROW,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ActionSync => icons::refresh_cw(
                                                        14.0,
                                                        palette::TEXT_SECONDARY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ActionReschedule => {
                                                        icons::calendar(
                                                            14.0,
                                                            palette::DATE_OVERDUE,
                                                        )
                                                        .into_element()
                                                    }
                                                    PaletteKind::ActionNewProject => icons::folder(
                                                        14.0,
                                                        palette::TEXT_SECONDARY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ActionP1Filter => {
                                                        icons::flag_filled_hex(14.0, 0xd1453b)
                                                            .into_element()
                                                    }
                                                    PaletteKind::ActionShortcuts => {
                                                        icons::keyboard(
                                                            14.0,
                                                            palette::TEXT_SECONDARY,
                                                        )
                                                        .into_element()
                                                    }
                                                    PaletteKind::ActionPerformance => {
                                                        icons::gauge(14.0, palette::TEXT_SECONDARY).into_element()
                                                    }
                                                    PaletteKind::ActionSettings => {
                                                        icons::settings(14.0, palette::TEXT_SECONDARY).into_element()
                                                    }
                                                    PaletteKind::ActionPrint => {
                                                        icons::printer(14.0, palette::TEXT_SECONDARY).into_element()
                                                    }
                                                    PaletteKind::ActionAbout => icons::info(
                                                        14.0,
                                                        palette::TEXT_SECONDARY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ViewInbox => icons::inbox(
                                                        14.0,
                                                        palette::TEXT_SECONDARY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::ViewToday => {
                                                        icons::today_calendar(
                                                            day,
                                                            15.0,
                                                            palette::DATE_TODAY,
                                                        )
                                                        .into_element()
                                                    }
                                                    PaletteKind::ViewUpcoming => {
                                                        icons::calendar_days(
                                                            14.0,
                                                            palette::DATE_UPCOMING,
                                                        )
                                                        .into_element()
                                                    }
                                                    PaletteKind::ViewFilters => {
                                                        icons::grid(14.0, palette::TEXT_SECONDARY)
                                                            .into_element()
                                                    }
                                                    PaletteKind::Filter(hex) => {
                                                        icons::sliders_horizontal(
                                                            14.0,
                                                            AdaptiveColor::from(rgb(hex)),
                                                        )
                                                        .into_element()
                                                    }
                                                    PaletteKind::ViewCompleted => icons::activity(
                                                        14.0,
                                                        palette::DATE_TODAY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::Project(hex) => icons::hash(
                                                        14.0,
                                                        AdaptiveColor::from(rgb(hex)),
                                                    )
                                                    .into_element(),
                                                    PaletteKind::Label => icons::tag(
                                                        13.0,
                                                        palette::TEXT_SECONDARY,
                                                    )
                                                    .into_element(),
                                                    PaletteKind::Task => icons::check_circle_2(
                                                        14.0,
                                                        palette::TEXT_MUTED,
                                                    )
                                                    .into_element(),
                                                })
                                                .child(
                                                    text(snap.title)
                                                        .text_size(px(13.0))
                                                        .number_of_lines(1)
                                                        .truncate()
                                                        .text_color(palette::TEXT),
                                                ),
                                        )
                                        .child(
                                            text(snap.subtitle)
                                                .text_size(px(11.0))
                                                .flex_shrink_0()
                                                .text_color(palette::TEXT_MUTED),
                                        )
                                },
                            ))
                            .child(when(
                                move || items.get().is_empty(),
                                || {
                                    view().py_6().items_center().justify_center().child(
                                        text("No matching commands, projects, or tasks.")
                                            .text_size(px(12.5))
                                            .text_color(palette::TEXT_MUTED),
                                    )
                                },
                            )),
                    ),
                ),
        )
}
