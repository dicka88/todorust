use serde::{Deserialize, Serialize};

/// Cursor-paginated list response returned by Todoist Unified API v1.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct PaginatedResponse<T> {
    pub results: Vec<T>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// Todoist project resource.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default, alias = "inbox_project")]
    pub is_inbox_project: bool,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub is_deleted: bool,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub view_style: Option<String>,
    #[serde(default)]
    pub is_shared: bool,
    #[serde(default)]
    pub child_order: i32,
}

/// Todoist section resource within a project.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default, alias = "order")]
    pub section_order: i32,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub is_deleted: bool,
}

/// Todoist personal label resource.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Label {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub order: i32,
}

/// Due date metadata on a Todoist task.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Due {
    pub date: String,
    #[serde(default)]
    pub string: String,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub is_recurring: bool,
    #[serde(default)]
    pub datetime: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
}

/// Hard deadline metadata on a Todoist task (API v1).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Deadline {
    pub date: String,
    #[serde(default)]
    pub lang: Option<String>,
}

/// Todoist task resource (Unified API v1).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub section_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub content: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub is_completed: bool,
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub is_deleted: bool,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default = "default_priority")]
    pub priority: u8,
    #[serde(default)]
    pub due: Option<Due>,
    #[serde(default)]
    pub deadline: Option<Deadline>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub child_order: i32,
    #[serde(default)]
    pub duration: Option<TaskDuration>,
    #[serde(default)]
    pub added_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub note_count: u32,
    /// Who the task is assigned to, in a shared project.
    #[serde(default)]
    pub responsible_uid: Option<String>,
    #[serde(default)]
    pub added_by_uid: Option<String>,
}

/// How long a task takes; `unit` is `minute` or `day`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskDuration {
    pub amount: u32,
    pub unit: String,
}

/// What the app shows of the account.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub daily_goal: Option<u32>,
    /// A day (`YYYY-MM-DD`) and how many tasks were completed on it.
    #[serde(default)]
    pub done: Option<(String, u32)>,
    /// Where the account's picture is, if it has one.
    #[serde(default)]
    pub avatar: Option<String>,
    /// How many sub-tasks of an open task are completed, by its id.
    #[serde(default)]
    pub done_subtasks: std::collections::BTreeMap<String, u32>,
    /// The colors the account's Todoist apps show, and "light", "dark" or "system".
    #[serde(default)]
    pub theme_id: Option<u32>,
    #[serde(default)]
    pub theme_appearance: Option<String>,
}

/// Where Todoist sends a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Channel {
    Email,
    Push,
}

/// What the account chose about reminders and notifications. What the server does not say is
/// missing, rather than guessed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountSettings {
    /// By `reminder_push`, `reminder_email` and `reminder_desktop`.
    pub reminders: std::collections::BTreeMap<String, bool>,
    /// By kind, such as `note_added`.
    pub notices: std::collections::BTreeMap<(String, Channel), bool>,
}

impl AccountSettings {
    pub fn from_sync(reply: &serde_json::Value) -> Self {
        let mut out = Self::default();
        for key in ["reminder_push", "reminder_email", "reminder_desktop"] {
            if let Some(on) = reply["user_settings"][key].as_bool() {
                out.reminders.insert(key.to_owned(), on);
            }
        }
        // Asked for by one name, answered by the other.
        let notices = ["settings_notifications", "notification_settings"].map(|key| reply[key].as_object());
        for (kind, on) in notices.into_iter().flatten().flatten() {
            for (key, channel) in [("notify_email", Channel::Email), ("notify_push", Channel::Push)] {
                if let Some(on) = on[key].as_bool() {
                    out.notices.insert((kind.clone(), channel), on);
                }
            }
        }
        out
    }
}

