//! The settings: a list of pages, and the page that is open.

use nsh_base::input;
use nsh_core::notifications::NotificationPermission;
use nsh_core::prelude::*;

use crate::api::Channel;
use crate::prefs::{Accent, Badge, Home, Prefs};
use crate::state::{AppState, AppearanceMode, SettingsPage};
use crate::ui::kit::{self, body, icon_button, row, small};
use crate::ui::{icons, palette, profile};

/// A page, its name, and what else to find it by.
const PAGES: [(SettingsPage, &str, &str); 7] = [
    (SettingsPage::Account, "Account", "name email log out token"),
    (SettingsPage::General, "General", "home view start login dock badge open"),
    (SettingsPage::Theme, "Theme", "appearance color light dark system sync"),
    (SettingsPage::Sidebar, "Sidebar", "upcoming filters labels reporting task count"),
    (SettingsPage::Productivity, "Productivity", "daily goal"),
    (SettingsPage::Reminders, "Reminders", "desktop mobile email test time of task"),
    (SettingsPage::Notifications, "Notifications", "email mobile comments assigned completed project"),
];

fn title(page: SettingsPage) -> &'static str {
    PAGES.iter().find(|(p, ..)| *p == page).map_or("", |(_, title, _)| title)
}

fn page_icon(page: SettingsPage, tint: impl IntoReactive<AdaptiveColor>) -> AnyElement {
    match page {
        SettingsPage::Account => icons::circle_user(18.0, tint).into_element(),
        SettingsPage::General => icons::settings(18.0, tint).into_element(),
        SettingsPage::Theme => icons::palette_icon(18.0, tint).into_element(),
        SettingsPage::Sidebar => icons::panel_left(18.0, tint).into_element(),
        SettingsPage::Productivity => icons::trending_up(18.0, tint).into_element(),
        SettingsPage::Reminders => icons::alarm_clock(18.0, tint).into_element(),
        SettingsPage::Notifications => icons::bell(18.0, tint).into_element(),
    }
}

pub fn settings_dialog(state: AppState) -> impl IntoElement {
    let close = move || state.settings_open.set(false);
    // Too narrow for the names of the pages beside a page.
    let slim = computed(|| nsh_core::element::window().width.0 < 640.0);
    view()
        .absolute()
        .inset(px(0.0))
        .z_index(120)
        .items_center()
        .justify_center()
        .px(px(16.0))
        .py(px(40.0))
        .bg(palette::scrim())
        .on_press(close)
        .child(
            view()
                .test_id("settings")
                .w_full()
                .max_w(px(768.0))
                .flex_1()
                .max_h(px(906.0))
                .flex_row()
                .rounded(px(12.0))
                .overflow_hidden()
                .bg(palette::BG)
                .border_1()
                .border_color(palette::BORDER)
                .shadow_2xl()
                .on_press(|| {})
                .child(
                    view()
                        .w(move || px(if slim.get() { 56.0 } else { 220.0 }))
                        .flex_shrink_0()
                        .bg(palette::SIDEBAR_BG)
                        .px(px(12.0))
                        .child(when(move || !slim.get(), move || pages_header(state)).otherwise(|| view().h(px(12.0))))
                        .child(each(
                            move || {
                                let query = state.settings_query.get().trim().to_lowercase();
                                let found = |(_, title, words): &(SettingsPage, &str, &str)| {
                                    slim.get() || title.to_lowercase().contains(&query) || words.contains(&query)
                                };
                                PAGES.into_iter().filter(found).map(|(page, ..)| (page, slim.get())).collect::<Vec<_>>()
                            },
                            |key| *key,
                            move |key, _| {
                                let (page, slim) = key.get_untracked();
                                page_row(state, page, slim)
                            },
                        )),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            row()
                                .h(px(48.0))
                                .flex_shrink_0()
                                .justify_between()
                                .pl_4()
                                .pr_3()
                                .border_b_1()
                                .border_b_color(palette::BORDER)
                                .child(
                                    body(move || title(state.settings_page.get()))
                                        .test_id("settings-title")
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::BOLD),
                                )
                                .child(icon_button(
                                    "settings-close",
                                    "Close",
                                    icons::x(17.0, palette::TEXT_SECONDARY),
                                    close,
                                )),
                        )
                        .child(each(
                            move || vec![state.settings_page.get()],
                            |page| *page,
                            move |page, _| {
                                scroll().flex_1().child(
                                    view().px_4().pt_4().pb_6().child(page_content(state, page.get_untracked())),
                                )
                            },
                        )),
                ),
        )
}

