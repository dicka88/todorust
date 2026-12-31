mod about_modal;
mod app_menu;
mod auth_screen;
mod command_palette;
mod dialogs;
pub mod icons;
mod inspector;
mod kit;
mod main_pane;
mod month;
mod pages;
mod performance;
mod picker;
mod profile;
pub mod palette;
mod project_modal;
mod quick_add;
mod settings;
mod shortcuts_modal;
mod sidebar;
mod task_menu;

use nsh_base::title_bar;
use nsh_core::element::{KeyOptions, on_key_with};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::lists::SortBy;
use crate::state::{ActiveView, AppState, DateTarget, Picker, SettingsPage};
pub use main_pane::{drag_chip, priority_flag};

/// The height of the bar at the top of the window.
pub const BAR: f32 = 44.0;

/// Top-level router between loading splash, auth screen, and main macOS shell.
pub fn root_view(state: AppState) -> impl IntoElement {
    keys(state);
    app_menu::install(state);

    // Drawn anew in other colors.
    let accent = computed(move || state.prefs.with(|p| p.accent));
    view().flex_1().child(each(move || vec![accent.get()], |a| *a, move |_, _| screen(state)))
}

fn screen(state: AppState) -> impl IntoElement {
    view()
        .flex_1()
        .relative()
        .bg(palette::BG)
        .text_color(palette::TEXT)
        .child(
            when(move || !state.auth_checked.get(), loading_view).otherwise(move || {
                when(
                    move || state.token.get().is_some(),
                    move || main_shell(state),
                )
                .otherwise(move || auth_screen::auth_screen(state))
            }),
        )
        .child(when(
            move || state.token.get().is_some() && state.selected_task_id.get().is_some(),
            move || inspector::inspector_dialog(state),
        ))
        .child(when(
            move || state.quick_add_modal_open.get(),
            move || quick_add::quick_add_modal(state),
        ))
        .child(when(
            move || state.create_project_open.get(),
            move || project_modal::create_project_modal(state),
        ))
        .child(when(
            move || state.command_palette_open.get(),
            move || command_palette::command_palette_modal(state),
        ))
        .child(when(
            move || state.about_open.get(),
            move || about_modal::about_modal(state),
        ))
        .child(when(
            move || state.settings_open.get(),
            move || settings::settings_dialog(state),
        ))
        .child(when(
            move || state.performance_open.get(),
            move || performance::performance_dialog(state),
        ))
        .child(when(
            move || state.shortcuts_open.get(),
            move || shortcuts_modal::shortcuts_modal(state),
        ))
        .child(when(
            move || state.editor.get().is_some(),
            move || dialogs::editor_dialog(state),
        ))
        .child(when(
            move || state.date_target.get().is_some(),
            move || dialogs::date_dialog(state),
        ))
        .child(when(
            move || state.picker.get().is_some(),
            move || picker::picker(state),
        ))
        .child(when(
            move || state.undo_toast.get().is_some(),
            move || main_pane::undo_toast(state),
        ))
}

fn loading_view() -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .bg(palette::SIDEBAR_BG)
        .child(title_bar().h(px(38.0)))
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(icons::logo(48.0))
                .child(
                    text("Todorust")
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette::TEXT),
                ),
        )
}

fn main_shell(state: AppState) -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .bg(palette::BG)
        .child(when(
            move || state.sidebar_beside(),
            move || sidebar::sidebar(state),
        ))
        .child(main_pane::main_pane(state))
        .child(when(move || state.sidebar_covers(), move || {
            view()
                .test_id("sidebar-over")
                .absolute()
                .inset(px(0.0))
                .z_index(92)
                .flex_row()
                .bg(palette::scrim())
                .on_press(move || state.sidebar_over.set(false))
                .child(view().h_full().shadow_2xl().on_press(|| {}).child(sidebar::sidebar(state)))
        }))
}

/// Whether a dialog is up, which plain-letter shortcuts must leave alone. The open task is not one:
/// the shortcuts for tasks are for it.
fn dialog_open(state: AppState) -> bool {
    state.quick_add_modal_open.get_untracked()
        || state.command_palette_open.get_untracked()
        || state.create_project_open.get_untracked()
        || state.about_open.get_untracked()
        || state.shortcuts_open.get_untracked()
        || state.settings_open.get_untracked()
        || state.performance_open.get_untracked()
        || state.editor.get_untracked().is_some()
        || state.date_target.get_untracked().is_some()
        || state.picker.get_untracked().is_some()
}