impl Profile {
    /// Reads the `user`, `stats` and `completed_info` of a sync reply; what is missing stays empty.
    pub fn from_sync(reply: &serde_json::Value) -> Self {
        let (user, stats) = (&reply["user"], &reply["stats"]);
        let text = |key: &str| user[key].as_str().unwrap_or_default().to_owned();
        let number = |v: &serde_json::Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        // The server lists the current day only, and none before its first completion.
        let done = stats["days_items"].as_array().map(|days| {
            let latest = days.iter().max_by_key(|d| d["date"].as_str().unwrap_or_default());
            latest.map_or_else(Default::default, |d| {
                (d["date"].as_str().unwrap_or_default().to_owned(), number(&d["total_completed"]).unwrap_or(0))
            })
        });
        // Also counts projects and sections, which name themselves by another key. The API does not
        // document how a task does, so its usual names are all read.
        let done_subtasks = reply["completed_info"].as_array().into_iter().flatten().flat_map(|info| {
            let count = ["completed_items", "completed_count"].into_iter().find_map(|key| number(&info[key]));
            let ids = ["item_id", "v2_item_id", "task_id", "parent_id"].into_iter().filter_map(|key| {
                let id = &info[key];
                id.as_str().map(str::to_owned).or_else(|| id.as_u64().map(|n| n.to_string()))
            });
            ids.filter_map(move |id| Some((id, count?))).collect::<Vec<_>>()
        });
        let avatar = ["avatar_medium", "avatar_big"].into_iter().map(text).find(|url| url.starts_with("https://"));
        let id = &user["id"];
        let theme = &user["theme_id"];
        let appearance = user["theme_appearance"].as_str();
        Self {
            theme_id: number(theme).or_else(|| theme.as_str()?.parse().ok()),
            theme_appearance: appearance
                .filter(|a| ["light", "dark", "system"].contains(a))
                .map(str::to_owned),
            id: id.as_str().map(str::to_owned).or_else(|| id.as_i64().map(|n| n.to_string())),
            full_name: text("full_name"),
            email: text("email"),
            daily_goal: number(&user["daily_goal"]),
            done,
            avatar,
            done_subtasks: done_subtasks.collect(),
        }
    }

    /// Tasks completed on `today`, if the server said.
    pub fn done_on(&self, today: &str) -> Option<u32> {
        self.done.as_ref().map(|(day, n)| if day == today { *n } else { 0 })
    }
}

/// A saved filter. Filters are read and written through the sync endpoint only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Filter {
    pub id: String,
    pub name: String,
    pub query: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub is_deleted: bool,
    #[serde(default)]
    pub item_order: i32,
}

fn default_priority() -> u8 {
    1
}

/// Todoist comment resource on a task or project (API v1).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Comment {
    pub id: String,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub content: String,
    #[serde(default)]
    pub posted_at: Option<String>,
}

/// Wrapper returned by `GET /api/v1/tasks/completed/by_completion_date`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CompletedTasksResponse {
    #[serde(default)]
    pub items: Vec<Task>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// Request payload for `POST /api/v1/projects`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CreateProjectRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_favorite: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

/// Request payload for `POST /api/v1/projects/{id}`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct UpdateProjectRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_favorite: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_style: Option<String>,
}

/// Request payload for `POST /api/v1/sections`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CreateSectionRequest {
    pub name: String,
    pub project_id: String,
}

/// Request payload for `POST /api/v1/sections/{id}`.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateSectionRequest {
    pub name: String,
}

/// Request payload for `POST /api/v1/labels`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CreateLabelRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_favorite: Option<bool>,
}

/// Request payload for `POST /api/v1/comments`.
#[derive(Debug, Clone, Serialize)]
pub struct CreateCommentRequest {
    pub task_id: String,
    pub content: String,
}

/// Request payload for `POST /api/v1/tasks`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CreateTaskRequest {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_string: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_unit: Option<String>,
}

/// Request payload for `POST /api/v1/tasks/{id}`.
///
/// For `deadline_date`:
/// - `None` => omit field (leave unchanged)
/// - `Some(None)` => serialize as `null` (clear deadline)
/// - `Some(Some(date))` => set deadline to `YYYY-MM-DD`
#[derive(Debug, Clone, Serialize, Default)]
pub struct UpdateTaskRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_string: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deadline_date: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<Option<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_unit: Option<Option<String>>,
}

/// Request payload for `POST /api/v1/tasks/{id}/move`. The API takes exactly one destination.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MoveTaskRequest {
    ProjectId(String),
    SectionId(String),
    ParentId(String),
}

impl MoveTaskRequest {
    /// Into the section, or the project itself without one.
    pub fn into_place(project_id: String, section_id: Option<String>) -> Self {
        section_id.map_or(Self::ProjectId(project_id), Self::SectionId)
    }
}

/// Maps Todoist API priority (`4` = highest/P1, `1` = lowest/P4) to UI label.
pub fn priority_label(api_priority: u8) -> &'static str {
    match api_priority {
        4 => "P1",
        3 => "P2",
        2 => "P3",
        _ => "P4",
    }
}

/// Maps Todoist API priority (`4`..=`1`) to a hex RGB accent color `(light, dark)`.
pub fn priority_color_hex(api_priority: u8) -> (u32, u32) {
    match api_priority {
        4 => (0xd1453b, 0xf87171), // P1 red
        3 => (0xeb8909, 0xfbbf24), // P2 orange
        2 => (0x246fe0, 0x60a5fa), // P3 blue
        _ => (0x808080, 0x9ca3af), // P4 neutral
    }
}

