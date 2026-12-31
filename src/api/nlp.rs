//! Quick Add parsing: what is typed in one line becomes a task.
//!
//! - Priority: `p1` to `p4`
//! - Project: `#Project`, also with spaces in its name when it matches a project
//! - Section: `/Section`
//! - Label: `@label`
//! - Date: see [`crate::dates`], English and Indonesian
//! - Duration: `for 45min`, `selama 1h`
//! - Deadline: `{jan 5}` or `!2027-01-05`

use chrono::{Local, NaiveDate};

use crate::api::Project;
use crate::dates;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedQuickAdd {
    pub clean_content: String,
    pub due_string: Option<String>,
    pub deadline_date: Option<String>,
    pub duration_minutes: Option<u32>,
    pub priority: Option<u8>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub section_name: Option<String>,
    pub labels: Vec<String>,
}

fn trimmed(token: &str) -> &str {
    token.trim_matches(|c: char| matches!(c, ',' | ';' | '.'))
}

/// The project named at `tokens[0]` (after its `#`), the longest name first so "#Home Office"
/// is not read as "#Home", with how many tokens it takes.
fn match_project<'a>(tokens: &[&str], projects: &'a [Project]) -> Option<(usize, &'a Project)> {
    let first = tokens.first()?.strip_prefix('#')?;
    let longest = projects
        .iter()
        .filter_map(|p| {
            let words: Vec<&str> = p.name.split_whitespace().collect();
            let typed = std::iter::once(first).chain(tokens[1..].iter().copied());
            let same = words.len() <= tokens.len()
                && words
                    .iter()
                    .zip(typed)
                    .all(|(a, b)| a.to_lowercase() == trimmed(b).to_lowercase());
            same.then_some((words.len(), p))
        })
        .max_by_key(|(n, _)| *n);
    if longest.is_some() {
        return longest;
    }
    let q = trimmed(first).to_lowercase();
    if q.is_empty() {
        return None;
    }
    projects
        .iter()
        .find(|p| p.name.to_lowercase().replace(' ', "") == q)
        .or_else(|| projects.iter().find(|p| p.name.to_lowercase().starts_with(&q)))
        .map(|p| (1, p))
}

/// Takes `{jan 5}` out of `raw`: the rest and the deadline.
fn take_deadline(raw: &str, today: NaiveDate) -> (String, Option<String>) {
    let found = raw.find('{').and_then(|open| {
        let close = open + raw[open..].find('}')?;
        let due = dates::parse_due(raw[open + 1..close].trim(), today)?;
        Some((
            format!("{} {}", &raw[..open], &raw[close + 1..]),
            due.date.format("%Y-%m-%d").to_string(),
        ))
    });
    match found {
        Some((rest, date)) => (rest, Some(date)),
        None => (raw.to_owned(), None),
    }
}

pub fn parse_quick_add(raw: &str, projects: &[Project]) -> ParsedQuickAdd {
    parse_quick_add_with(raw, projects, true)
}

/// Like [`parse_quick_add`]; without `dates`, words that look like a date stay in the name.
pub fn parse_quick_add_with(raw: &str, projects: &[Project], dates: bool) -> ParsedQuickAdd {
    parse(raw, projects, Local::now().date_naive(), dates)
}

#[cfg(test)]
fn parse_quick_add_on(raw: &str, projects: &[Project], today: NaiveDate) -> ParsedQuickAdd {
    parse(raw, projects, today, true)
}

