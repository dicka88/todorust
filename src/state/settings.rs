//! The settings: those of the app, those of the account, reminders, and what the app uses.

use super::*;
use crate::api::{AccountSettings, Channel};
use crate::prefs::{Accent, Badge, Home, Prefs, reminders};
use crate::usage;
use nsh_core::notifications::Notification;

/// The pages of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    Account,
    General,
    Theme,
    Sidebar,
    Productivity,
    Reminders,
    Notifications,
}

/// The width below which the sidebar covers the list instead of standing beside it.
const NARROW: f32 = 760.0;

pub(super) fn is_narrow() -> bool {
    nsh_core::element::window().width.0 < NARROW
}

/// How often due tasks are looked for.
const REMINDER_TICK: Duration = Duration::from_secs(15);
/// Not reminded of any more: the computer slept through it.
const REMINDER_LATE: i64 = 10;

impl AppState {
    // The window

    /// Whether the window is too narrow for the sidebar beside the list.
    pub fn is_narrow(self) -> bool {
        self.narrow.get()
    }

    /// Whether the sidebar stands beside the list.
    pub fn sidebar_beside(self) -> bool {
        !self.is_narrow() && !self.sidebar_collapsed.get()
    }

    /// Whether it covers the list, in a narrow window.
    pub fn sidebar_covers(self) -> bool {
        self.is_narrow() && self.sidebar_over.get()
    }

    // Preferences

    pub fn set_prefs(self, change: impl FnOnce(&mut Prefs)) {
        let mut prefs = self.prefs.get_untracked();
        change(&mut prefs);
        crate::ui::palette::use_accent(prefs.accent);
        self.prefs.set(prefs.clone());
        self.save_json("prefs", prefs);
    }

    pub(super) fn load_prefs(self, prefs: Prefs) {
        crate::ui::palette::use_accent(prefs.accent);
        if prefs.home != Home::Today && self.history.with_untracked(|(views, _)| views.len() == 1) {
            self.history.set((vec![prefs.home.view()], 0));
            self.active_view.set(prefs.home.view());
        }
        self.prefs.set(prefs);
    }

    pub(super) fn badge_count(self) -> usize {
        match self.prefs.with(|p| p.badge) {
            Badge::Today => self.count(&ActiveView::Today),
            Badge::Inbox => self.count(&ActiveView::Inbox),
            Badge::Off => 0,
        }
    }

    // The dialog

    pub fn open_settings(self, page: SettingsPage) {
        batch(|| {
            self.view_menu_open.set(false);
            self.sidebar_over.set(false);
            self.settings_query.set(String::new());
            self.settings_page.set(page);
            self.settings_open.set(true);
        });
        self.settings_page_shown(page);
    }

    pub fn show_settings_page(self, page: SettingsPage) {
        self.settings_page.set(page);
        self.settings_page_shown(page);
    }

    fn settings_page_shown(self, page: SettingsPage) {
        match page {
            SettingsPage::Reminders | SettingsPage::Notifications => {
                self.load_account_settings();
                self.spawn(async move {
                    self.notify_permission.set(Some(notification_permission().await));
                });
            }
            SettingsPage::General => self.spawn(async move {
                self.at_login.set(nsh_core::element::desktop::launch_at_login().await);
            }),
            _ => {}
        }
    }

    pub fn set_at_login(self, on: bool) {
        self.at_login.set(on);
        self.spawn(async move {
            if let Err(error) = nsh_core::element::desktop::set_launch_at_login(on).await {
                self.settings_error.set(Some(format!("macOS did not change it: {error}")));
            }
            self.at_login.set(nsh_core::element::desktop::launch_at_login().await);
        });
    }

    // Theme

    pub fn choose_accent(self, accent: Accent) {
        let before = self.prefs.with_untracked(|p| p.accent);
        self.set_prefs(|p| p.accent = accent);
        if before != accent {
            self.send_theme();
        }
    }

    pub fn set_sync_theme(self, on: bool) {
        self.set_prefs(|p| p.sync_theme = on);
        if on {
            // What the account has is what the user's other devices show.
            self.follow_account_theme();
        }
    }

    /// Gives the account the theme of this app, if they follow each other.
    pub(super) fn send_theme(self) {
        let prefs = self.prefs.get_untracked();
        let Some(client) = self.client().filter(|_| prefs.sync_theme) else { return };
        let (id, appearance) = (prefs.accent.theme_id(), self.appearance_mode.get_untracked().as_str());
        self.profile.update(|p| {
            p.theme_id = Some(id);
            p.theme_appearance = Some(appearance.to_owned());
        });
        self.spawn(async move {
            if let Err(error) = self.write(async move { client.set_theme(id, appearance).await }).await {
                self.error_banner.set(Some(format!("Couldn't change the theme of your account: {error}")));
            }
        });
    }

    /// Takes the theme of the account, if they follow each other. One this app does not have
    /// changes nothing.
    pub(super) fn follow_account_theme(self) {
        if !self.prefs.with_untracked(|p| p.sync_theme) {
            return;
        }
        let (id, appearance) =
            self.profile.with_untracked(|p| (p.theme_id, p.theme_appearance.clone()));
        if let Some(accent) = id.and_then(Accent::from_theme_id)
            && self.prefs.with_untracked(|p| p.accent) != accent
        {
            self.set_prefs(|p| p.accent = accent);
        }
        if let Some(mode) = appearance.as_deref().map(AppearanceMode::from_str)
            && self.appearance_mode.get_untracked() != mode
        {
            self.apply_appearance(mode);
        }
    }

