use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, NaiveDate};
use nsh_base::alert_dialog;
use nsh_core::element::{Owner, Stored, stored};
use nsh_core::notifications::NotificationPermission;
use nsh_core::prelude::*;

mod details;
mod edits;
mod settings;
pub use settings::SettingsPage;

pub use details::Form;
pub use edits::{DateTarget, Edit, Editor, UNDO_WINDOW};

use crate::api::{
    ApiError, Comment, CreateCommentRequest, CreateProjectRequest, CreateSectionRequest,
    CreateTaskRequest, Filter, Label, Profile, Project, Section, Task, TodoistClient,
    UpdateProjectRequest, UpdateSectionRequest,
};
use crate::config::{self, AppConfig};
use crate::lists::{Layout, Place, ViewOptions};
use crate::storage::Cache;

/// Which view is currently active in the main task pane.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ActiveView {
    Today,
    Inbox,
    Upcoming,
    FiltersLabels,
    Completed,
    Project(String),
    Label(String),
    /// A saved or built-in filter, by id.
    Filter(String),
    /// A query typed in the command palette.
    Query(String),
}

impl ActiveView {
    /// What the view's display options are saved under.
    pub fn key(&self) -> String {
        match self {
            Self::Project(id) => format!("project:{id}"),
            Self::Label(name) => format!("label:{name}"),
            Self::Filter(id) => format!("filter:{id}"),
            other => format!("{other:?}"),
        }
    }

    /// Whether it shows tasks that display options apply to.
    pub fn is_task_list(&self) -> bool {
        !matches!(self, Self::FiltersLabels | Self::Completed)
    }
}

/// Persisted light/dark/system theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

impl AppearanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn to_appearance(self) -> Appearance {
        match self {
            Self::System => Appearance::System,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Auto",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn next_cycle(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }
}

/// What the toast's Undo does.
#[derive(Clone)]
pub enum PendingUndoKind {
    Edit(Vec<(String, Edit)>),
    Complete {
        tasks: Vec<Task>,
        /// The ids that were closed; the tasks under them were closed along.
        closed: Vec<String>,
        /// The previous dates of repeating tasks.
        dates: Vec<(String, Edit)>,
    },
    Delete {
        tasks: Vec<Task>,
        cancelled: Arc<AtomicBool>,
    },
}

#[derive(Clone)]
pub struct UndoToast {
    pub id: u64,
    pub message: String,
    pub kind: PendingUndoKind,
}

impl PartialEq for UndoToast {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

fn tokio_runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("todorust-io")
            .build()
            .expect("failed to build Tokio runtime")
    })
}

/// Runs an async `Send` future on the shared Tokio runtime and returns a
/// reactor-agnostic future that can be awaited inside `nsh_core::prelude::spawn`.
pub fn run_io<F, T>(future: F) -> impl Future<Output = Result<T, String>>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio_runtime().spawn(async move {
        let _ = tx.send(future.await);
    });
    async move {
        rx.await
            .map_err(|_| "A background request stopped unexpectedly".to_owned())
    }
}

/// Runs a blocking closure (SQLite, Keychain) on the shared Tokio blocking pool.
pub fn run_blocking<F, T>(f: F) -> impl Future<Output = Result<T, String>>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio_runtime().spawn_blocking(move || {
        let _ = tx.send(f());
    });
    async move {
        rx.await
            .map_err(|_| "A background job stopped unexpectedly".to_owned())
    }
}

pub fn today_ymd() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn date_offset_ymd(days: i64) -> String {
    (Local::now().date_naive() + chrono::Duration::days(days))
        .format("%Y-%m-%d")
        .to_string()
}

/// `18:10`, with the day when it is not today's.
pub fn clock_label(at: DateTime<Local>, now: DateTime<Local>) -> String {
    let same_day = at.date_naive() == now.date_naive();
    at.format(if same_day { "%H:%M" } else { "%-d %b %H:%M" }).to_string()
}