fn pages_header(state: AppState) -> impl IntoElement {
    view()
        .child(
            row()
                .h(px(48.0))
                .px(px(4.0))
                .child(body("Settings").text_size(px(15.0)).font_weight(FontWeight::BOLD)),
        )
        .child(
            row()
                .h(px(32.0))
                .mb_3()
                .px_2()
                .gap(px(7.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .child(icons::search(15.0, palette::TEXT_MUTED))
                .child(
                    input()
                        .test_id("settings-search")
                        .flex_1()
                        .value(move || state.settings_query.get())
                        .placeholder("Search")
                        .placeholder_color(color(palette::TEXT_MUTED))
                        .text_size(px(13.0))
                        .text_color(palette::TEXT)
                        .auto_correct(false)
                        .on_change(move |v: &str| state.settings_query.set(v.to_owned())),
                ),
        )
}

fn page_row(state: AppState, page: SettingsPage, slim: bool) -> impl IntoElement {
    let is_open = computed(move || state.settings_page.get() == page);
    let ink = move |quiet| move || if is_open.get() { palette::accent_ink() } else { quiet };
    let el = row()
        .test_id(&format!("settings-{}", title(page).to_lowercase()))
        .label(title(page))
        .h(px(32.0))
        .px(px(if slim { 6.0 } else { 9.0 }))
        .gap(px(9.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .bg(move || if is_open.get() { palette::accent_tint() } else { AdaptiveColor::TRANSPARENT })
        .on_press(move || state.show_settings_page(page))
        .child(page_icon(page, ink(palette::TEXT_SECONDARY)));
    if slim { el } else { el.child(body(title(page)).text_size(px(14.0)).text_color(ink(palette::TEXT))) }
}

fn page_content(state: AppState, page: SettingsPage) -> AnyElement {
    match page {
        SettingsPage::Account => account(state).into_element(),
        SettingsPage::General => general(state).into_element(),
        SettingsPage::Theme => theme(state).into_element(),
        SettingsPage::Sidebar => sidebar(state).into_element(),
        SettingsPage::Productivity => productivity(state).into_element(),
        SettingsPage::Reminders => reminders(state).into_element(),
        SettingsPage::Notifications => notifications(state).into_element(),
    }
}

// Pieces

fn heading(label: &'static str) -> Text {
    body(label).text_size(px(14.0)).font_weight(FontWeight::BOLD)
}

fn note(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(px(12.5)).text_color(palette::TEXT_SECONDARY)
}

fn line() -> View {
    view().h(px(1.0)).my_4().bg(palette::BORDER)
}

/// One of a few, in a bar.
fn segments<T: Copy + PartialEq + 'static>(
    prefix: &'static str,
    all: &'static [(&'static str, T)],
    read: impl Fn() -> T + Copy + 'static,
    write: impl Fn(T) + Copy + 'static,
) -> impl IntoElement {
    row().child(row().p(px(3.0)).gap(px(2.0)).rounded(px(9.0)).bg(palette::CHIP_BG).children(
        all.iter().map(move |(label, value)| {
            let (label, value) = (*label, *value);
            let chosen = computed(move || read() == value);
            view()
                .test_id(&format!("{prefix}-{}", label.to_lowercase()))
                .h(px(30.0))
                .px_4()
                .rounded(px(7.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(move || if chosen.get() { palette::BG } else { AdaptiveColor::TRANSPARENT })
                .on_press(move || write(value))
                .child(body(label).font_weight(FontWeight::SEMIBOLD).text_color(move || {
                    if chosen.get() { palette::TEXT } else { palette::TEXT_SECONDARY }
                }))
        }),
    ))
}

fn pref_switch(
    state: AppState,
    id: &str,
    label: &'static str,
    read: fn(&Prefs) -> bool,
    write: fn(&mut Prefs, bool),
) -> impl IntoElement {
    kit::switch(id, label, move || Some(state.prefs.with(read)), move |on| state.set_prefs(|p| write(p, on)))
}

/// Why the settings of the account cannot be read or changed.
fn account_problem(state: AppState) -> impl IntoElement {
    when(move || state.settings_error.get().is_some(), move || {
        body(move || state.settings_error.get().unwrap_or_default())
            .test_id("settings-error")
            .py_2()
            .text_color(palette::DATE_OVERDUE)
    })
}

// Pages

fn account(state: AppState) -> impl IntoElement {
    view()
        .gap_4()
        .child(
            row().gap_4().child(profile::face(state, 56.0)).child(
                view()
                    .flex_1()
                    .gap(px(3.0))
                    .child(
                        body(move || profile::name(state))
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD),
                    )
                    .child(note(move || {
                        let email = state.profile.with(|p| p.email.clone());
                        if email.is_empty() { "Connected with an API token".to_owned() } else { email }
                    })),
            ),
        )
        .child(note("Your name, picture and password are changed in Todoist itself."))
        .child(row().child(kit::button("settings-log-out", "Log out", move || {
            state.settings_open.set(false);
            state.confirm_disconnect();
        })))
}

fn general(state: AppState) -> impl IntoElement {
    view()
        .gap_2()
        .child(heading("Home view"))
        .child(note("What Todorust opens with"))
        .child(segments(
            "home",
            &[("Today", Home::Today), ("Inbox", Home::Inbox), ("Upcoming", Home::Upcoming)],
            move || state.prefs.with(|p| p.home),
            move |home| state.set_prefs(|p| p.home = home),
        ))
        .child(line())
        .child(heading("Number on the Dock icon"))
        .child(segments(
            "badge",
            &[("Today", Badge::Today), ("Inbox", Badge::Inbox), ("Off", Badge::Off)],
            move || state.prefs.with(|p| p.badge),
            move |badge| state.set_prefs(|p| p.badge = badge),
        ))
        .child(line())
        .child(kit::switch(
            "at-login",
            "Open Todorust when you log in to your Mac",
            move || Some(state.at_login.get()),
            move |on| state.set_at_login(on),
        ))
        .child(account_problem(state))
}

fn theme(state: AppState) -> impl IntoElement {
    view()
        .gap_3()
        .child(body("Give Todorust the colors you like."))
        .child(kit::switch(
            "sync-theme",
            "Sync theme",
            move || Some(state.prefs.with(|p| p.sync_theme)),
            move |on| state.set_sync_theme(on),
        ))
        .child(note("On, this theme and that of your Todoist account follow each other, on all your devices."))
        .child(heading("Appearance"))
        .child(segments(
            "theme",
            &[
                ("Light", AppearanceMode::Light),
                ("Dark", AppearanceMode::Dark),
                ("System", AppearanceMode::System),
            ],
            move || state.appearance_mode.get(),
            move |mode| state.set_appearance(mode),
        ))
        .child(heading("Your themes"))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(16.0))
                .children(Accent::ALL.into_iter().map(move |accent| theme_card(state, accent))),
        )
}

