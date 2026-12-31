//! Navigation: views, favorites, filters, projects and labels. Tasks can be dropped on most rows.

use chrono::{Datelike, Local};
use nsh_base::title_bar;
use nsh_core::prelude::*;

use crate::api::Project;
use crate::lists::{self, Place};
use crate::state::{ActiveView, AppState, inbox_project_id, today_ymd};
use crate::ui::kit::{self, body, icon_button, row, small};
use crate::ui::{BAR, icons, palette, profile};

pub fn sidebar(state: AppState) -> impl IntoElement {
    view()
        .test_id("sidebar")
        .w(px(280.0))
        .flex_shrink_0()
        .h_full()
        .flex_col()
        .bg(palette::SIDEBAR_BG)
        .child(header(state))
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .px_3()
                    .pt_2()
                    .pb_4()
                    .child(add_task_row(state))
                    .child(core_views(state))
                    .child(favorites(state))
                    .child(projects(state)),
            ),
        )
        .child(profile::footer(state))
}

fn header(state: AppState) -> impl IntoElement {
    title_bar().h(px(BAR)).child(
        row()
            .flex_1()
            .justify_between()
            .pl_2()
            .pr_3()
            .child(navigation(state, "sidebar-collapse", "Hide sidebar"))
            .child(search_button(state)),
    )
}

/// The sidebar's switch, and back and forward: here, or above the list while the sidebar is hidden.
pub fn navigation(state: AppState, id: &str, label: &'static str) -> impl IntoElement {
    let step = move |id: &str, label: &'static str, by: isize, icon: AnyElement| {
        let can = computed(move || {
            let (views, at) = state.history.get();
            at.checked_add_signed(by).is_some_and(|to| to < views.len())
        });
        icon_button(id, label, icon, move || state.travel(by))
            .opacity(move || if can.get() { 1.0_f32 } else { 0.35_f32 })
    };
    let tint = palette::TEXT_SECONDARY;
    row()
        .gap(px(4.0))
        .child(icon_button(id, label, icons::panel_left(18.0, tint), move || state.toggle_sidebar()))
        .child(step("nav-back", "Back", -1, icons::chevron_left(18.0, tint).into_element()))
        .child(step("nav-forward", "Forward", 1, icons::chevron_right(18.0, tint).into_element()))
}

pub fn search_button(state: AppState) -> impl IntoElement {
    icon_button("cmd-palette-btn", "Search", icons::search(18.0, palette::TEXT_SECONDARY), move || {
        state.open_command_palette();
    })
}

fn plain_row(id: &str, on_press: impl Fn() + 'static) -> View {
    row()
        .test_id(id)
        .h(px(34.0))
        .mb_2()
        .px_2()
        .gap(px(9.0))
        .rounded(px(7.0))
        .cursor_pointer()
        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
        .on_press(on_press)
}

fn add_task_row(state: AppState) -> impl IntoElement {
    plain_row("add-task-btn", move || state.open_quick_add_modal())
        .child(
            view()
                .size(px(18.0))
                .rounded_full()
                .bg(palette::brand())
                .items_center()
                .justify_center()
                .child(icons::plus(13.0, palette::ON_BRAND)),
        )
        .child(
            body("Add task")
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::accent_ink()),
        )
}