fn parse(raw: &str, projects: &[Project], today: NaiveDate, dates: bool) -> ParsedQuickAdd {
    let (raw, deadline_date) = take_deadline(raw, today);
    let mut parsed = ParsedQuickAdd {
        deadline_date,
        ..Default::default()
    };
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let mut kept: Vec<&str> = Vec::with_capacity(tokens.len());

    let mut i = 0;
    while i < tokens.len() {
        let rest = &tokens[i..];
        let token = rest[0];
        let lower = token.to_lowercase();

        if parsed.duration_minutes.is_none() && matches!(lower.as_str(), "for" | "selama")
            && let Some((n, minutes)) = dates::match_duration(&rest[1..]) {
                parsed.duration_minutes = Some(minutes);
                i += n + 1;
                continue;
            }
        if dates
            && parsed.due_string.is_none()
            && let Some((n, due)) = dates::match_due(rest, today) {
                parsed.due_string = Some(due.phrase);
                i += n;
                continue;
            }
        if parsed.priority.is_none() {
            let priority = match lower.as_str() {
                "p1" => Some(4),
                "p2" => Some(3),
                "p3" => Some(2),
                "p4" => Some(1),
                _ => None,
            };
            if priority.is_some() {
                parsed.priority = priority;
                i += 1;
                continue;
            }
        }
        if let Some(label) = token.strip_prefix('@').map(trimmed).filter(|l| !l.is_empty()) {
            if !parsed.labels.iter().any(|x| x.eq_ignore_ascii_case(label)) {
                parsed.labels.push(label.to_owned());
            }
            i += 1;
            continue;
        }
        if parsed.section_name.is_none()
            && let Some(name) = token.strip_prefix('/').map(trimmed).filter(|s| !s.is_empty()) {
                parsed.section_name = Some(name.to_owned());
                i += 1;
                continue;
            }
        if parsed.project_id.is_none()
            && let Some((n, project)) = match_project(rest, projects) {
                parsed.project_id = Some(project.id.clone());
                parsed.project_name = Some(project.name.clone());
                i += n;
                continue;
            }
        if let Some(date) = token.strip_prefix('!')
            && date.len() == 10 && NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() {
                parsed.deadline_date = Some(date.to_owned());
                i += 1;
                continue;
            }
        kept.push(token);
        i += 1;
    }

    parsed.clean_content = kept.join(" ");
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj(id: &str, name: &str) -> Project {
        Project {
            id: id.to_owned(),
            name: name.to_owned(),
            color: None,
            is_inbox_project: name == "Inbox",
            is_favorite: false,
            is_archived: false,
            is_deleted: false,
            parent_id: None,
            view_style: None,
            is_shared: false,
            child_order: 0,
        }
    }

    #[test]
    fn parses_priority_project_label_due_and_deadline() {
        let projects = vec![proj("p-inbox", "Inbox"), proj("p-kuliah", "Kuliah")];
        let parsed = parse_quick_add(
            "Submit laporan p1 #kuliah /Tugas @urgent @tugas tomorrow !2026-12-31",
            &projects,
        );
        assert_eq!(parsed.clean_content, "Submit laporan");
        assert_eq!(parsed.priority, Some(4));
        assert_eq!(parsed.project_id.as_deref(), Some("p-kuliah"));
        assert_eq!(parsed.project_name.as_deref(), Some("Kuliah"));
        assert_eq!(parsed.section_name.as_deref(), Some("Tugas"));
        assert_eq!(parsed.labels, vec!["urgent", "tugas"]);
        assert_eq!(parsed.due_string.as_deref(), Some("tomorrow"));
        assert_eq!(parsed.deadline_date.as_deref(), Some("2026-12-31"));
    }

    #[test]
    fn leaves_unknown_hash_token_in_content() {
        let projects = vec![proj("p-inbox", "Inbox")];
        let parsed = parse_quick_add("Fix bug #42 today", &projects);
        assert_eq!(parsed.clean_content, "Fix bug #42");
        assert_eq!(parsed.project_id, None);
        assert_eq!(parsed.due_string.as_deref(), Some("today"));
    }

    #[test]
    fn parses_next_week_and_iso_date() {
        let res1 = parse_quick_add("Plan sprint next week p2", &[]);
        assert_eq!(res1.clean_content, "Plan sprint");
        assert_eq!(res1.priority, Some(3));
        assert!(res1.due_string.as_deref().is_some_and(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()));

        let res2 = parse_quick_add("Pay rent 2027-01-05", &[]);
        assert_eq!(res2.clean_content, "Pay rent");
        assert_eq!(res2.due_string.as_deref(), Some("2027-01-05"));
    }

    #[test]
    fn parses_recurring_weekday_relative_and_time() {
        let r1 = parse_quick_add("Standup every weekday at 9:30am", &[]);
        assert_eq!(r1.clean_content, "Standup");
        assert_eq!(r1.due_string.as_deref(), Some("every weekday at 9:30am"));

        let r2 = parse_quick_add("Backup daily", &[]);
        assert_eq!(r2.clean_content, "Backup");
        assert_eq!(r2.due_string.as_deref(), Some("every day"));

        let r3 = parse_quick_add("Pay bills every monday", &[]);
        assert_eq!(r3.clean_content, "Pay bills");
        assert_eq!(r3.due_string.as_deref(), Some("every monday"));

        let r4 = parse_quick_add("Follow up in 3 days", &[]);
        assert_eq!(r4.clean_content, "Follow up");
        assert!(r4.due_string.as_deref().is_some_and(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()));

        let r5 = parse_quick_add("Call client friday at 4pm", &[]);
        assert_eq!(r5.clean_content, "Call client");
        assert!(r5.due_string.as_deref().is_some_and(|s| s.ends_with(" at 4pm")));
    }

    #[test]
    fn parses_names_with_spaces_durations_and_indonesian() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let projects = vec![proj("h", "Home"), proj("ho", "Home Office")];
        let p = parse_quick_add_on(
            "Rapat #home office besok jam 9 selama 45 menit {jan 5} @tim",
            &projects,
            today,
        );
        assert_eq!(p.clean_content, "Rapat");
        assert_eq!(p.project_id.as_deref(), Some("ho"));
        assert_eq!(p.due_string.as_deref(), Some("tomorrow at 09:00"));
        assert_eq!(p.duration_minutes, Some(45));
        assert_eq!(p.deadline_date.as_deref(), Some("2027-01-05"));
        assert_eq!(p.labels, ["tim"]);
    }

    #[test]
    fn keeps_words_that_only_look_like_tokens() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let p = parse_quick_add_on("Shop for shoes {size 42} at noonish", &[], today);
        assert_eq!(p.clean_content, "Shop for shoes {size 42} at noonish");
        assert_eq!(p, ParsedQuickAdd { clean_content: p.clean_content.clone(), ..Default::default() });
    }
}
