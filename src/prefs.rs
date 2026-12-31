//! What the user chose about the app itself. Kept on this Mac, also after logging out.

use chrono::{DateTime, Duration, Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};

use crate::api::Task;
use crate::state::ActiveView;

/// The color of buttons, of the open view and of marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Red,
    Moonstone,
    Tangerine,
    Kale,
    Blueberry,
    Lavender,
    Raspberry,
}

impl Accent {
    pub const ALL: [Accent; 7] = [
        Self::Red,
        Self::Moonstone,
        Self::Tangerine,
        Self::Kale,
        Self::Blueberry,
        Self::Lavender,
        Self::Raspberry,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "Todorust",
            Self::Moonstone => "Moonstone",
            Self::Tangerine => "Tangerine",
            Self::Kale => "Kale",
            Self::Blueberry => "Blueberry",
            Self::Lavender => "Lavender",
            Self::Raspberry => "Raspberry",
        }
    }

    /// The `theme_id` of a Todoist account with these colors.
    pub fn theme_id(self) -> u32 {
        match self {
            Self::Red => 0,
            Self::Moonstone => 2,
            Self::Tangerine => 3,
            Self::Kale => 5,
            Self::Blueberry => 6,
            Self::Lavender => 8,
            Self::Raspberry => 12,
        }
    }

    pub fn from_theme_id(id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.theme_id() == id)
    }
}

/// The view the app starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Home {
    #[default]
    Today,
    Inbox,
    Upcoming,
}

impl Home {
    pub fn view(self) -> ActiveView {
        match self {
            Self::Today => ActiveView::Today,
            Self::Inbox => ActiveView::Inbox,
            Self::Upcoming => ActiveView::Upcoming,
        }
    }
}

/// What the number on the Dock icon counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Badge {
    #[default]
    Today,
    Inbox,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub accent: Accent,
    /// The account's theme and this one follow each other.
    pub sync_theme: bool,
    pub home: Home,
    pub badge: Badge,
    pub hide_upcoming: bool,
    pub hide_filters: bool,
    pub hide_reporting: bool,
    pub hide_counts: bool,
    /// Whether this app itself notifies when a task is due.
    pub remind: bool,
    /// How many minutes before.
    pub remind_before: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            accent: Accent::default(),
            sync_theme: false,
            home: Home::default(),
            badge: Badge::default(),
            hide_upcoming: false,
            hide_filters: false,
            hide_reporting: false,
            hide_counts: false,
            // Todoist's own app may be reminding already, and macOS asks for permission first.
            remind: false,
            remind_before: 0,
        }
    }
}

/// When a task with a time is due.
pub fn due_at(task: &Task) -> Option<DateTime<Local>> {
    let due = task.due.as_ref()?;
    let stamp = due.datetime.as_deref().unwrap_or(&due.date);
    if let Ok(fixed) = DateTime::parse_from_rfc3339(stamp) {
        return Some(fixed.with_timezone(&Local));
    }
    let floating = NaiveDateTime::parse_from_str(stamp.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()?;
    Local.from_local_datetime(&floating).earliest()
}

/// The tasks to remind of between `since` (not included) and `now`, `before` minutes ahead.
pub fn reminders(
    tasks: &[Task],
    before: u32,
    since: DateTime<Local>,
    now: DateTime<Local>,
) -> Vec<(Task, DateTime<Local>)> {
    let ahead = Duration::minutes(before.into());
    tasks
        .iter()
        .filter_map(|task| Some((task.clone(), due_at(task)?)))
        .filter(|(_, at)| (*at - ahead) > since && (*at - ahead) <= now)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task(due: serde_json::Value) -> Task {
        serde_json::from_value(json!({"id": "t", "content": "Call", "project_id": "p", "due": due})).unwrap()
    }

    #[test]
    fn reminds_once_when_the_time_comes() {
        let at = Local.with_ymd_and_hms(2026, 12, 29, 9, 0, 0).unwrap();
        let tasks = [
            task(json!({"date": "2026-12-29T09:00:00", "string": "today 9:00"})),
            task(json!({"date": "2026-12-29", "string": "today"})),
        ];
        let tick = Duration::seconds(15);
        assert!(reminders(&tasks, 0, at - tick * 2, at - tick).is_empty());
        assert_eq!(reminders(&tasks, 0, at - tick, at).len(), 1);
        assert!(reminders(&tasks, 0, at, at + tick).is_empty(), "not a second time");
        assert_eq!(reminders(&tasks, 30, at - Duration::minutes(31), at - Duration::minutes(29)).len(), 1);
    }

    #[test]
    fn reads_times_in_another_zone() {
        let at = due_at(&task(json!({"date": "2026-12-29T02:00:00Z", "string": "x"}))).unwrap();
        assert_eq!(at.timestamp(), 1_798_509_600);
    }

    #[test]
    fn unknown_or_missing_choices_do_not_lose_the_rest() {
        let prefs: Prefs = serde_json::from_value(json!({"accent": "kale", "later": 1})).unwrap();
        assert_eq!(prefs, Prefs { accent: Accent::Kale, ..Prefs::default() });
        assert!(Accent::ALL.into_iter().all(|a| Accent::from_theme_id(a.theme_id()) == Some(a)));
    }
}
