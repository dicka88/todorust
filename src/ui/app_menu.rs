//! The menu bar of the Mac. Its commands do what the same keys do in the window.

use nsh_core::desktop::MenuRole;
use nsh_core::element::desktop::{MenuItem, set_application_menu};
use nsh_core::prelude::*;

use crate::lists::Layout;
use crate::state::{ActiveView, AppState, AppearanceMode, DateTarget, Picker, SettingsPage};
use crate::ui::{dialog_open, profile};

const PERFORMANCE: &str = "Performance";
/// The measurements the Performance menu lists.
const MEASURED: usize = 4;

pub fn install(state: AppState) {
    effect(move || set_application_menu(menus(state)));
    // The numbers change in place: a menu set anew would close under the pointer.
    let lines = computed(move || measured(state));
    effect(move || retitle(&lines.get()));
}

fn measured(state: AppState) -> Vec<String> {
    let mut lines = state.usage_lines();
    lines.truncate(MEASURED);
    let mut lines: Vec<String> = lines.into_iter().map(|(name, value)| format!("{name}: {value}")).collect();
    // Always as many, for `retitle` to find.
    lines.resize_with(MEASURED, || "Measuring…".to_owned());
    lines
}

fn menus(state: AppState) -> Vec<MenuItem> {
    let signed_in = state.token.get().is_some();
    // For the main screen: with a dialog up they would act on what is behind it.
    let item = move |label: &str, run: fn(AppState)| {
        MenuItem::new(label).disabled(!signed_in).on_select(move || {
            if !dialog_open(state) {
                run(state);
            }
        })
    };
    let role = MenuItem::role;
    let view = state.active_view.get();
    let go = move |label: &str, to: ActiveView, key: &str| {
        let here = view == to;
        MenuItem::new(label).disabled(!signed_in).checked(here).shortcut(key).on_select(move || {
            if !dialog_open(state) {
                state.set_view(to.clone());
            }
        })
    };
    let lists_tasks = state.active_view.get().is_task_list();
    let layout = state.options().layout;
    let layout = move |label: &str, to: Layout| {
        MenuItem::new(label).disabled(!signed_in || !lists_tasks).checked(lists_tasks && layout == to).on_select(
            move || {
                if !dialog_open(state) {
                    state.set_options(|o| o.layout = to);
                }
            },
        )
    };
    let mode = state.appearance_mode.get();
    let look = move |label: &str, to: AppearanceMode| {
        MenuItem::new(label).checked(mode == to).on_select(move || state.set_appearance(to))
    };
    fn with_targets(state: AppState, run: impl FnOnce(Vec<String>)) {
        let ids = state.targets();
        if !ids.is_empty() {
            run(ids);
        }
    }
    let sidebar = if state.sidebar_beside() || state.sidebar_covers() { "Hide Sidebar" } else { "Show Sidebar" };
    let mut performance: Vec<MenuItem> =
        untracked(|| measured(state)).into_iter().map(|line| MenuItem::new(line).disabled(true)).collect();
    performance.extend([
        MenuItem::separator(),
        MenuItem::new("Show Performance…")
            .shortcut("mod+alt+p")
            .on_select(move || state.performance_open.set(true)),
        MenuItem::new("Copy Report").on_select(move || _ = set_clipboard_text(state.usage_report())),
    ]);

    vec![
        MenuItem::submenu(
            "Todorust",
            [
                MenuItem::new("About Todorust").on_select(move || state.open_about()),
                MenuItem::separator(),
                item("Settings…", |s| s.open_settings(SettingsPage::Account)).shortcut("mod+,"),
                item("Sync Now", AppState::sync_now).shortcut("mod+r"),
                MenuItem::separator(),
                role(MenuRole::Hide),
                role(MenuRole::HideOthers),
                role(MenuRole::ShowAll),
                MenuItem::separator(),
                item("Log Out…", AppState::confirm_disconnect),
                role(MenuRole::Quit),
            ],
        ),
        MenuItem::submenu(
            "File",
            [
                item("New Task…", AppState::open_quick_add_modal).shortcut("mod+n"),
                item("New Project…", |s| s.open_create_project(None)).shortcut("mod+shift+n"),
                MenuItem::separator(),
                item("Print…", profile::print).shortcut("mod+p"),
                MenuItem::separator(),
                role(MenuRole::Close),
            ],
        ),
        MenuItem::submenu(
            "Edit",
            [
                role(MenuRole::Undo),
                role(MenuRole::Redo),
                MenuItem::separator(),
                role(MenuRole::Cut),
                role(MenuRole::Copy),
                role(MenuRole::Paste),
                role(MenuRole::SelectAll),
                MenuItem::separator(),
                item("Find in This View", AppState::open_find).shortcut("mod+f"),
                item("Search Everything…", AppState::open_command_palette).shortcut("mod+k"),
            ],
        ),
        MenuItem::submenu(
            "View",
            [
                go("Inbox", ActiveView::Inbox, "mod+1"),
                go("Today", ActiveView::Today, "mod+2"),
                go("Upcoming", ActiveView::Upcoming, "mod+3"),
                go("Filters & Labels", ActiveView::FiltersLabels, "mod+4"),
                go("Reporting", ActiveView::Completed, "mod+5"),
                MenuItem::separator(),
                item("Back", |s| s.travel(-1)).shortcut("mod+["),
                item("Forward", |s| s.travel(1)).shortcut("mod+]"),
                MenuItem::separator(),
                layout("As List", Layout::List),
                layout("As Board", Layout::Board),
                layout("As Calendar", Layout::Calendar),
                MenuItem::separator(),
                item(sidebar, AppState::toggle_sidebar).shortcut("mod+alt+s"),
                MenuItem::submenu(
                    "Appearance",
                    [
                        look("Light", AppearanceMode::Light),
                        look("Dark", AppearanceMode::Dark),
                        look("Same as macOS", AppearanceMode::System),
                    ],
                ),
                MenuItem::separator(),
                role(MenuRole::ToggleFullScreen),
            ],
        ),
        MenuItem::submenu(
            "Task",
            [
                item("Complete", |s| s.keep_place(|s| s.complete_tasks(&s.targets()))),
                item("Schedule…", |s| with_targets(s, |ids| s.pick_date(DateTarget::Tasks(ids)))),
                item("Priority…", |s| with_targets(s, |ids| s.picker.set(Some(Picker::Priority(ids))))),
                item("Labels…", |s| with_targets(s, |ids| s.picker.set(Some(Picker::Label(ids))))),
                item("Move to…", |s| with_targets(s, |ids| s.picker.set(Some(Picker::Move(ids))))),
                MenuItem::separator(),
                item("Delete", |s| s.keep_place(|s| s.delete_tasks(&s.targets()))),
            ],
        ),
        MenuItem::submenu(PERFORMANCE, performance),
        MenuItem::submenu("Window", [role(MenuRole::Minimize), role(MenuRole::Zoom)]),
        MenuItem::submenu(
            "Help",
            [MenuItem::new("Keyboard Shortcuts").on_select(move || state.open_shortcuts())],
        ),
    ]
}

/// Writes the measurements over those the Performance menu shows.
#[cfg(target_os = "macos")]
fn retitle(lines: &[String]) {
    let lines = lines.to_vec();
    // The menu bar belongs to the main thread; this is the thread of the interface.
    dispatch2::DispatchQueue::main().exec_async(move || retitle_now(&lines));
}

#[cfg(target_os = "macos")]
fn retitle_now(lines: &[String]) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;
    let Some(main) = objc2::MainThreadMarker::new() else { return };
    let Some(bar) = NSApplication::sharedApplication(main).mainMenu() else { return };
    let menus = (0..bar.numberOfItems()).filter_map(|i| bar.itemAtIndex(i)?.submenu());
    for menu in menus.filter(|m| m.title().to_string() == PERFORMANCE) {
        for (line, i) in lines.iter().zip(0..) {
            if let Some(item) = menu.itemAtIndex(i) {
                item.setTitle(&NSString::from_str(line));
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn retitle(_: &[String]) {}