/// A view in the sidebar, lit while it is open.
fn nav(
    state: AppState,
    id: String,
    target: ActiveView,
    label: String,
    depth: usize,
    icon: impl IntoElement,
    place: Place,
) -> View {
    let (is_open, counted, open) = (target.clone(), target.clone(), target);
    let is_open = computed(move || state.active_view.get() == is_open);
    let count = computed(move || {
        if state.prefs.with(|p| p.hide_counts) {
            return 0;
        }
        if counted.is_task_list() { state.count(&counted) } else { 0 }
    });
    let hovered = signal(false);
    let el = row()
        .test_id(&id)
        .label(label.clone())
        .h(px(34.0))
        .pl(px(8.0 + depth as f32 * 16.0))
        .pr_2()
        .gap(px(9.0))
        .rounded(px(7.0))
        .border_1()
        .cursor_pointer()
        // The open view keeps its color under the pointer.
        .bg(move || {
            if is_open.get() {
                palette::accent_tint()
            } else if hovered.get() {
                palette::SIDEBAR_HOVER
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_press(move || state.set_view(open.clone()))
        .child(icon)
        .child(
            body(label)
                .text_size(px(14.0))
                .flex_1()
                .number_of_lines(1)
                .truncate()
                .text_color(move || {
                    if is_open.get() { palette::accent_ink() } else { palette::TEXT }
                }),
        )
        .child(when(move || count.get() > 0, move || small(move || count.get().to_string())));
    if place == Place::Nowhere {
        return el.border_color(AdaptiveColor::TRANSPARENT);
    }
    kit::drop_target(state, id, el, move |ids, _| state.drop_on_place(&ids, &place))
}

fn core_views(state: AppState) -> impl IntoElement {
    let tint = move |view: ActiveView| {
        move || {
            if state.active_view.get() == view { palette::accent_ink() } else { palette::TEXT_SECONDARY }
        }
    };
    let today_tint = computed(tint(ActiveView::Today));
    let core = move |id: &str, view, label: &str, icon: AnyElement, place| {
        nav(state, id.to_owned(), view, label.to_owned(), 0, icon, place)
    };
    view()
        .gap(px(1.0))
        // Its drop target needs the inbox's id, which arrives with the first sync.
        .child(each(
            move || vec![inbox_project_id(&state.projects.get()).unwrap_or_default().to_owned()],
            |id| id.clone(),
            move |id, _| {
                let place = Place::Section { project_id: id.get_untracked(), section_id: None };
                let icon = icons::inbox(18.0, tint(ActiveView::Inbox)).into_element();
                core("nav-inbox", ActiveView::Inbox, "Inbox", icon, place)
            },
        ))
        .child(core(
            "nav-today",
            ActiveView::Today,
            "Today",
            icons::today_calendar(Local::now().day(), 19.0, move || today_tint.get()).into_element(),
            Place::Day(today_ymd()),
        ))
        .child(when(move || !state.prefs.with(|p| p.hide_upcoming), move || {
            let icon = icons::calendar_days(18.0, tint(ActiveView::Upcoming)).into_element();
            core("nav-upcoming", ActiveView::Upcoming, "Upcoming", icon, Place::Nowhere)
        }))
        .child(when(move || !state.prefs.with(|p| p.hide_filters), move || {
            let icon = icons::grid(18.0, tint(ActiveView::FiltersLabels)).into_element();
            core("nav-filters", ActiveView::FiltersLabels, "Filters & Labels", icon, Place::Nowhere)
        }))
        .child(when(move || !state.prefs.with(|p| p.hide_reporting), move || {
            let icon = icons::activity(18.0, tint(ActiveView::Completed)).into_element();
            core("nav-completed", ActiveView::Completed, "Reporting", icon, Place::Nowhere)
        }))
}

fn section_header(
    label: &'static str,
    expanded: Signal<bool>,
    add: Option<(&'static str, &'static str, Box<dyn Fn()>)>,
) -> impl IntoElement {
    let el = row()
        .mt_4()
        .h(px(28.0))
        .px_2()
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(palette::SIDEBAR_HOVER))
        .on_press(move || {
            AppState::animate_ui();
            expanded.update(|v| *v = !*v);
        })
        .child(
            body(label)
                .flex_1()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::TEXT_SECONDARY),
        );
    let el = match add {
        Some((id, label, on_press)) => {
            el.child(icon_button(id, label, icons::plus(13.0, palette::TEXT_SECONDARY), on_press))
        }
        None => el,
    };
    el.child(
        when(move || expanded.get(), || icons::chevron_down(14.0, palette::TEXT_MUTED))
            .otherwise(|| icons::chevron_right(14.0, palette::TEXT_MUTED)),
    )
}

fn project_menu(state: AppState, project: &Project) -> Vec<AnyElement> {
    let (edit, delete) = (project.clone(), project.clone());
    let (parent, favorite) = (project.id.clone(), project.id.clone());
    vec![
        kit::item("Edit project…", move || state.open_edit_project(edit.clone())).into_element(),
        kit::item("Add sub-project…", move || state.open_create_project(Some(parent.clone())))
            .into_element(),
        kit::item(
            if project.is_favorite { "Remove from favorites" } else { "Add to favorites" },
            move || state.toggle_project_favorite(favorite.clone()),
        )
        .into_element(),
        kit::separator().into_element(),
        kit::danger_item("Delete project…", move || state.confirm_delete_project(delete.clone()))
            .into_element(),
    ]
}

fn project_row(state: AppState, prefix: &str, project: Project, depth: usize, has_children: bool) -> impl IntoElement {
    let id = project.id.clone();
    let place = Place::Section { project_id: id.clone(), section_id: None };
    let fold = id.clone();
    let folded = id.clone();
    let icon = icons::hash(17.0, kit::swatch(project.color.as_deref()));
    let target = ActiveView::Project(id.clone());
    let mut el = nav(state, format!("{prefix}-{id}"), target, project.name.clone(), depth, icon, place);
    if has_children {
        let chevron = when(
            move || state.collapsed.get().contains(&folded),
            || icons::chevron_right(12.0, palette::TEXT_MUTED),
        )
        .otherwise(|| icons::chevron_down(12.0, palette::TEXT_MUTED));
        el = el.child(
            icon_button(&format!("fold-{id}"), "Show or hide sub-projects", chevron, move || {
                state.toggle_collapsed(&fold);
            })
            .size(px(20.0)),
        );
    }
    kit::with_menu(el, move || project_menu(state, &project))
}

fn favorites(state: AppState) -> impl IntoElement {
    let projects = computed(move || {
        let mut list = state.projects.get();
        list.retain(|p| p.is_favorite && !p.is_inbox_project);
        list
    });
    let filters = computed(move || {
        let mut list = state.filters.get();
        list.retain(|f| f.is_favorite);
        list
    });
    let labels = computed(move || {
        let mut list = state.labels.get();
        list.retain(|l| l.is_favorite);
        list
    });
    when(
        move || !projects.get().is_empty() || !filters.get().is_empty() || !labels.get().is_empty(),
        move || {
            view()
                .child(section_header("Favorites", state.favorites_expanded, None))
                .child(when(move || state.favorites_expanded.get(), move || {
                    view()
                        .gap(px(1.0))
                        .child(each(
                            move || projects.get(),
                            |p| (p.id.clone(), p.name.clone(), p.color.clone()),
                            move |p, _| project_row(state, "fav", p.get_untracked(), 0, false),
                        ))
                        .child(each(
                            move || filters.get(),
                            |f| (f.id.clone(), f.name.clone(), f.color.clone()),
                            move |f, _| {
                                let f = f.get_untracked();
                                nav(
                                    state,
                                    format!("fav-filter-{}", f.id),
                                    ActiveView::Filter(f.id),
                                    f.name,
                                    0,
                                    icons::sliders_horizontal(17.0, kit::swatch(f.color.as_deref())),
                                    Place::Nowhere,
                                )
                            },
                        ))
                        .child(each(
                            move || labels.get(),
                            |l| (l.name.clone(), l.color.clone()),
                            move |l, _| label_row(state, "fav-label", l.get_untracked().name),
                        ))
                }))
        },
    )
}

fn projects(state: AppState) -> impl IntoElement {
    let add: Box<dyn Fn()> = Box::new(move || state.open_create_project(None));
    view()
        .child(section_header(
            "My Projects",
            state.projects_expanded,
            Some(("create-project-btn", "Add project", add)),
        ))
        .child(when(move || state.projects_expanded.get(), move || {
            view().gap(px(1.0)).child(each(
                move || lists::project_tree(&state.projects.get(), &state.collapsed.get()),
                |(p, depth, parent)| {
                    (p.id.clone(), p.name.clone(), p.color.clone(), p.is_favorite, *depth, *parent)
                },
                move |entry, _| {
                    let (project, depth, has_children) = entry.get_untracked();
                    project_row(state, "project", project, depth, has_children)
                },
            ))
        }))
}

/// A label with its menu, among the favorites and on the Filters & Labels page.
pub fn label_row(state: AppState, prefix: &str, name: String) -> impl IntoElement {
    let find = {
        let name = name.clone();
        move |labels: Vec<crate::api::Label>| labels.into_iter().find(|l| l.name == name)
    };
    let color = find(state.labels.get_untracked()).and_then(|l| l.color);
    let el = nav(
        state,
        format!("{prefix}-{name}"),
        ActiveView::Label(name.clone()),
        name.clone(),
        0,
        icons::tag(16.0, kit::swatch(color.as_deref())),
        Place::Label(name.clone()),
    );
    kit::with_menu(el, move || {
        let (edit, delete, favorite) = (name.clone(), name.clone(), name.clone());
        let is_favorite = find(state.labels.get_untracked()).is_some_and(|l| l.is_favorite);
        vec![
            kit::item("Edit label…", move || state.edit_label(&edit)).into_element(),
            kit::item(
                if is_favorite { "Remove from favorites" } else { "Add to favorites" },
                move || state.toggle_label_favorite(&favorite),
            )
            .into_element(),
            kit::danger_item("Delete label…", move || state.delete_label(delete.clone())).into_element(),
        ]
    })
}