/// Maps a Todoist project/label color name to a hex RGB swatch color.
pub fn project_color_hex(name: Option<&str>) -> u32 {
    match name.unwrap_or("grey") {
        "berry_red" => 0xb8255f,
        "red" => 0xdb4035,
        "orange" => 0xff9933,
        "yellow" => 0xfad000,
        "olive_green" => 0xafb83b,
        "lime_green" => 0x7ecc49,
        "green" => 0x299438,
        "mint_green" => 0x6accbc,
        "teal" => 0x158fad,
        "sky_blue" => 0x14aaf5,
        "light_blue" => 0x96c3eb,
        "blue" => 0x4073ff,
        "grape" => 0x884dff,
        "violet" => 0xaf38eb,
        "lavender" => 0xeb96eb,
        "magenta" => 0xe05194,
        "salmon" => 0xff8d85,
        "charcoal" => 0x808080,
        "taupe" => 0xccac93,
        _ => 0x999999,
    }
}

impl Task {
    pub fn is_open(&self) -> bool {
        !self.is_deleted && !self.is_completed && !self.checked
    }

    /// A name that starts with `* ` makes a task that cannot be completed: a note or a heading.
    pub fn is_note(&self) -> bool {
        self.content.starts_with("* ")
    }

    /// The due time as `HH:MM`, if the task has one.
    pub fn due_time(&self) -> Option<&str> {
        let due = self.due.as_ref()?;
        let stamp = due.datetime.as_deref().unwrap_or(&due.date);
        stamp.split_once('T')?.1.get(..5)
    }

    pub fn has_time(&self) -> bool {
        self.due_time().is_some()
    }

    pub fn duration_minutes(&self) -> Option<u32> {
        self.duration
            .as_ref()
            .filter(|d| d.unit == "minute")
            .map(|d| d.amount)
    }

    /// Returns the YYYY-MM-DD portion of the task's due date, if any.
    pub fn due_date_ymd(&self) -> Option<&str> {
        self.due
            .as_ref()
            .map(|d| d.date.get(..10).unwrap_or(d.date.as_str()))
    }

    /// Returns the YYYY-MM-DD deadline date, if any.
    pub fn deadline_date_ymd(&self) -> Option<&str> {
        self.deadline
            .as_ref()
            .map(|d| d.date.get(..10).unwrap_or(d.date.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn reads_the_settings_the_account_has_and_no_others() {
        let settings = AccountSettings::from_sync(&json!({
            "user_settings": {"reminder_push": true, "reminder_email": false, "completed_sound_mobile": true},
            "settings_notifications": {"note_added": {"notify_email": false, "notify_push": true}},
        }));
        assert_eq!(settings.reminders.len(), 2);
        assert_eq!(settings.notices.get(&("note_added".to_owned(), Channel::Email)), Some(&false));
        assert_eq!(settings.notices.get(&("item_assigned".to_owned(), Channel::Push)), None);
        assert_eq!(AccountSettings::from_sync(&json!({})), AccountSettings::default());
        let themed = |id: Value| Profile::from_sync(&json!({"user": {"theme_id": id}})).theme_id;
        assert_eq!((themed(json!("6")), themed(json!(6)), themed(Value::Null)), (Some(6), Some(6), None));
    }

    #[test]
    fn reads_the_account_from_a_sync_reply() {
        let user = json!({"id": 7, "full_name": "Sari", "email": "s@example.com", "daily_goal": 5});
        let stats = json!({"days_items": [
            {"date": "2026-12-28", "total_completed": 9}, {"date": "2026-12-29", "total_completed": 4},
        ]});
        let completed = json!([
            {"project_id": "p", "completed_items": 30}, {"item_id": "t", "completed_items": 1},
            {"item_id": 12, "v2_item_id": "u", "completed_items": 4},
        ]);
        let mut reply = json!({"user": user, "stats": stats, "completed_info": completed});
        reply["user"]["avatar_medium"] = "https://example.com/me.jpg".into();
        let profile = Profile::from_sync(&reply);
        assert_eq!(profile.done_subtasks, [("t".to_owned(), 1), ("12".to_owned(), 4), ("u".to_owned(), 4)].into());
        assert_eq!(profile.avatar.as_deref(), Some("https://example.com/me.jpg"));
        assert_eq!((profile.id.as_deref(), profile.daily_goal), (Some("7"), Some(5)));
        assert_eq!(profile.done_on("2026-12-29"), Some(4));
        assert_eq!(profile.done_on("2026-12-30"), Some(0), "a new day starts at none");
        let bare = Profile::from_sync(&Value::Null);
        assert_eq!(bare.done_on("2026-12-29"), None);
        assert_eq!(bare, Profile::default());
    }
}