/// A small picture of the app in its colors.
fn theme_card(state: AppState, accent: Accent) -> impl IntoElement {
    let colors = palette::colors(accent);
    let chosen = state.prefs.with_untracked(|p| p.accent) == accent;
    let bar = |width: f32, height: f32, tone: AdaptiveColor| {
        view().w(px(width)).h(px(height)).rounded(px(height / 2.0)).bg(tone)
    };
    let gray = palette::BORDER_STRONG;
    view()
        .test_id(&format!("accent-{}", accent.name().to_lowercase()))
        .label(accent.name())
        .w(px(200.0))
        .h(px(85.0))
        .flex_row()
        .rounded(px(12.0))
        .overflow_hidden()
        .border_1()
        .border_color(if chosen { colors.brand } else { palette::BORDER_STRONG })
        .bg(palette::BG)
        .cursor_pointer()
        .on_press(move || state.choose_accent(accent))
        .child(
            view()
                .w(px(44.0))
                .h_full()
                .items_center()
                .pt(px(7.0))
                .gap(px(3.0))
                .bg(palette::SIDEBAR_BG)
                .child(bar(32.0, 8.0, colors.brand))
                .child(bar(32.0, 8.0, colors.tint))
                .child(bar(32.0, 8.0, palette::CHIP_BG))
                .child(bar(32.0, 8.0, palette::CHIP_BG)),
        )
        .child(
            view()
                .flex_1()
                .p(px(9.0))
                .gap(px(9.0))
                .child(
                    row()
                        .h(px(14.0))
                        .justify_between()
                        .child(
                            text(accent.name())
                                .text_size(px(12.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors.ink),
                        )
                        .children(chosen.then(|| {
                            view().test_id("accent-chosen").child(icons::check(14.0, colors.ink))
                        })),
                )
                .child(
                    row()
                        .gap(px(7.0))
                        .child(
                            view()
                                .size(px(13.0))
                                .rounded_full()
                                .border(px(1.5))
                                .border_color(palette::TEXT_MUTED),
                        )
                        .child(bar(105.0, 8.0, gray)),
                )
                .child(row().pl(px(20.0)).child(bar(69.0, 8.0, gray))),
        )
}

fn sidebar(state: AppState) -> impl IntoElement {
    view()
        .gap_2()
        .child(heading("Show in the sidebar"))
        .child(note("Inbox and Today are always there. What is hidden can still be opened with ⌘K."))
        .child(pref_switch(state, "show-upcoming", "Upcoming", |p| !p.hide_upcoming, |p, on| p.hide_upcoming = !on))
        .child(pref_switch(state, "show-filters", "Filters & Labels", |p| !p.hide_filters, |p, on| {
            p.hide_filters = !on;
        }))
        .child(pref_switch(state, "show-reporting", "Reporting", |p| !p.hide_reporting, |p, on| {
            p.hide_reporting = !on;
        }))
        .child(line())
        .child(pref_switch(state, "show-counts", "Number of tasks", |p| !p.hide_counts, |p, on| {
            p.hide_counts = !on;
        }))
}

fn productivity(state: AppState) -> impl IntoElement {
    view()
        .gap_2()
        .child(heading("Daily goal"))
        .child(note("Tasks to complete each day, also in your Todoist account"))
        .child(
            row()
                .gap_3()
                .child(kit::chip("settings-goal-less", "−", || false, move || state.change_daily_goal(-1)))
                .child(
                    body(move || state.daily_goal.get().to_string())
                        .test_id("settings-goal")
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(kit::chip("settings-goal-more", "+", || false, move || state.change_daily_goal(1))),
        )
}

const LEADS: [(&str, u32); 5] = [
    ("At time of task", 0),
    ("5 minutes before", 5),
    ("10 minutes before", 10),
    ("30 minutes before", 30),
    ("1 hour before", 60),
];

fn reminders(state: AppState) -> impl IntoElement {
    let lead = move || state.prefs.with(|p| p.remind_before);
    let account = move |id: &'static str, label: &'static str, key: &'static str| {
        kit::switch(
            id,
            label,
            move || state.account_settings.with(|s| s.as_ref()?.reminders.get(key).copied()),
            move |on| state.set_account_reminder(key, on),
        )
    };
    let denied = move || state.notify_permission.get() == Some(NotificationPermission::Denied);
    view()
        .gap_2()
        .child(heading("Reminders on this Mac"))
        .child(kit::switch(
            "remind",
            "Remind me of tasks that have a time",
            move || Some(state.prefs.with(|p| p.remind)),
            move |on| state.set_remind(on),
        ))
        .child(note(
            "Todorust shows these while it is running. If Todoist's own app reminds you too, you get both.",
        ))
        .child(
            row().pt_1().child(kit::dropdown(
                row()
                    .test_id("remind-before")
                    .label("When to remind")
                    .w(px(260.0))
                    .h(px(34.0))
                    .px_3()
                    .justify_between()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(palette::BORDER_STRONG)
                    .cursor_pointer()
                    .child(body(move || {
                        let minutes = lead();
                        LEADS.iter().find(|(_, m)| *m == minutes).map_or("At time of task", |(label, _)| label)
                    }))
                    .child(icons::chevron_down(14.0, palette::TEXT_SECONDARY)),
                move || {
                    let now = state.prefs.with_untracked(|p| p.remind_before);
                    LEADS
                        .iter()
                        .map(|(label, minutes)| {
                            let minutes = *minutes;
                            kit::check_item(*label, minutes == now, move || {
                                state.set_prefs(|p| p.remind_before = minutes);
                            })
                            .into_element()
                        })
                        .collect()
                },
            )),
        )
        .child(line())
        .child(heading("How should Todoist remind you?"))
        .child(note("Settings of your account, for Todoist's own apps"))
        .child(account("todoist-desktop", "Desktop notifications", "reminder_desktop"))
        .child(account("todoist-mobile", "Mobile notifications", "reminder_push"))
        .child(account("todoist-email", "Emails", "reminder_email"))
        .child(account_problem(state))
        .child(line())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_4()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(220.0))
                        .gap_2()
                        .child(heading("Send test reminder"))
                        .child(note("See whether macOS lets Todorust notify you. It should show at once."))
                        .child(row().child(kit::button("test-reminder", "Test reminder", move || {
                            state.test_reminder();
                        })))
                        .child(when(move || state.reminder_tested.get().is_some(), move || {
                            note(move || {
                                if state.reminder_tested.get() == Some(true) {
                                    "Sent."
                                } else {
                                    "macOS did not show it. See below."
                                }
                            })
                            .test_id("reminder-tested")
                        })),
                )
                .child(preview()),
        )
        .child(line())
        .child(heading("Reminders not working?"))
        .child(when(denied, || {
            body("macOS does not let Todorust notify you.").text_color(palette::DATE_OVERDUE)
        }))
        .child(note("•  Allow notifications from Todorust in System Settings, under Notifications."))
        .child(note("•  Check that no Focus, such as Do Not Disturb, is on, or allow Todorust in it."))
        .child(row().pt_1().child(kit::button("open-notifications", "Open System Settings", || {
            let _ = open_url("x-apple.systempreferences:com.apple.Notifications-Settings.extension");
        })))
}