/// `10 seconds ago`, `1 hour ago`.
pub fn ago(at: DateTime<Local>, now: DateTime<Local>) -> String {
    let (n, unit) = match (now - at).num_seconds() {
        ..5 => return "Just now".to_owned(),
        s @ ..60 => (s, "second"),
        s @ ..3600 => (s / 60, "minute"),
        s @ ..86400 => (s / 3600, "hour"),
        s => (s / 86400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// `Today · 29 Dec`, `Friday · 1 Jan`, with the year when it is not this one's or the next month.
pub fn friendly_date_heading(ymd: &str, today: &str) -> String {
    let (Ok(date), Ok(today)) = (ymd.parse::<NaiveDate>(), today.parse::<NaiveDate>()) else {
        return ymd.to_owned();
    };
    let days = (date - today).num_days();
    let short = if days.abs() < 200 {
        date.format("%-d %b").to_string()
    } else {
        date.format("%-d %b %Y").to_string()
    };
    match days {
        0 => format!("Today · {short}"),
        1 => format!("Tomorrow · {short}"),
        _ => format!("{} · {short}", date.format("%A")),
    }
}

/// A due date in a task row: `Today`, `Tomorrow`, `Friday`, `12 Jan`.
pub fn short_date(ymd: &str, today: &str) -> String {
    let (Ok(date), Ok(today)) = (ymd.parse::<NaiveDate>(), today.parse::<NaiveDate>()) else {
        return ymd.to_owned();
    };
    match (date - today).num_days() {
        -1 => "Yesterday".to_owned(),
        0 => "Today".to_owned(),
        1 => "Tomorrow".to_owned(),
        2..=6 => date.format("%A").to_string(),
        n if n.abs() < 200 => date.format("%-d %b").to_string(),
        _ => date.format("%-d %b %Y").to_string(),
    }
}

pub fn inbox_project_id(projects: &[Project]) -> Option<&str> {
    projects
        .iter()
        .find(|p| p.is_inbox_project)
        .map(|p| p.id.as_str())
}

pub fn not_a_day(typed: &str) -> String {
    format!("\u{201c}{typed}\u{201d} is not a day. Try fri, 5 jan or 2027-01-05 for the deadline.")
}

pub fn is_overdue(task: &Task, today: &str) -> bool {
    task.due_date_ymd().is_some_and(|d| d < today)
}

pub fn active_view_title(state: AppState) -> String {
    match state.active_view.get() {
        ActiveView::Today => "Today".to_owned(),
        ActiveView::Inbox => "Inbox".to_owned(),
        ActiveView::Upcoming => "Upcoming".to_owned(),
        ActiveView::FiltersLabels => "Filters & Labels".to_owned(),
        ActiveView::Completed => "Reporting".to_owned(),
        ActiveView::Project(id) => {
            project_name(&state.projects.get(), &id).unwrap_or_else(|| "Project".to_owned())
        }
        ActiveView::Label(name) => format!("@{name}"),
        ActiveView::Filter(id) => crate::lists::find_filter(&state.filters.get(), &id)
            .map_or_else(|| "Filter".to_owned(), |f| f.name),
        ActiveView::Query(query) => query,
    }
}

pub fn project_name(projects: &[Project], project_id: &str) -> Option<String> {
    projects
        .iter()
        .find(|p| p.id == project_id)
        .map(|p| p.name.clone())
}

pub fn parse_labels_csv(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim().trim_start_matches('@');
        if !trimmed.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

#[derive(Debug, Clone)]
struct CacheSnapshot {
    projects: Vec<Project>,
    sections: Vec<Section>,
    labels: Vec<Label>,
    tasks: Vec<Task>,
    filters: Vec<Filter>,
    view_options: BTreeMap<String, ViewOptions>,
    collapsed: BTreeSet<String>,
    unsent_deletes: BTreeMap<String, Vec<String>>,
    profile: Profile,
    daily_goal: u32,
    last_synced_at: Option<DateTime<Local>>,
    appearance: Option<String>,
    prefs: crate::prefs::Prefs,
}

const DEFAULT_DAILY_GOAL: u32 = 5;

fn this_month() -> NaiveDate {
    let today = Local::now().date_naive();
    today.with_day(1).unwrap_or(today)
}

/// What the list opened by V, L or Y sets, and on which tasks.
#[derive(Debug, Clone, PartialEq)]
pub enum Picker {
    Move(Vec<String>),
    Label(Vec<String>),
    Priority(Vec<String>),
}

/// Reactive application state stored as `Copy` NSH signals on the engine thread.
#[derive(Clone, Copy)]
pub struct AppState {
    /// Owns the app's tasks and timers.
    root: Stored<Owner>,
    pub config: Signal<AppConfig>,
    pub auth_checked: Signal<bool>,
    pub token: Signal<Option<String>>,
    pub auth_input: Signal<String>,
    pub auth_busy: Signal<bool>,
    pub auth_error: Signal<Option<String>>,

    pub appearance_mode: Signal<AppearanceMode>,
    pub projects: Signal<Vec<Project>>,
    pub sections: Signal<Vec<Section>>,
    pub labels: Signal<Vec<Label>>,
    pub tasks: Signal<Vec<Task>>,
    pub active_view: Signal<ActiveView>,
    pub search_query: Signal<String>,
    pub syncing: Signal<bool>,
    pub rescheduling: Signal<bool>,
    pub last_synced_at: Signal<Option<DateTime<Local>>>,
    pub error_banner: Signal<Option<String>>,

    pub quick_add_content: Signal<String>,
    pub quick_add_description: Signal<String>,
    pub quick_add_due: Signal<String>,
    pub quick_add_deadline: Signal<String>,
    pub quick_add_labels: Signal<String>,
    pub quick_add_priority: Signal<u8>,
    pub quick_add_project_id: Signal<Option<String>>,
    pub quick_add_section_id: Signal<Option<String>>,
    pub quick_add_busy: Signal<bool>,
    pub quick_add_expanded: Signal<bool>,
    /// Words that look like a date stay in the name.
    pub quick_add_plain: Signal<bool>,
    /// The new task goes to the top of its list.
    pub quick_add_on_top: Signal<bool>,
    pub quick_add_modal_open: Signal<bool>,
    pub inline_add_open: Signal<bool>,
    /// The group whose end the inline editor is at, and where that puts a task.
    pub inline_at: Signal<(String, Place)>,
    /// The field that searches the view on screen is shown.
    pub find_open: Signal<bool>,

    // Chrome / layout state
    pub sidebar_collapsed: Signal<bool>,
    /// The window is narrow, and the sidebar covers the list when it is open.
    narrow: Memo<bool>,
    pub sidebar_over: Signal<bool>,
    pub prefs: Signal<crate::prefs::Prefs>,
    pub settings_page: Signal<SettingsPage>,
    pub settings_query: Signal<String>,
    pub settings_error: Signal<Option<String>>,
    /// Once they are read from the server.
    pub account_settings: Signal<Option<crate::api::AccountSettings>>,
    pub notify_permission: Signal<Option<NotificationPermission>>,
    /// Whether the last test reminder was shown.
    pub reminder_tested: Signal<Option<bool>>,
    pub at_login: Signal<bool>,
    reminded_until: Signal<DateTime<Local>>,
    pub performance_open: Signal<bool>,
    pub usage: Signal<Vec<crate::usage::Sample>>,
    pub sync_took: Signal<Option<Duration>>,
    pub favorites_expanded: Signal<bool>,
    pub projects_expanded: Signal<bool>,
    pub labels_expanded: Signal<bool>,
    pub view_menu_open: Signal<bool>,
    /// Display options by [`ActiveView::key`].
    pub view_options: Signal<BTreeMap<String, ViewOptions>>,
    /// Folded tasks and projects.
    pub collapsed: Signal<BTreeSet<String>>,
    /// The first day Upcoming shows.
    pub upcoming_from: Signal<String>,
    /// The first of the seven days to jump to above Upcoming.
    pub week_from: Signal<String>,
    /// The first day of the month the calendar shows.
    pub calendar_month: Signal<NaiveDate>,

    pub filters: Signal<Vec<Filter>>,
    pub editor: Signal<Option<Editor>>,
    pub editor_name: Signal<String>,
    pub editor_query: Signal<String>,
    pub editor_color: Signal<String>,
    pub date_text: Signal<String>,
    pub date_target: Signal<Option<DateTarget>>,

    // Selection and keyboard
    pub selection: Signal<BTreeSet<String>>,
    pub cursor: Signal<Option<String>>,
    /// Where in the list the cursor last was, for when its task is gone.
    pub cursor_at: Signal<usize>,
    /// The first key of a two-key shortcut, such as "g" then "i".
    pub leader: Signal<Option<char>>,
    pub picker: Signal<Option<Picker>>,
    /// The last sync did not reach the server.
    pub offline: Signal<bool>,
    /// The views visited, and which of them is open.
    pub history: Signal<(Vec<ActiveView>, usize)>,
    pub profile: Signal<Profile>,
    /// The group a dragged task is over.
    pub drop_hint: Signal<Option<String>>,

    /// Server writes under way, and how many there were in all.
    pub writes: Signal<(u32, u64)>,
    /// Tasks deleted here that the server still has.
    pub pending_deletes: Signal<BTreeSet<String>>,
    /// The same by the task that was deleted, with all that went with it. Kept in the cache, so
    /// that quitting before the server heard of it does not bring the tasks back.
    pub unsent_deletes: Signal<BTreeMap<String, Vec<String>>>,
    /// Those of an earlier run, which the next sync sends.
    pub resumed_deletes: Signal<BTreeMap<String, Vec<String>>>,
    pub daily_goal: Signal<u32>,

    // Command Palette (Cmd+K)
    pub command_palette_open: Signal<bool>,
    pub command_query: Signal<String>,
    pub command_input_ref: ElementRef,

    // Create/Edit Project modal, Create/Edit Section inline, Shortcuts & About modal
    pub create_project_open: Signal<bool>,
    pub edit_project_id_modal: Signal<Option<String>>,
    pub about_open: Signal<bool>,
    pub settings_open: Signal<bool>,
    pub shortcuts_open: Signal<bool>,
    pub new_project_name: Signal<String>,
    pub new_project_color: Signal<String>,
    pub new_project_parent: Signal<Option<String>>,
    pub new_project_favorite: Signal<bool>,
    pub new_project_busy: Signal<bool>,
    pub new_section_open: Signal<bool>,
    pub new_section_name: Signal<String>,
    pub new_section_busy: Signal<bool>,
    pub editing_section_id: Signal<Option<String>>,
    pub editing_section_name: Signal<String>,

    // Completed history view
    pub completed_tasks: Signal<Vec<Task>>,
    pub completed_loading: Signal<bool>,

    // Inspector sub-tasks & comments
    pub inspector_comments: Signal<Vec<Comment>>,
    pub comments_loading: Signal<bool>,
    pub new_comment_text: Signal<String>,
    pub comment_busy: Signal<bool>,
    pub new_subtask_text: Signal<String>,
    pub subtask_busy: Signal<bool>,
    /// The completed sub-tasks of the open task, and whether they show.
    pub done_children: Signal<Vec<Task>>,
    pub done_children_hidden: Signal<bool>,
    /// The deadline is being typed, though there is none yet.
    pub deadline_open: Signal<bool>,

    // Task detail inspector / editor state
    pub selected_task_id: Signal<Option<String>>,
    pub edit_content: Signal<String>,
    pub edit_description: Signal<String>,
    pub edit_due: Signal<String>,
    pub edit_deadline: Signal<String>,
    pub edit_labels: Signal<String>,
    pub edit_priority: Signal<u8>,
    pub edit_project_id: Signal<String>,
    pub edit_section_id: Signal<Option<String>>,
    /// The open task as the fields above last matched it.
    pub edit_base: Signal<Form>,
    /// Counts what is typed, so that only the last pause saves.
    pub edit_count: Signal<u64>,
    /// What could not be saved, by task: shown again when the task is opened.
    pub unsaved: Signal<BTreeMap<String, Form>>,
    /// Comments typed but not sent, by task.
    pub comment_drafts: Signal<BTreeMap<String, String>>,

    // Undo toast state
    pub undo_counter: Signal<u64>,
    pub undo_toast: Signal<Option<UndoToast>>,

    // Input focus handles for keyboard shortcuts
    pub quick_add_ref: ElementRef,
    pub search_ref: ElementRef,
    pub comment_ref: ElementRef,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            root: stored(Owner::current()),
            config: signal(config::current()),
            auth_checked: signal(false),
            token: signal(None),
            auth_input: signal(String::new()),
            auth_busy: signal(false),
            auth_error: signal(None),

            appearance_mode: signal(AppearanceMode::System),
            projects: signal(Vec::new()),
            sections: signal(Vec::new()),
            labels: signal(Vec::new()),
            tasks: signal(Vec::new()),
            active_view: signal(ActiveView::Today),
            search_query: signal(String::new()),
            syncing: signal(false),
            rescheduling: signal(false),
            last_synced_at: signal(None),
            error_banner: signal(None),

            quick_add_content: signal(String::new()),
            quick_add_description: signal(String::new()),
            quick_add_due: signal(String::new()),
            quick_add_deadline: signal(String::new()),
            quick_add_labels: signal(String::new()),
            quick_add_priority: signal(1_u8),
            quick_add_project_id: signal(None),
            quick_add_section_id: signal(None),
            quick_add_busy: signal(false),
            quick_add_expanded: signal(false),
            quick_add_plain: signal(false),
            quick_add_on_top: signal(false),
            quick_add_modal_open: signal(false),
            inline_add_open: signal(false),
            inline_at: signal((String::new(), Place::Nowhere)),
            find_open: signal(false),

            sidebar_collapsed: signal(false),
            narrow: computed(settings::is_narrow),
            sidebar_over: signal(false),
            prefs: signal(crate::prefs::Prefs::default()),
            settings_page: signal(SettingsPage::Account),
            settings_query: signal(String::new()),
            settings_error: signal(None),
            account_settings: signal(None),
            notify_permission: signal(None),
            reminder_tested: signal(None),
            at_login: signal(false),
            reminded_until: signal(Local::now()),
            performance_open: signal(false),
            usage: signal(Vec::new()),
            sync_took: signal(None),
            favorites_expanded: signal(true),
            projects_expanded: signal(true),
            labels_expanded: signal(true),
            view_menu_open: signal(false),
            view_options: signal(BTreeMap::new()),
            collapsed: signal(BTreeSet::new()),
            upcoming_from: signal(today_ymd()),
            week_from: signal(today_ymd()),
            calendar_month: signal(this_month()),

            filters: signal(Vec::new()),
            editor: signal(None),
            editor_name: signal(String::new()),
            editor_query: signal(String::new()),
            editor_color: signal(String::new()),
            date_text: signal(String::new()),
            date_target: signal(None),

            selection: signal(BTreeSet::new()),
            cursor: signal(None),
            cursor_at: signal(0),
            leader: signal(None),
            picker: signal(None),
            offline: signal(false),
            history: signal((vec![ActiveView::Today], 0)),
            profile: signal(Profile::default()),
            drop_hint: signal(None),

            writes: signal((0, 0)),
            pending_deletes: signal(BTreeSet::new()),
            unsent_deletes: signal(BTreeMap::new()),
            resumed_deletes: signal(BTreeMap::new()),
            daily_goal: signal(DEFAULT_DAILY_GOAL),

            command_palette_open: signal(false),
            command_query: signal(String::new()),
            command_input_ref: element_ref(),

            create_project_open: signal(false),
            edit_project_id_modal: signal(None),
            about_open: signal(false),
            settings_open: signal(false),
            shortcuts_open: signal(false),
            new_project_name: signal(String::new()),
            new_project_color: signal("charcoal".to_owned()),
            new_project_parent: signal(None),
            new_project_favorite: signal(false),
            new_project_busy: signal(false),
            new_section_open: signal(false),
            new_section_name: signal(String::new()),
            new_section_busy: signal(false),
            editing_section_id: signal(None),
            editing_section_name: signal(String::new()),

            completed_tasks: signal(Vec::new()),
            completed_loading: signal(false),

            inspector_comments: signal(Vec::new()),
            comments_loading: signal(false),
            new_comment_text: signal(String::new()),
            comment_busy: signal(false),
            new_subtask_text: signal(String::new()),
            subtask_busy: signal(false),
            done_children: signal(Vec::new()),
            done_children_hidden: signal(false),
            deadline_open: signal(false),

            selected_task_id: signal(None),
            edit_content: signal(String::new()),
            edit_description: signal(String::new()),
            edit_due: signal(String::new()),
            edit_deadline: signal(String::new()),
            edit_labels: signal(String::new()),
            edit_priority: signal(1_u8),
            edit_project_id: signal(String::new()),
            edit_section_id: signal(None),
            edit_base: signal(Form::default()),
            edit_count: signal(0),
            unsaved: signal(BTreeMap::new()),
            comment_drafts: signal(BTreeMap::new()),

            undo_counter: signal(0_u64),
            undo_toast: signal(None),

            quick_add_ref: element_ref(),
            search_ref: element_ref(),
            comment_ref: element_ref(),
        }
    }

    /// Runs `task` until the app ends. A plain `spawn` would end with the element whose press
    /// started it, such as the row of the task that press just completed.
    fn spawn(self, task: impl Future<Output = ()> + 'static) {
        self.root.with(|owner| owner.run(|| drop(spawn(task))));
    }

    /// Like [`Self::spawn`], for a timer.
    pub fn later(self, delay: Duration, run: impl FnOnce() + 'static) {
        self.root.with(|owner| owner.run(|| drop(set_timeout(delay, run))));
    }

    fn client_for(self, token: &str) -> TodoistClient {
        TodoistClient::with_base_url(token, self.config.get_untracked().base_url)
    }

    /// The API client, once signed in.
    pub fn client(self) -> Option<TodoistClient> {
        let token = self.token.get_untracked()?;
        Some(self.client_for(&token))
    }

    /// Runs `write` on the cache off the UI thread. A cache that fails only costs a slower start.
    async fn with_cache(self, write: impl FnOnce(&mut Cache) + Send + 'static) {
        let config = self.config.get_untracked();
        let _ = run_blocking(move || {
            if let Ok(mut cache) = config.open_cache() {
                write(&mut cache);
            }
        })
        .await;
    }

    pub fn animate_ui() {
        use nsh_core::element::{LayoutAnimation, LayoutCurve, LayoutTransition};
        animate_layout(LayoutAnimation {
            create: Some(LayoutTransition::new(LayoutCurve::EaseOut, 180.0)),
            update: Some(LayoutTransition::new(LayoutCurve::EaseOut, 200.0)),
            delete: Some(LayoutTransition::new(LayoutCurve::EaseOut, 140.0)),
        });
    }

    pub fn toggle_sidebar(self) {
        Self::animate_ui();
        let shown = if self.narrow.get_untracked() { self.sidebar_over } else { self.sidebar_collapsed };
        shown.update(|v| *v = !*v);
    }

    pub fn open_command_palette(self) {
        Self::animate_ui();
        batch(|| {
            self.view_menu_open.set(false);
            self.command_query.set(String::new());
            self.command_palette_open.set(true);
        });
    }

    pub fn close_command_palette(self) {
        Self::animate_ui();
        batch(|| {
            self.command_palette_open.set(false);
            self.command_query.set(String::new());
        });
    }

    /// Opens the project dialog, for a sub-project when `parent` is given.
    pub fn open_create_project(self, parent: Option<String>) {
        Self::animate_ui();
        batch(|| {
            self.edit_project_id_modal.set(None);
            self.new_project_name.set(String::new());
            self.new_project_color.set("charcoal".to_owned());
            self.new_project_favorite.set(false);
            self.new_project_parent.set(parent);
            self.create_project_open.set(true);
        });
    }

    pub fn open_edit_project(self, project: Project) {
        Self::animate_ui();
        batch(|| {
            self.edit_project_id_modal.set(Some(project.id));
            self.new_project_parent.set(None);
            self.new_project_name.set(project.name);
            self.new_project_color
                .set(project.color.unwrap_or_else(|| "charcoal".to_owned()));
            self.new_project_favorite.set(project.is_favorite);
            self.create_project_open.set(true);
        });
    }

    pub fn close_create_project(self) {
        Self::animate_ui();
        batch(|| {
            self.create_project_open.set(false);
            self.edit_project_id_modal.set(None);
        });
    }

    pub fn open_about(self) {
        Self::animate_ui();
        batch(|| {
            self.view_menu_open.set(false);
            self.about_open.set(true);
        });
    }

    pub fn close_about(self) {
        Self::animate_ui();
        self.about_open.set(false);
    }

    pub fn open_shortcuts(self) {
        Self::animate_ui();
        batch(|| {
            self.view_menu_open.set(false);
            self.shortcuts_open.set(true);
        });
    }

    pub fn close_shortcuts(self) {
        Self::animate_ui();
        self.shortcuts_open.set(false);
    }

    pub fn toggle_view_menu(self) {
        Self::animate_ui();
        self.view_menu_open.update(|v| *v = !*v);
    }

    pub fn close_view_menu(self) {
        self.view_menu_open.set(false);
    }

    pub fn toggle_layout(self) {
        if self.active_view.get_untracked().is_task_list() {
            self.set_options(|o| {
                o.layout = match o.layout {
                    Layout::List => Layout::Board,
                    Layout::Board => Layout::Calendar,
                    Layout::Calendar => Layout::List,
                };
            });
        }
    }

    pub fn set_view(self, view: ActiveView) {
        self.history.update(|(views, at)| {
            if views.get(*at) != Some(&view) {
                views.truncate(*at + 1);
                views.push(view.clone());
                // Far enough back for anyone.
                if views.len() > 50 {
                    views.remove(0);
                }
                *at = views.len() - 1;
            }
        });
        self.show_view(view);
    }

    /// Goes back (-1) or forward (1) through the views visited.
    pub fn travel(self, by: isize) {
        let (views, at) = self.history.get_untracked();
        let Some(to) = at.checked_add_signed(by).filter(|to| *to < views.len()) else { return };
        let view = views[to].clone();
        self.history.set((views, to));
        self.show_view(view);
    }

    fn show_view(self, view: ActiveView) {
        if self.selected_task_id.get_untracked().is_some() {
            self.close_inspector();
        }
        Self::animate_ui();
        let is_completed = view == ActiveView::Completed;
        batch(|| {
            self.active_view.set(view);
            self.view_menu_open.set(false);
            self.sidebar_over.set(false);
            self.new_section_open.set(false);
            self.editing_section_id.set(None);
            self.upcoming_from.set(today_ymd());
            self.week_from.set(today_ymd());
            self.search_query.set(String::new());
            self.find_open.set(false);
            self.calendar_month.set(this_month());
            self.selection.set(BTreeSet::new());
            self.cursor.set(None);
            self.inline_add_open.set(false);
        });
        if is_completed || self.options().show_completed {
            self.load_completed_tasks();
        }
    }

    pub fn load_completed_tasks(self) {
        let Some(client) = self.client() else {
            return;
        };
        self.completed_loading.set(true);
        self.spawn(async move {
            let res = run_io(async move {
                client.get_completed_tasks().await
            })
            .await;
            match res {
                Ok(Ok(items)) => {
                    batch(|| {
                        self.completed_tasks.set(items);
                        self.completed_loading.set(false);
                    });
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.completed_loading.set(false);
                        self.error_banner.set(Some(err.to_string()));
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.completed_loading.set(false);
                        self.error_banner.set(Some(err));
                    });
                }
            }
        });
    }

    pub fn reopen_completed_task(self, task: Task) {
        let Some(client) = self.client() else {
            return;
        };
        let tid = task.id.clone();
        self.count_subtasks(std::slice::from_ref(&task), -1);
        self.completed_tasks.update(|list| list.retain(|t| t.id != tid));
        let mut reopened = task;
        reopened.checked = false;
        reopened.is_completed = false;
        let for_cache = reopened.clone();
        self.tasks.update(|list| list.push(reopened));
        self.spawn(async move {
            self.with_cache(move |cache| {
let _ = cache.upsert_task(&for_cache);
}).await;
            let res = run_io(async move {
                client.reopen_task(&tid).await
            })
            .await;
            if let Ok(Err(err)) | Err(err) = res.map(|r| r.map_err(|e| e.to_string())) {
                self.error_banner.set(Some(err));
            }
        });
    }

    pub fn create_project(self) {
        if self.new_project_busy.get_untracked() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        let name = self.new_project_name.get_untracked().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let color = self.new_project_color.get_untracked();
        let is_favorite = self.new_project_favorite.get_untracked();
        let edit_id = self.edit_project_id_modal.get_untracked();
        let parent_id = self.new_project_parent.get_untracked();
        self.new_project_busy.set(true);

        if let Some(pid) = edit_id {
            self.spawn(async move {
                let req = UpdateProjectRequest {
                    name: Some(name),
                    color: Some(color),
                    is_favorite: Some(is_favorite),
                    view_style: None,
                };
                let pid_call = pid.clone();
                let res = run_io(async move {
                    client.update_project(&pid_call, &req).await
                })
                .await;
                match res {
                    Ok(Ok(updated)) => {
                        Self::animate_ui();
                        batch(|| {
                            self.projects.update(|list| {
                                if let Some(slot) = list.iter_mut().find(|p| p.id == pid) {
                                    *slot = updated;
                                }
                            });
                            self.new_project_busy.set(false);
                            self.create_project_open.set(false);
                            self.edit_project_id_modal.set(None);
                            self.new_project_name.set(String::new());
                        });
                    }
                    Ok(Err(err)) => {
                        batch(|| {
                            self.new_project_busy.set(false);
                            self.error_banner.set(Some(err.to_string()));
                        });
                    }
                    Err(err) => {
                        batch(|| {
                            self.new_project_busy.set(false);
                            self.error_banner.set(Some(err));
                        });
                    }
                }
            });
            return;
        }

        self.spawn(async move {
            let req = CreateProjectRequest {
                name,
                color: Some(color),
                view_style: Some("list".to_owned()),
                is_favorite: Some(is_favorite),
                parent_id,
            };
            let res = run_io(async move {
                client.create_project(&req).await
            })
            .await;
            match res {
                Ok(Ok(proj)) => {
                    let pid = proj.id.clone();
                    Self::animate_ui();
                    batch(|| {
                        self.projects.update(|list| list.push(proj));
                        self.new_project_busy.set(false);
                        self.create_project_open.set(false);
                        self.new_project_name.set(String::new());
                        self.set_view(ActiveView::Project(pid));
                    });
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.new_project_busy.set(false);
                        self.error_banner.set(Some(err.to_string()));
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.new_project_busy.set(false);
                        self.error_banner.set(Some(err));
                    });
                }
            }
        });
    }

    pub fn toggle_project_favorite(self, project_id: String) {
        let Some(client) = self.client() else {
            return;
        };
        let Some(orig) = self
            .projects
            .get_untracked()
            .into_iter()
            .find(|p| p.id == project_id)
        else {
            return;
        };
        let next_fav = !orig.is_favorite;
        Self::animate_ui();
        self.projects.update(|list| {
            if let Some(slot) = list.iter_mut().find(|p| p.id == project_id) {
                slot.is_favorite = next_fav;
            }
        });
        self.spawn(async move {
            let req = UpdateProjectRequest {
                is_favorite: Some(next_fav),
                ..Default::default()
            };
            let pid = project_id.clone();
            let res = run_io(async move {
                client.update_project(&pid, &req).await
            })
            .await;
            if let Ok(Err(err)) | Err(err) = res.map(|r| r.map_err(|e| e.to_string())) {
                self.projects.update(|list| {
                    if let Some(slot) = list.iter_mut().find(|p| p.id == project_id) {
                        slot.is_favorite = orig.is_favorite;
                    }
                });
                self.error_banner.set(Some(err));
            }
        });
    }

    pub fn confirm_delete_project(self, project: Project) {
        if project.is_inbox_project {
            return;
        }
        let pname = project.name.clone();
        let pid = project.id.clone();
        self.spawn(async move {
            let res = alert_dialog()
                .title(format!("Delete \"{pname}\"?"))
                .description("This permanently deletes the project and all of its tasks in Todoist.")
                .cancel("Cancel", "Cancel")
                .destructive("delete", "Delete")
                .show()
                .await;
            if let Ok(answer) = res
                && answer.action.as_deref() == Some("delete") {
                    self.delete_project(pid);
                }
        });
    }

    pub fn delete_project(self, project_id: String) {
        let Some(client) = self.client() else {
            return;
        };
        let prev_projects = self.projects.get_untracked();
        let prev_tasks = self.tasks.get_untracked();
        Self::animate_ui();
        batch(|| {
            self.projects.update(|list| list.retain(|p| p.id != project_id));
            self.tasks.update(|list| list.retain(|t| t.project_id != project_id));
            if self.active_view.get_untracked() == ActiveView::Project(project_id.clone()) {
                self.set_view(ActiveView::Today);
            }
        });
        self.spawn(async move {
            let pid = project_id.clone();
            let res = run_io(async move {
                client.delete_project(&pid).await
            })
            .await;
            if let Ok(Err(err)) | Err(err) = res.map(|r| r.map_err(|e| e.to_string())) {
                batch(|| {
                    self.projects.set(prev_projects);
                    self.tasks.set(prev_tasks);
                    self.error_banner.set(Some(err));
                });
            }
        });
    }

    pub fn save_section_rename(self) {
        let Some(sid) = self.editing_section_id.get_untracked() else {
            return;
        };
        let name = self.editing_section_name.get_untracked().trim().to_owned();
        if name.is_empty() {
            self.editing_section_id.set(None);
            return;
        }
        let Some(client) = self.client() else {
            self.editing_section_id.set(None);
            return;
        };
        let old_name = self
            .sections
            .get_untracked()
            .into_iter()
            .find(|s| s.id == sid)
            .map(|s| s.name);
        batch(|| {
            self.editing_section_id.set(None);
            self.sections.update(|list| {
                if let Some(s) = list.iter_mut().find(|x| x.id == sid) {
                    s.name = name.clone();
                }
            });
        });
        self.spawn(async move {
            let req = UpdateSectionRequest { name };
            let sid_call = sid.clone();
            let res = run_io(async move {
                client.update_section(&sid_call, &req).await
            })
            .await;
            if let Ok(Err(err)) | Err(err) = res.map(|r| r.map_err(|e| e.to_string())) {
                if let Some(prev) = old_name {
                    self.sections.update(|list| {
                        if let Some(s) = list.iter_mut().find(|x| x.id == sid) {
                            s.name = prev;
                        }
                    });
                }
                self.error_banner.set(Some(err));
            }
        });
    }

    pub fn confirm_delete_section(self, section: Section) {
        let sname = section.name.clone();
        let sid = section.id.clone();
        self.spawn(async move {
            let res = alert_dialog()
                .title(format!("Delete section \"{sname}\"?"))
                .description("Tasks inside this section will also be removed in Todoist.")
                .cancel("Cancel", "Cancel")
                .destructive("delete", "Delete")
                .show()
                .await;
            if let Ok(answer) = res
                && answer.action.as_deref() == Some("delete") {
                    self.delete_section(sid);
                }
        });
    }

    pub fn delete_section(self, section_id: String) {
        let Some(client) = self.client() else {
            return;
        };
        let prev_sections = self.sections.get_untracked();
        let prev_tasks = self.tasks.get_untracked();
        Self::animate_ui();
        batch(|| {
            self.sections.update(|list| list.retain(|s| s.id != section_id));
            self.tasks.update(|list| {
                list.retain(|t| t.section_id.as_deref() != Some(section_id.as_str()))
            });
        });
        self.spawn(async move {
            let sid = section_id.clone();
            let res = run_io(async move {
                client.delete_section(&sid).await
            })
            .await;
            if let Ok(Err(err)) | Err(err) = res.map(|r| r.map_err(|e| e.to_string())) {
                batch(|| {
                    self.sections.set(prev_sections);
                    self.tasks.set(prev_tasks);
                    self.error_banner.set(Some(err));
                });
            }
        });
    }

    pub fn delete_comment(self, comment_id: String) {
        let Some(client) = self.client() else {
            return;
        };
        let prev = self.inspector_comments.get_untracked();
        self.inspector_comments
            .update(|list| list.retain(|c| c.id != comment_id));
        self.spawn(async move {
            let cid = comment_id.clone();
            let res = run_io(async move {
                client.delete_comment(&cid).await
            })
            .await;
            if let Ok(Err(err)) | Err(err) = res.map(|r| r.map_err(|e| e.to_string())) {
                batch(|| {
                    self.inspector_comments.set(prev);
                    self.error_banner.set(Some(err));
                });
            }
        });
    }

    pub fn duplicate_task(self, task: Task) {
        let Some(client) = self.client() else {
            return;
        };
        let req = CreateTaskRequest {
            content: task.content.clone(),
            description: (!task.description.is_empty()).then_some(task.description.clone()),
            project_id: Some(task.project_id.clone()),
            section_id: task.section_id.clone(),
            parent_id: task.parent_id.clone(),
            labels: (!task.labels.is_empty()).then_some(task.labels.clone()),
            due_string: task.due.as_ref().map(|d| {
                if !d.string.is_empty() {
                    d.string.clone()
                } else {
                    d.date.clone()
                }
            }),
            deadline_date: task.deadline.as_ref().map(|d| d.date.clone()),
            priority: Some(task.priority.clamp(1, 4)),
            duration: task.duration.as_ref().map(|d| d.amount),
            duration_unit: task.duration.as_ref().map(|d| d.unit.clone()),
        };
        self.spawn(async move {
            let res = run_io(async move {
                client.create_task(&req).await
            })
            .await;
            match res {
                Ok(Ok(created)) => {
                    let for_cache = created.clone();
                    self.with_cache(move |cache| {
let _ = cache.upsert_task(&for_cache);
}).await;
                    Self::animate_ui();
                    self.tasks.update(|list| list.push(created));
                }
                Ok(Err(err)) => self.error_banner.set(Some(err.to_string())),
                Err(err) => self.error_banner.set(Some(err)),
            }
        });
    }

    /// Opens the field for a new section, where the view has sections.
    pub fn open_new_section(self) {
        if untracked(move || self.section_project()).is_some() {
            self.new_section_open.set(true);
        }
    }

    pub fn create_section(self) {
        if self.new_section_busy.get_untracked() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        let Some(project_id) = untracked(move || self.section_project()) else {
            return;
        };
        let name = self.new_section_name.get_untracked().trim().to_owned();
        if name.is_empty() {
            return;
        }
        self.new_section_busy.set(true);
        self.spawn(async move {
            let req = CreateSectionRequest { name, project_id };
            match self.write(async move { client.create_section(&req).await }).await {
                Ok(mut section) => {
                    // The answer may leave its place out: a new one goes last.
                    let last = self.sections.with_untracked(|list| {
                        let here = list.iter().filter(|s| s.project_id == section.project_id);
                        here.map(|s| s.section_order).max()
                    });
                    if let Some(last) = last {
                        section.section_order = section.section_order.max(last.saturating_add(1));
                    }
                    Self::animate_ui();
                    batch(|| {
                        self.sections.update(|list| list.push(section));
                        self.new_section_name.set(String::new());
                        self.new_section_open.set(false);
                        self.new_section_busy.set(false);
                    });
                    let sections = self.sections.get_untracked();
                    self.with_cache(move |cache| {
                        let _ = cache.replace_sections(&sections);
                    })
                    .await;
                }
                Err(err) => batch(|| {
                    self.new_section_busy.set(false);
                    self.error_banner.set(Some(format!("Couldn't add the section: {err}")));
                }),
            }
        });
    }

    pub fn load_comments(self, task_id: String) {
        let Some(client) = self.client() else {
            return;
        };
        let expected_id = task_id.clone();
        batch(|| {
            self.inspector_comments.set(Vec::new());
            self.comments_loading.set(true);
        });
        self.spawn(async move {
            let res = run_io(async move {
                client.get_comments(&task_id).await
            })
            .await;
            if self.selected_task_id.get_untracked().as_deref() != Some(expected_id.as_str()) {
                return;
            }
            match res {
                Ok(Ok(comments)) => {
                    batch(|| {
                        self.inspector_comments.set(comments);
                        self.comments_loading.set(false);
                    });
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.comments_loading.set(false);
                        self.error_banner.set(Some(err.to_string()));
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.comments_loading.set(false);
                        self.error_banner.set(Some(err));
                    });
                }
            }
        });
    }

    pub fn post_comment(self) {
        if self.comment_busy.get_untracked() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        let Some(task_id) = self.selected_task_id.get_untracked() else {
            return;
        };
        let content = self.new_comment_text.get_untracked().trim().to_owned();
        if content.is_empty() {
            return;
        }
        self.comment_busy.set(true);
        self.spawn(async move {
            let req = CreateCommentRequest { task_id, content };
            let res = run_io(async move {
                client.create_comment(&req).await
            })
            .await;
            match res {
                Ok(Ok(comment)) => {
                    batch(|| {
                        self.inspector_comments.update(|list| list.push(comment));
                        self.new_comment_text.set(String::new());
                        self.comment_busy.set(false);
                    });
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.comment_busy.set(false);
                        self.error_banner.set(Some(err.to_string()));
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.comment_busy.set(false);
                        self.error_banner.set(Some(err));
                    });
                }
            }
        });
    }

    pub fn add_subtask(self) {
        if self.subtask_busy.get_untracked() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        let Some(parent_id) = self.selected_task_id.get_untracked() else {
            return;
        };
        let content = self.new_subtask_text.get_untracked().trim().to_owned();
        if content.is_empty() {
            return;
        }
        let project_id = self.edit_project_id.get_untracked();
        self.subtask_busy.set(true);
        self.spawn(async move {
            let req = CreateTaskRequest {
                content,
                project_id: (!project_id.is_empty()).then_some(project_id),
                parent_id: Some(parent_id),
                ..Default::default()
            };
            let res = run_io(async move {
                client.create_task(&req).await
            })
            .await;
            match res {
                Ok(Ok(created)) => {
                    let for_cache = created.clone();
                    self.with_cache(move |cache| {
let _ = cache.upsert_task(&for_cache);
}).await;
                    batch(|| {
                        self.tasks.update(|list| list.push(created));
                        self.new_subtask_text.set(String::new());
                        self.subtask_busy.set(false);
                    });
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.subtask_busy.set(false);
                        self.error_banner.set(Some(err.to_string()));
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.subtask_busy.set(false);
                        self.error_banner.set(Some(err));
                    });
                }
            }
        });
    }

    pub fn reset_quick_add_draft(self) {
        batch(|| {
            self.quick_add_content.set(String::new());
            self.quick_add_description.set(String::new());
            self.quick_add_deadline.set(String::new());
            self.quick_add_expanded.set(false);
            self.quick_add_plain.set(false);
            self.quick_add_on_top.set(false);
        });
        // The next task goes where the last one went.
        let inline = self.inline_add_open.get_untracked();
        self.draft_for(&if inline { self.inline_at.get_untracked().1 } else { Place::Nowhere });
    }

    pub fn open_quick_add_modal(self) {
        self.open_quick_add_at(&Place::Nowhere);
    }

    /// Whether something is typed in Quick Add that is not added yet.
    fn has_draft(self) -> bool {
        !self.quick_add_content.get_untracked().trim().is_empty()
            || !self.quick_add_description.get_untracked().trim().is_empty()
    }

    /// Starts a new draft at `place`, or goes on with the one there is.
    fn draft_at(self, place: &Place) {
        if !self.has_draft() {
            self.reset_quick_add_draft();
            self.draft_for(place);
        } else if *place != Place::Nowhere {
            self.draft_for(place);
        }
    }

    pub fn open_quick_add_at(self, place: &Place) {
        if self.quick_add_modal_open.get_untracked() {
            return;
        }
        Self::animate_ui();
        batch(|| {
            self.inline_add_open.set(false);
            self.draft_at(place);
            self.quick_add_modal_open.set(true);
        });
    }

    /// Closes Quick Add. What is typed stays for the next time; Cancel drops it.
    pub fn close_quick_add_modal(self) {
        Self::animate_ui();
        self.quick_add_modal_open.set(false);
    }

    /// The project whose sections are on screen.
    pub fn section_project(self) -> Option<String> {
        if self.options().group_by != crate::lists::GroupBy::Default {
            return None;
        }
        match self.active_view.get() {
            ActiveView::Project(id) => Some(id),
            ActiveView::Inbox => inbox_project_id(&self.projects.get()).map(str::to_owned),
            _ => None,
        }
    }

    /// Whether every group that takes tasks has its own "Add task". Otherwise the list has one.
    pub fn adds_per_group(self) -> bool {
        self.options().layout == Layout::Board
            || self.active_view.get() == ActiveView::Upcoming
            || self.section_project().is_some()
    }

    /// Opens the inline editor where a new task most likely goes, or Quick Add where it has no room.
    pub fn open_inline_add(self) {
        let view = self.active_view.get_untracked();
        if !view.is_task_list()
            || matches!(view, ActiveView::Query(_))
            || self.options().layout == Layout::Calendar
        {
            return self.open_quick_add_modal();
        }
        if !self.adds_per_group() {
            return self.open_inline_add_at("", &Place::Nowhere);
        }
        let today = Place::Day(today_ymd());
        let folded = self.collapsed.get_untracked();
        let groups = self.groups();
        let mut open = groups.iter().filter(|g| g.place != Place::Nowhere && !folded.contains(&g.id));
        match groups.iter().find(|g| g.place == today).or_else(|| open.next()) {
            Some(group) => self.open_inline_add_at(&group.id, &group.place),
            None => self.open_quick_add_modal(),
        }
    }

    pub fn open_inline_add_at(self, group: &str, place: &Place) {
        Self::animate_ui();
        batch(|| {
            self.quick_add_modal_open.set(false);
            self.draft_at(place);
            self.inline_at.set((group.to_owned(), place.clone()));
            self.inline_add_open.set(true);
        });
    }

    /// Shows the field that searches this view, and puts the caret in it.
    pub fn open_find(self) {
        if !self.active_view.get_untracked().is_task_list() {
            self.open_command_palette();
        } else if self.find_open.get_untracked() {
            self.search_ref.focus();
        } else {
            self.find_open.set(true);
        }
    }

    pub fn close_find(self) {
        batch(|| {
            self.search_query.set(String::new());
            self.find_open.set(false);
        });
    }

    pub fn close_inline_add(self) {
        Self::animate_ui();
        self.inline_add_open.set(false);
    }

    /// Closes the inline editor if nothing is typed in it.
    pub fn close_empty_inline_add(self) {
        if self.inline_add_open.get_untracked() && !self.has_draft() {
            self.close_inline_add();
        }
    }

    pub fn cancel_quick_add(self) {
        Self::animate_ui();
        batch(|| {
            self.quick_add_modal_open.set(false);
            self.inline_add_open.set(false);
            self.reset_quick_add_draft();
        });
    }

    pub fn set_appearance(self, mode: AppearanceMode) {
        self.apply_appearance(mode);
        self.send_theme();
    }

    fn apply_appearance(self, mode: AppearanceMode) {
        self.appearance_mode.set(mode);
        set_color_scheme(mode.to_appearance());
        let val = mode.as_str().to_owned();
        self.spawn(async move {
            self.with_cache(move |cache| {
                let _ = cache.set_appearance(&val);
            })
            .await;
        });
    }

    pub fn cycle_appearance(self) {
        let next = self.appearance_mode.get_untracked().next_cycle();
        self.set_appearance(next);
    }

    /// Loads appearance preference, Keychain/env token, SQLite cache, and starts background sync.
    pub fn bootstrap(self) {
        // Keep macOS Dock badge in sync with Today + Overdue count.
        effect(move || {
            let count = self.badge_count();
            set_badge(count.min(u32::MAX as usize) as u32);
        });

        self.keep_inspector_current();
        self.finish_before_quitting();
        self.start_reminders();
        // For the Performance menu; its dialog looks more often.
        self.measure_usage();
        let _ = set_interval(Duration::from_secs(5), move || self.measure_usage());

        // Auto-sync every 3 minutes while signed in.
        let _ = set_interval(Duration::from_secs(180), move || {
            self.sync(false);
        });

        self.spawn(async move {
            let config = self.config.get_untracked();
            let tokens = config.tokens.clone();
            let cache_meta = run_blocking(move || -> Result<CacheSnapshot, String> {
                let cache = config.open_cache().map_err(|e| e.to_string())?;
                Ok(CacheSnapshot {
                    projects: cache.load_projects().map_err(|e| e.to_string())?,
                    sections: cache.load_sections().map_err(|e| e.to_string())?,
                    labels: cache.load_labels().map_err(|e| e.to_string())?,
                    tasks: cache.load_tasks().map_err(|e| e.to_string())?,
                    filters: cache.get_json("filters").ok().flatten().unwrap_or_default(),
                    view_options: cache.get_json("view_options").ok().flatten().unwrap_or_default(),
                    collapsed: cache.get_json("collapsed").ok().flatten().unwrap_or_default(),
                    unsent_deletes: cache.get_json("unsent_deletes").ok().flatten().unwrap_or_default(),
                    profile: cache.get_json("profile").ok().flatten().unwrap_or_default(),
                    daily_goal: cache.get_json("daily_goal").ok().flatten().unwrap_or(DEFAULT_DAILY_GOAL),
                    last_synced_at: cache
                        .get_last_synced_at()
                        .map_err(|e| e.to_string())?
                        .and_then(|at| at.parse().ok()),
                    appearance: cache.get_appearance().map_err(|e| e.to_string())?,
                    prefs: cache.get_json("prefs").ok().flatten().unwrap_or_default(),
                })
            })
            .await;

            if let Ok(Ok(ref snap)) = cache_meta
                && let Some(mode_str) = snap.appearance.as_deref() {
                    let mode = AppearanceMode::from_str(mode_str);
                    self.appearance_mode.set(mode);
                    set_color_scheme(mode.to_appearance());
                }

            if let Ok(Ok(ref snap)) = cache_meta {
                self.load_prefs(snap.prefs.clone());
            }

            let token_res = run_blocking(move || tokens.load()).await;
            let loaded_token = match token_res {
                Ok(Ok(tok)) => tok,
                Ok(Err(err)) => {
                    self.auth_error.set(Some(err.to_string()));
                    None
                }
                Err(err) => {
                    self.auth_error.set(Some(err));
                    None
                }
            };

            let Some(tok) = loaded_token else {
                self.auth_checked.set(true);
                return;
            };

            if let Ok(Ok(snap)) = cache_meta {
                batch(|| {
                    self.projects.set(snap.projects);
                    self.sections.set(snap.sections);
                    self.labels.set(snap.labels);
                    self.tasks.set(snap.tasks);
                    self.filters.set(snap.filters);
                    self.view_options.set(snap.view_options);
                    self.collapsed.set(snap.collapsed);
                    self.pending_deletes.set(snap.unsent_deletes.values().flatten().cloned().collect());
                    self.unsent_deletes.set(snap.unsent_deletes.clone());
                    self.resumed_deletes.set(snap.unsent_deletes);
                    self.profile.set(snap.profile);
                    self.daily_goal.set(snap.daily_goal);
                    self.last_synced_at.set(snap.last_synced_at);
                });
            }

            batch(|| {
                self.token.set(Some(tok));
                self.auth_checked.set(true);
            });

            self.sync_now();
        });
    }

    pub fn connect_token(self) {
        if self.auth_busy.get_untracked() {
            return;
        }
        let raw = self.auth_input.get_untracked().trim().to_owned();
        if raw.is_empty() {
            self.auth_error
                .set(Some("Enter your API token first.".to_owned()));
            return;
        }

        batch(|| {
            self.auth_busy.set(true);
            self.auth_error.set(None);
        });

        self.spawn(async move {
            let client = self.client_for(&raw);
            let validate_res = run_io(async move {
                client.validate_token().await
            })
            .await;

            match validate_res {
                Ok(Ok(())) => {
                    let token_to_save = raw.clone();
                    let tokens = self.config.get_untracked().tokens;
                    let save_res = run_blocking(move || tokens.save(&token_to_save)).await;
                    if let Ok(Err(err)) = save_res {
                        self.error_banner.set(Some(format!(
                            "Connected, but the token couldn't be saved to the Keychain: {err}"
                        )));
                    }

                    batch(|| {
                        self.token.set(Some(raw));
                        self.auth_input.set(String::new());
                        self.auth_error.set(None);
                        self.auth_busy.set(false);
                    });

                    self.sync_now();
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.auth_error.set(Some(err.to_string()));
                        self.auth_busy.set(false);
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.auth_error.set(Some(err));
                        self.auth_busy.set(false);
                    });
                }
            }
        });
    }

    pub fn confirm_disconnect(self) {
        self.spawn(async move {
            let res = alert_dialog()
                .title("Log out?")
                .description(
                    "The token is removed from the Keychain and the local copy of your tasks is cleared.",
                )
                .cancel("Cancel", "Cancel")
                .destructive("log-out", "Log out")
                .show()
                .await;

            if let Ok(answer) = res
                && answer.action.as_deref() == Some("log-out") {
                    self.disconnect();
                }
        });
    }

    pub fn disconnect(self) {
        self.spawn(async move {
            let config = self.config.get_untracked();
            let _ = run_blocking(move || {
                let _ = config.tokens.delete();
                if let Ok(mut cache) = config.open_cache() {
                    let _ = cache.clear_sync_data();
                }
            })
            .await;

            batch(|| {
                self.token.set(None);
                self.projects.set(Vec::new());
                self.sections.set(Vec::new());
                self.labels.set(Vec::new());
                self.tasks.set(Vec::new());
                self.filters.set(Vec::new());
                self.profile.set(Profile::default());
                self.account_settings.set(None);
                self.history.set((vec![ActiveView::Today], 0));
                self.completed_tasks.set(Vec::new());
                self.selected_task_id.set(None);
                self.unsaved.set(BTreeMap::new());
                self.comment_drafts.set(BTreeMap::new());
                self.pending_deletes.set(BTreeSet::new());
                self.unsent_deletes.set(BTreeMap::new());
                self.resumed_deletes.set(BTreeMap::new());
                self.reset_quick_add_draft();
                self.undo_toast.set(None);
                self.last_synced_at.set(None);
                self.search_query.set(String::new());
                self.error_banner.set(None);
                self.auth_error.set(None);
                self.active_view.set(ActiveView::Today);
            });
            set_badge(0);
        });
    }

    pub fn sync_now(self) {
        self.error_banner.set(None);
        self.sync_quietly();
    }

    /// Fetches everything, leaving a message on screen as it is.
    pub fn sync_quietly(self) {
        self.sync(true);
    }

    /// `report`: whether to say that the server cannot be reached. The sync that runs by itself
    /// only marks the app offline, and the next one tries again.
    fn sync(self, report: bool) {
        if self.syncing.get_untracked() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };
        self.syncing.set(true);
        let started = std::time::Instant::now();
        let writes = self.writes.get_untracked();
        let resumed = self.resumed_deletes.get_untracked();
        let roots: Vec<String> = resumed.keys().cloned().collect();

        self.spawn(async move {
            let fetched = run_io(async move {
                for id in &roots {
                    // A refusal, say of a task deleted elsewhere meanwhile, leaves nothing to do.
                    if let Err(error @ ApiError::Http(_)) = client.delete_task(id).await {
                        return Err(error);
                    }
                }
                let mut all = tokio::try_join!(
                    client.get_projects(),
                    client.get_sections(),
                    client.get_labels(),
                    client.get_filters(),
                    client.get_tasks(None),
                )?;
                let (profile, tasks) = (&mut all.3.1, &all.4);
                let counted = tasks.iter().any(|t| profile.done_subtasks.contains_key(&t.id));
                if !counted && tasks.iter().any(|t| t.parent_id.is_some()) {
                    // Nice to have: without it the tasks are still in sync.
                    if let Ok(counts) = client.count_completed_subtasks().await {
                        profile.done_subtasks = counts;
                    }
                }
                Ok(all)
            })
            .await;
            self.syncing.set(false);

            let (projects, sections, labels, (filters, profile), mut tasks) = match fetched {
                Ok(Ok(all)) => all,
                Ok(Err(ApiError::Unauthorized)) => {
                    self.error_banner.set(Some(
                        "Todoist no longer accepts this token. Log out and enter a new one."
                            .to_owned(),
                    ));
                    return;
                }
                Ok(Err(err)) => {
                    let unreachable = matches!(err, ApiError::Http(_));
                    self.offline.set(unreachable);
                    if report || !unreachable {
                        self.error_banner.set(Some(err.to_string()));
                    }
                    return;
                }
                Err(err) => return self.error_banner.set(Some(err)),
            };
            if self.offline.get_untracked() {
                self.offline.set(false);
                self.error_banner.set(None);
            }
            if !resumed.is_empty() {
                self.resumed_deletes.set(BTreeMap::new());
                self.delete_is_settled(&resumed.into_keys().collect::<Vec<_>>());
            }
            if writes.0 > 0 || self.writes.get_untracked() != writes {
                // Something was changed meanwhile, which these lists may not have.
                self.later(Duration::from_millis(400), move || self.sync_quietly());
                return;
            }
            let deleted = self.pending_deletes.get_untracked();
            tasks.retain(|t| !deleted.contains(&t.id));
            let at = Local::now();

            Self::animate_ui();
            batch(|| {
                self.projects.set(projects.clone());
                self.sections.set(sections.clone());
                self.labels.set(labels.clone());
                self.filters.set(filters.clone());
                if let Some(goal) = profile.daily_goal {
                    self.daily_goal.set(goal);
                }
                self.profile.set(profile.clone());
                self.tasks.set(tasks.clone());
                self.last_synced_at.set(Some(at));
                self.sync_took.set(Some(started.elapsed()));
            });
            self.follow_account_theme();
            self.with_cache(move |cache| {
                let _ = cache.replace_projects(&projects);
                let _ = cache.replace_sections(&sections);
                let _ = cache.replace_labels(&labels);
                let _ = cache.replace_tasks(&tasks);
                let _ = cache.set_json("filters", &filters);
                let _ = cache.set_json("profile", &profile);
                if let Some(goal) = profile.daily_goal {
                    let _ = cache.set_json("daily_goal", &goal);
                }
                let _ = cache.set_last_synced_at(&at.to_rfc3339());
            })
            .await;
        });
    }

    pub fn add_task(self) {
        if self.quick_add_busy.get_untracked() {
            return;
        }
        let Some(client) = self.client() else {
            return;
        };

        let content = self.quick_add_content.get_untracked().trim().to_owned();
        if content.is_empty() {
            return;
        }

        let projects = self.projects.get_untracked();
        let nlp = self.parse_draft(&content);
        let on_top = self.quick_add_on_top.get_untracked();
        let final_content = if nlp.clean_content.is_empty() {
            content.clone()
        } else {
            nlp.clean_content
        };
        let description_raw = self.quick_add_description.get_untracked().trim().to_owned();
        let due_input = self.quick_add_due.get_untracked();
        let deadline_input = self.quick_add_deadline.get_untracked().trim().to_owned();
        let deadline_day = crate::dates::read_day(&deadline_input);
        if nlp.deadline_date.is_none() && !deadline_input.is_empty() && deadline_day.is_none() {
            self.error_banner.set(Some(not_a_day(&deadline_input)));
            return;
        }
        let mut labels = parse_labels_csv(&self.quick_add_labels.get_untracked());
        for lbl in nlp.labels {
            if !labels.iter().any(|l| l.eq_ignore_ascii_case(&lbl)) {
                labels.push(lbl);
            }
        }
        let raw_prio = self.quick_add_priority.get_untracked();
        let priority = nlp
            .priority
            .unwrap_or_else(|| raw_prio.clamp(1, 4));
        let chosen_project = self.quick_add_project_id.get_untracked();
        // The section belongs to the chosen project; naming another one leaves it.
        let chosen_section = self
            .quick_add_section_id
            .get_untracked()
            .filter(|_| nlp.project_id.is_none() || nlp.project_id == chosen_project);
        let project_id = nlp
            .project_id
            .or(chosen_project)
            .or_else(|| inbox_project_id(&projects).map(str::to_owned));
        let section_id = nlp.section_name.as_deref().and_then(|sec_q| {
            let q = sec_q.to_lowercase();
            let pid_ref = project_id.as_deref()?;
            self.sections
                .get_untracked()
                .into_iter()
                .find(|s| {
                    !s.is_deleted
                        && !s.is_archived
                        && s.project_id == pid_ref
                        && (s.name.to_lowercase() == q
                            || s.name.to_lowercase().replace(' ', "") == q
                            || s.name.to_lowercase().starts_with(&q))
                })
                .map(|s| s.id)
        })
        .or(chosen_section);
        let due_string = nlp
            .due_string
            .or_else(|| Some(due_input.trim().to_owned()).filter(|d| !d.is_empty()));
        let deadline_date = nlp
            .deadline_date
            .or(deadline_day);

        let req = CreateTaskRequest {
            content: final_content,
            description: (!description_raw.is_empty()).then_some(description_raw),
            project_id,
            section_id,
            parent_id: None,
            labels: (!labels.is_empty()).then_some(labels),
            due_string,
            deadline_date,
            priority: Some(priority),
            duration: nlp.duration_minutes,
            duration_unit: nlp.duration_minutes.map(|_| "minute".to_owned()),
        };

        batch(|| {
            self.quick_add_busy.set(true);
            self.error_banner.set(None);
        });

        self.spawn(async move {
            let create_res = run_io(async move {
                client.create_task(&req).await
            })
            .await;

            match create_res {
                Ok(Ok(created)) => {
                    let for_cache = created.clone();
                    self.with_cache(move |cache| {
let _ = cache.upsert_task(&for_cache);
}).await;

                    let id = created.id.clone();
                    Self::animate_ui();
                    batch(|| {
                        self.tasks.update(|list| list.push(created));
                        // The inline editor stays open for the next task.
                        self.reset_quick_add_draft();
                        self.quick_add_busy.set(false);
                        self.quick_add_modal_open.set(false);
                    });
                    if on_top {
                        self.move_to_top(&id);
                    }
                }
                Ok(Err(err)) => {
                    batch(|| {
                        self.error_banner
                            .set(Some(format!("Couldn't add the task: {err}")));
                        self.quick_add_busy.set(false);
                    });
                }
                Err(err) => {
                    batch(|| {
                        self.error_banner.set(Some(err));
                        self.quick_add_busy.set(false);
                    });
                }
            }
        });
    }


}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_long_ago_a_sync_was() {
        let now = "2026-12-29T12:00:00+07:00".parse::<DateTime<Local>>().unwrap();
        let said = [0, 10, 60, 150, 3600, 90_000].map(|s| ago(now - chrono::Duration::seconds(s), now));
        assert_eq!(said, ["Just now", "10 seconds ago", "1 minute ago", "2 minutes ago", "1 hour ago", "1 day ago"]);
    }

    #[test]
    fn dates_read_naturally() {
        let today = "2026-12-29";
        assert_eq!(friendly_date_heading("2026-12-29", today), "Today · 29 Dec");
        assert_eq!(friendly_date_heading("2027-01-01", today), "Friday · 1 Jan");
        assert_eq!(short_date("2026-12-28", today), "Yesterday");
        assert_eq!(short_date("2027-01-02", today), "Saturday");
        assert_eq!(short_date("2028-01-02", today), "2 Jan 2028");
    }

    #[test]
    fn parses_csv_labels_and_dedupes() {
        assert_eq!(parse_labels_csv(" work, @urgent, Work, , home "), ["work", "urgent", "home"]);
    }
}