    // The account

    fn load_account_settings(self) {
        let Some(client) = self.client() else { return };
        self.settings_error.set(None);
        self.spawn(async move {
            match run_io(async move { client.get_account_settings().await }).await {
                Ok(Ok(settings)) => self.account_settings.set(Some(settings)),
                Ok(Err(error)) => {
                    self.settings_error.set(Some(format!("Couldn't read the settings of your account: {error}")));
                }
                Err(error) => self.settings_error.set(Some(error)),
            }
        });
    }

    fn change_account_settings(
        self,
        change: impl FnOnce(&mut AccountSettings),
        request: impl Future<Output = Result<(), ApiError>> + Send + 'static,
    ) {
        let before = self.account_settings.get_untracked();
        self.settings_error.set(None);
        self.account_settings.update(|s| {
            if let Some(s) = s {
                change(s);
            }
        });
        self.spawn(async move {
            if let Err(error) = self.write(request).await {
                batch(|| {
                    self.account_settings.set(before);
                    self.settings_error.set(Some(format!("Todoist did not change it: {error}")));
                });
            }
        });
    }

    /// Changes how Todoist itself reminds: `reminder_push`, `reminder_email` or `reminder_desktop`.
    pub fn set_account_reminder(self, key: &'static str, on: bool) {
        let Some(client) = self.client() else { return };
        self.change_account_settings(
            |s| _ = s.reminders.insert(key.to_owned(), on),
            async move { client.set_user_setting(key, on).await },
        );
    }

    pub fn set_notice(self, kind: &'static str, channel: Channel, on: bool) {
        let Some(client) = self.client() else { return };
        self.change_account_settings(
            |s| _ = s.notices.insert((kind.to_owned(), channel), on),
            async move { client.set_notice(kind, channel, on).await },
        );
    }

    // Reminders

    pub fn set_remind(self, on: bool) {
        self.set_prefs(|p| p.remind = on);
        if on {
            self.spawn(async move {
                self.notify_permission.set(Some(request_notification_permission().await));
            });
        }
    }

    pub fn test_reminder(self) {
        self.spawn(async move {
            let permission = request_notification_permission().await;
            self.notify_permission.set(Some(permission));
            let shown = show_notification(Notification::new("test", "Get groceries", "Today 09:00")).await;
            self.reminder_tested.set(Some(shown));
        });
    }

    pub(super) fn start_reminders(self) {
        self.reminded_until.set(Local::now());
        let _ = set_interval(REMINDER_TICK, move || self.remind(Local::now()));
        self.spawn(async move {
            loop {
                let id = next_notification_press().await;
                if let Some(task) = self.task(&id).filter(|_| self.token.get_untracked().is_some()) {
                    nsh_core::element::desktop::main_window().focus();
                    self.open_inspector(task);
                }
            }
        });
    }

    fn remind(self, now: DateTime<Local>) {
        let late = now - chrono::Duration::minutes(REMINDER_LATE);
        let since = self.reminded_until.get_untracked().max(late);
        self.reminded_until.set(now);
        let (on, before) = self.prefs.with_untracked(|p| (p.remind, p.remind_before));
        if !on || self.token.get_untracked().is_none() {
            return;
        }
        for (task, at) in self.tasks.with_untracked(|tasks| reminders(tasks, before, since, now)) {
            let title = crate::markdown::plain(&task.content);
            let project = project_name(&self.projects.get_untracked(), &task.project_id);
            let time = at.format("%H:%M").to_string();
            let body = project.map_or_else(|| time.clone(), |project| format!("{time} · {project}"));
            self.spawn(async move {
                show_notification(Notification::new(task.id, title, body)).await;
            });
        }
    }

    // Usage

    pub fn measure_usage(self) {
        self.usage.update(usage::sample);
    }

    pub fn usage_report(self) -> String {
        let mut lines = vec![format!("Todorust {}", env!("CARGO_PKG_VERSION"))];
        lines.extend(self.usage_lines().into_iter().map(|(name, value)| format!("{name}: {value}")));
        lines.join("\n")
    }

    /// Everything measured, in words.
    pub fn usage_lines(self) -> Vec<(&'static str, String)> {
        let Some(last) = self.usage.with(|s| s.last().copied()) else { return Vec::new() };
        let reading = last.reading;
        let mut lines = vec![
            ("CPU", format!("{:.1}%", last.cpu_percent)),
            ("Memory", usage::bytes_label(reading.memory)),
            ("Highest memory", usage::bytes_label(reading.peak_memory)),
            ("Threads", reading.threads.to_string()),
            ("Read from disk", usage::bytes_label(reading.disk_read)),
            ("Written to disk", usage::bytes_label(reading.disk_written)),
            ("Requests to Todoist", usage::requests().to_string()),
        ];
        if let Some(took) = self.sync_took.get() {
            lines.push(("Last sync", format!("{} ms", took.as_millis())));
        }
        lines.push(("Running for", usage::time_label(usage::uptime())));
        lines
    }
}