/// What a reminder looks like.
fn preview() -> impl IntoElement {
    view()
        .gap_2()
        .child(body("Preview"))
        .child(
            row()
                .w(px(190.0))
                .items_start()
                .p_3()
                .gap_3()
                .rounded(px(12.0))
                .border_1()
                .border_color(palette::BORDER_STRONG)
                .child(icons::logo(22.0))
                .child(
                    view()
                        .flex_1()
                        .child(body("Get groceries").font_weight(FontWeight::SEMIBOLD))
                        .child(small("09:00 · Home")),
                )
                .child(small("now")),
        )
}

/// What Todoist notifies about: its name in the API, here, and to whom it applies.
const NOTICES: [(&str, &str, &str); 9] = [
    ("note_added", "Comments for you", ""),
    ("item_assigned", "Tasks assigned to you", ""),
    ("item_completed", "Tasks completed", "Only for tasks you've created or assigned, and tasks assigned to you"),
    ("item_uncompleted", "Tasks uncompleted", "Only for tasks you've created or assigned, and tasks assigned to you"),
    ("project_archived", "Project archived", ""),
    ("share_invitation_accepted", "Project invite accepted", ""),
    ("share_invitation_rejected", "Project invite declined", ""),
    ("user_left_project", "Project collaborator left", ""),
    ("user_removed_from_project", "Project collaborator removed", ""),
];