fn keys(state: AppState) {
    let task_open = move || state.selected_task_id.get_untracked().is_some();
    // On the main screen, signed in, with no dialog and no task open.
    let main = move |key: &str, run: fn(AppState)| {
        on_key(key, move |_| {
            if state.token.get_untracked().is_some() && !dialog_open(state) && !task_open() {
                run(state);
            }
        });
    };
    // The same for keys that also type or edit: while a task is being written below the list, they
    // are meant for its name, not for the task that is highlighted.
    let plain = move |key: &str, run: fn(AppState)| {
        on_key(key, move |_| {
            if state.token.get_untracked().is_none() || dialog_open(state) {
                return;
            }
            if state.inline_add_open.get_untracked() {
                state.quick_add_ref.focus();
            } else {
                run(state);
            }
        });
    };
    // Those that are about the list, which an open task covers.
    let list = move |key: &str, run: fn(AppState)| {
        on_key(key, move |_| {
            if state.token.get_untracked().is_none() || dialog_open(state) || task_open() {
                return;
            }
            if state.inline_add_open.get_untracked() {
                state.quick_add_ref.focus();
            } else {
                run(state);
            }
        });
    };
    let signed_in = move |key: &str, run: fn(AppState)| {
        on_key(key, move |_| {
            if state.token.get_untracked().is_some() {
                run(state);
            }
        });
    };

    // The keys are Todoist's own (help article "Use keyboard shortcuts in Todoist"), but for
    // what this app does not have.
    plain("q", AppState::open_quick_add_modal);
    list("a", |s| {
        if !led(s, 'a') {
            s.open_inline_add();
        }
    });
    list("shift+a", |s| {
        s.open_inline_add();
        s.quick_add_on_top.set(true);
    });
    list("m", AppState::toggle_sidebar);
    list("shift+v", AppState::toggle_layout);
    plain("shift+/", AppState::open_shortcuts);
    list("/", AppState::open_find);
    list("f", AppState::open_find);
    list("alt+p", |s| s.open_create_project(None));
    main("cmd+alt+0", AppState::toggle_all_folds);
    main("cmd+n", AppState::open_quick_add_modal);
    main("cmd+f", AppState::open_find);
    signed_in("cmd+r", AppState::sync_now);
    main("cmd+p", profile::print);
    main("cmd+,", |s| s.open_settings(SettingsPage::Account));
    main("cmd+shift+n", |s| s.open_create_project(None));
    main("cmd+alt+s", AppState::toggle_sidebar);
    main("cmd+alt+p", |s| s.performance_open.set(true));
    signed_in("cmd+z", AppState::trigger_undo);
    signed_in("cmd+k", |s| {
        if s.command_palette_open.get_untracked() {
            s.close_command_palette();
        } else if !dialog_open(s) {
            s.open_command_palette();
        }
    });
    on_key("cmd+shift+l", move |_| state.cycle_appearance());

    // Views: directly, with "g" or "o" and a letter, and back and forth.
    main("cmd+1", |s| s.set_view(ActiveView::Inbox));
    main("cmd+2", |s| s.set_view(ActiveView::Today));
    main("cmd+3", |s| s.set_view(ActiveView::Upcoming));
    main("cmd+4", |s| s.set_view(ActiveView::FiltersLabels));
    main("cmd+5", |s| s.set_view(ActiveView::Completed));
    main("cmd+[", |s| s.travel(-1));
    main("cmd+]", |s| s.travel(1));
    fn lead(state: AppState, key: char) {
        state.leader.set(Some(key));
        state.later(std::time::Duration::from_millis(1200), move || state.leader.set(None));
    }
    // What a letter does after "g" or "o"; whether it did anything.
    fn led(state: AppState, key: char) -> bool {
        let Some(leader) = state.leader.get_untracked() else { return false };
        state.leader.set(None);
        match (leader, key) {
            ('g', 'i') => state.set_view(ActiveView::Inbox),
            ('g', 't' | 'h') => state.set_view(ActiveView::Today),
            ('g', 'u') => state.set_view(ActiveView::Upcoming),
            ('g', 'v' | 'l') => state.set_view(ActiveView::FiltersLabels),
            ('g', 'a') | ('o', 'p') => state.set_view(ActiveView::Completed),
            ('g', 'p') => state.open_command_palette(),
            ('o', 's') => state.open_settings(SettingsPage::Account),
            ('o', 't') => state.cycle_appearance(),
            ('o', 'h') => state.open_shortcuts(),
            _ => return false,
        }
        true
    }
    list("g", |s| lead(s, 'g'));
    list("o", |s| lead(s, 'o'));
    list("h", |s| {
        if !led(s, 'h') {
            s.set_view(ActiveView::Today);
        }
    });
    list("i", |s| _ = led(s, 'i'));
    list("u", |s| _ = led(s, 'u'));
    // Upcoming
    list("shift+right", |s| s.move_week(7));
    list("shift+left", |s| s.move_week(-7));
    list("alt+shift+y", AppState::show_today);

    // Tasks
    plain("j", |s| s.move_cursor(1));
    plain("k", |s| s.move_cursor(-1));
    plain("down", |s| s.move_cursor(1));
    plain("up", |s| s.move_cursor(-1));
    fn with_targets(state: AppState, run: impl FnOnce(Vec<String>)) {
        let ids = state.targets();
        if !ids.is_empty() {
            run(ids);
        }
    }
    fn open(state: AppState) {
        if let Some(task) = state.cursor.get_untracked().and_then(|id| state.task(&id)) {
            state.open_inspector(task);
        }
    }
    list("x", |s| {
        if let Some(id) = s.cursor.get_untracked() {
            s.toggle_selected(&id);
        }
    });
    list("enter", open);
    list("cmd+e", open);
    plain("c", |s| {
        open(s);
        // Once the details are on screen.
        s.later(std::time::Duration::from_millis(60), move || s.comment_ref.focus());
    });
    plain("e", |s| s.keep_place(|s| s.complete_tasks(&s.targets())));
    plain("t", |s| {
        if !led(s, 't') {
            with_targets(s, |ids| s.pick_date(DateTarget::Tasks(ids)));
        }
    });
    plain("shift+t", |s| s.keep_place(|s| s.set_due(&s.targets(), None)));
    plain("v", |s| {
        if !led(s, 'v') {
            with_targets(s, |ids| s.picker.set(Some(Picker::Move(ids))));
        }
    });
    plain("l", |s| {
        if !led(s, 'l') {
            with_targets(s, |ids| s.picker.set(Some(Picker::Label(ids))));
        }
    });
    plain("y", |s| with_targets(s, |ids| s.picker.set(Some(Picker::Priority(ids)))));
    plain("1", |s| s.keep_place(|s| s.set_priority(&s.targets(), 4)));
    plain("2", |s| s.keep_place(|s| s.set_priority(&s.targets(), 3)));
    plain("3", |s| s.keep_place(|s| s.set_priority(&s.targets(), 2)));
    plain("4", |s| s.keep_place(|s| s.set_priority(&s.targets(), 1)));
    plain("ctrl+]", |s| s.indent(&s.targets()));
    plain("ctrl+[", |s| s.outdent(&s.targets()));
    list("shift+e", |s| {
        if let Some(id) = s.cursor.get_untracked() {
            s.toggle_collapsed(&id);
        }
    });
    plain("shift+g", |s| {
        if let Some(id) = s.targets().first() {
            s.open_in_project(id);
        }
    });
    plain("cmd+shift+c", |s| {
        if let Some(id) = s.targets().first() {
            s.copy_link(id);
        }
    });
    plain("cmd+backspace", |s| s.keep_place(|s| s.delete_tasks(&s.targets())));

    // The list on screen
    fn sort(state: AppState, by: SortBy) {
        if state.active_view.get_untracked().is_task_list() {
            // The same key again goes back to the manual order.
            state.set_options(|o| o.sort_by = if o.sort_by == by { SortBy::Manual } else { by });
        }
    }
    list("d", |s| sort(s, SortBy::Date));
    list("n", |s| sort(s, SortBy::Name));
    list("p", |s| {
        if !led(s, 'p') {
            sort(s, SortBy::Priority);
        }
    });
    list("s", |s| {
        if led(s, 's') {
            return;
        }
        s.open_new_section();
    });

    // Closes the topmost thing that is open, also while its text field has the focus.
    let anywhere = KeyOptions { when: When::Always, ..Default::default() };
    on_key_with("escape", anywhere, move |_| {
        if state.picker.get_untracked().is_some() {
            state.picker.set(None);
        } else if state.date_target.get_untracked().is_some() {
            state.date_target.set(None);
        } else if state.editor.get_untracked().is_some() {
            state.editor.set(None);
        } else if state.shortcuts_open.get_untracked() {
            state.close_shortcuts();
        } else if state.performance_open.get_untracked() {
            state.performance_open.set(false);
        } else if state.settings_open.get_untracked() {
            state.settings_open.set(false);
        } else if state.about_open.get_untracked() {
            state.close_about();
        } else if state.view_menu_open.get_untracked() {
            state.close_view_menu();
        } else if state.command_palette_open.get_untracked() {
            state.close_command_palette();
        } else if state.create_project_open.get_untracked() {
            state.close_create_project();
        } else if state.quick_add_modal_open.get_untracked() {
            state.close_quick_add_modal();
        } else if state.inline_add_open.get_untracked() {
            state.close_inline_add();
        } else if !state.selection.get_untracked().is_empty() {
            state.selection.set(Default::default());
        } else if state.selected_task_id.get_untracked().is_some() {
            state.close_inspector();
        } else if state.sidebar_over.get_untracked() {
            state.sidebar_over.set(false);
        } else if state.find_open.get_untracked() {
            state.close_find();
        } else {
            state.cursor.set(None);
        }
    });
}