fn notifications(state: AppState) -> impl IntoElement {
    const WIDTH: f32 = 72.0;
    let column = |icon: AnyElement, label: &'static str| {
        row().w(px(WIDTH)).justify_center().gap(px(5.0)).child(icon).child(body(label))
    };
    let tint = palette::TEXT_SECONDARY;
    view()
        .child(body("Choose what Todoist tells you about, and where. These are settings of your account."))
        .child(account_problem(state))
        .child(
            row()
                .pt_4()
                .pb_3()
                .child(heading("Project notifications").flex_1())
                .child(column(icons::mail(16.0, tint).into_element(), "Email"))
                .child(column(icons::smartphone(16.0, tint).into_element(), "Mobile")),
        )
        .children(NOTICES.into_iter().map(move |(kind, label, about)| {
            row()
                .min_h(px(45.0))
                .py_2()
                .border_t_1()
                .border_t_color(palette::BORDER)
                .child(
                    view()
                        .flex_1()
                        .gap(px(2.0))
                        .pr_3()
                        .child(body(label))
                        .children((!about.is_empty()).then(|| note(about))),
                )
                .children([Channel::Email, Channel::Push].map(move |channel| {
                    let name = if channel == Channel::Email { "email" } else { "push" };
                    row().w(px(WIDTH)).justify_center().child(kit::checkbox(
                        &format!("notice-{kind}-{name}"),
                        label,
                        move || {
                            state
                                .account_settings
                                .with(|s| s.as_ref()?.notices.get(&(kind.to_owned(), channel)).copied())
                        },
                        move |on| state.set_notice(kind, channel, on),
                    ))
                }))
        }))
}
