//! What a view shows: which tasks, in which groups, in which order.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::api::{Filter, Label, Project, Section, Task};
use crate::filter::{self, Query};
use crate::state::{ActiveView, friendly_date_heading, inbox_project_id, is_overdue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    List,
    Board,
    Calendar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GroupBy {
    /// What suits the view: sections in a project, days in Upcoming.
    #[default]
    Default,
    None,
    Date,
    Deadline,
    Priority,
    Label,
    Project,
    Added,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SortBy {
    /// The order tasks were dragged into.
    #[default]
    Manual,
    Date,
    Deadline,
    Priority,
    Added,
    Name,
}

/// How one view is displayed; every view remembers its own.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewOptions {
    pub layout: Layout,
    pub group_by: GroupBy,
    pub sort_by: SortBy,
    pub descending: bool,
    /// API priority: 4 is P1.
    pub only_priority: Option<u8>,
    pub only_label: Option<String>,
    /// Filter queries on the date and the deadline, such as `7 days`.
    pub only_date: Option<String>,
    pub only_deadline: Option<String>,
    pub show_completed: bool,
}

impl ViewOptions {
    pub fn is_filtering(&self) -> bool {
        self.only_priority.is_some()
            || self.only_label.is_some()
            || self.only_date.is_some()
            || self.only_deadline.is_some()
    }

    /// How many choices differ from the usual, the layout aside.
    pub fn changes(&self) -> usize {
        [
            self.group_by != GroupBy::Default,
            self.sort_by != SortBy::Manual || self.descending,
            self.only_priority.is_some(),
            self.only_label.is_some(),
            self.only_date.is_some(),
            self.only_deadline.is_some(),
            self.show_completed,
        ]
        .into_iter()
        .filter(|changed| *changed)
        .count()
    }

    /// How `view` is displayed until something is chosen here: a project as in the account.
    pub fn initial(view: &ActiveView, projects: &[Project]) -> Self {
        let id = match view {
            ActiveView::Project(id) => Some(id.as_str()),
            ActiveView::Inbox => inbox_project_id(projects),
            _ => None,
        };
        let project = projects.iter().find(|p| Some(p.id.as_str()) == id);
        let layout = match project.and_then(|p| p.view_style.as_deref()) {
            Some("board") => Layout::Board,
            Some("calendar") => Layout::Calendar,
            _ => Layout::List,
        };
        Self { layout, ..Self::default() }
    }
}

/// What dropping a task on a group changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Nowhere,
    Section { project_id: String, section_id: Option<String> },
    Day(String),
    NoDate,
    Priority(u8),
    Label(String),
    Project(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub task: Task,
    pub depth: usize,
    /// Open sub-tasks, whether or not they are shown.
    pub children: usize,
    /// Completed ones.
    pub done: usize,
    pub collapsed: bool,
}

/// The rows of a group as cards: each task with all that is shown under it.
pub fn cards(rows: Vec<Row>) -> Vec<(Row, Vec<Row>)> {
    let mut out: Vec<(Row, Vec<Row>)> = Vec::new();
    for row in rows {
        match out.last_mut() {
            Some((_, under)) if row.depth > 0 => under.push(row),
            _ => out.push((row, Vec::new())),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub is_overdue: bool,
    pub place: Place,
    pub rows: Vec<Row>,
}

/// Everything the lists are made from.
pub struct Data<'a> {
    pub tasks: &'a [Task],
    pub projects: &'a [Project],
    pub sections: &'a [Section],
    pub filters: &'a [Filter],
    pub collapsed: &'a BTreeSet<String>,
    /// Completed sub-tasks by the id of their parent.
    pub done_subtasks: &'a BTreeMap<String, u32>,
    pub today: &'a str,
    pub user: Option<&'a str>,
}

/// Filters every account has, whatever it saved.
pub fn built_in_filters() -> Vec<Filter> {
    [("p1", "Priority 1", "p1"), ("undated", "No date", "no date")]
        .into_iter()
        .map(|(id, name, query)| Filter {
            id: id.to_owned(),
            name: name.to_owned(),
            query: query.to_owned(),
            color: None,
            is_favorite: false,
            is_deleted: false,
            item_order: 0,
        })
        .collect()
}

pub fn find_filter(filters: &[Filter], id: &str) -> Option<Filter> {
    filters
        .iter()
        .find(|f| f.id == id)
        .cloned()
        .or_else(|| built_in_filters().into_iter().find(|f| f.id == id))
}

fn parse_day(ymd: &str) -> NaiveDate {
    NaiveDate::parse_from_str(ymd, "%Y-%m-%d").unwrap_or_default()
}

fn ymd(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// The queries of a filter view, one per comma-separated list.
fn queries(data: &Data<'_>, view: &ActiveView) -> Result<Vec<(String, Query)>, String> {
    let text = match view {
        ActiveView::Query(text) => text.clone(),
        ActiveView::Filter(id) => {
            find_filter(data.filters, id)
                .ok_or("This filter no longer exists")?
                .query
        }
        _ => return Ok(Vec::new()),
    };
    filter::parse_lists(&text, parse_day(data.today))
}

/// Why a filter view cannot be shown, if its query is wrong.
pub fn query_error(data: &Data<'_>, view: &ActiveView) -> Option<String> {
    queries(data, view).err()
}

/// The open tasks that belong to `view`, before display options.
fn members<'a>(data: &Data<'a>, view: &ActiveView) -> Vec<&'a Task> {
    let queries = queries(data, view).unwrap_or_default();
    let cx = filter::Context {
        projects: data.projects,
        sections: data.sections,
        today: parse_day(data.today),
        user: data.user,
    };
    let inbox = inbox_project_id(data.projects);
    data.tasks
        .iter()
        .filter(|t| t.is_open())
        .filter(|t| match view {
            ActiveView::Today => t.due_date_ymd().is_some_and(|d| d <= data.today),
            ActiveView::Upcoming => t.due_date_ymd().is_some(),
            ActiveView::Inbox => Some(t.project_id.as_str()) == inbox,
            ActiveView::Project(id) => t.project_id == *id,
            ActiveView::Label(name) => t.labels.iter().any(|l| l.eq_ignore_ascii_case(name)),
            ActiveView::Filter(_) | ActiveView::Query(_) => {
                queries.iter().any(|(_, q)| q.matches(t, &cx))
            }
            ActiveView::FiltersLabels | ActiveView::Completed => false,
        })
        .collect()
}

pub fn count(data: &Data<'_>, view: &ActiveView) -> usize {
    members(data, view).len()
}

pub fn matches_search(task: &Task, search: &str) -> bool {
    let q = search.trim().to_lowercase();
    q.is_empty()
        || task.content.to_lowercase().contains(&q)
        || task.description.to_lowercase().contains(&q)
        || task.labels.iter().any(|l| l.to_lowercase().contains(&q))
}

fn compare(a: &Task, b: &Task, options: &ViewOptions, in_project: bool) -> Ordering {
    // Tasks without a date come last, whichever way the list is sorted.
    fn dated(a: Option<&str>, b: Option<&str>, reverse: bool) -> Ordering {
        match (a, b) {
            (Some(a), Some(b)) if reverse => b.cmp(a),
            (Some(a), Some(b)) => a.cmp(b),
            (a, b) => b.is_some().cmp(&a.is_some()),
        }
    }
    let when = |t: &Task| t.due.as_ref().map(|d| d.datetime.clone().unwrap_or_else(|| d.date.clone()));
    let turn = |o: Ordering| if options.descending { o.reverse() } else { o };
    let (wa, wb) = (when(a), when(b));
    let first = match options.sort_by {
        SortBy::Manual if in_project => Ordering::Equal,
        // Outside a project there is no shared order: by day, timed tasks first, then priority.
        SortBy::Manual => dated(a.due_date_ymd(), b.due_date_ymd(), false)
            .then_with(|| dated(a.due_time(), b.due_time(), false))
            .then_with(|| b.priority.cmp(&a.priority)),
        SortBy::Date => dated(wa.as_deref(), wb.as_deref(), options.descending),
        SortBy::Deadline => {
            dated(a.deadline_date_ymd(), b.deadline_date_ymd(), options.descending)
        }
        SortBy::Priority => turn(b.priority.cmp(&a.priority)),
        SortBy::Added => dated(a.added_at.as_deref(), b.added_at.as_deref(), options.descending),
        SortBy::Name => turn(a.content.to_lowercase().cmp(&b.content.to_lowercase())),
    };
    first.then_with(|| a.child_order.cmp(&b.child_order))
}

/// Puts each task under its parent when both are in the list.
fn nest(tasks: Vec<&Task>, data: &Data<'_>) -> Vec<Row> {
    let mut children: BTreeMap<&str, usize> = BTreeMap::new();
    for parent in data.tasks.iter().filter(|t| t.is_open()).filter_map(|t| t.parent_id.as_deref()) {
        *children.entry(parent).or_default() += 1;
    }
    let ids: HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let is_root = |t: &Task| t.parent_id.as_deref().is_none_or(|p| !ids.contains(p));
    let mut rows = Vec::with_capacity(tasks.len());
    let mut stack: Vec<(&Task, usize)> =
        tasks.iter().rev().filter(|t| is_root(t)).map(|t| (*t, 0)).collect();
    while let Some((task, depth)) = stack.pop() {
        let collapsed = data.collapsed.contains(&task.id);
        rows.push(Row {
            task: task.clone(),
            depth,
            children: children.get(task.id.as_str()).copied().unwrap_or(0),
            done: data.done_subtasks.get(&task.id).copied().unwrap_or(0) as usize,
            collapsed,
        });
        if !collapsed {
            let under = tasks.iter().rev().filter(|t| t.parent_id.as_deref() == Some(&task.id));
            stack.extend(under.map(|t| (*t, depth + 1)));
        }
    }
    rows
}

pub fn priority_name(priority: u8) -> &'static str {
    match priority {
        4 => "Priority 1",
        3 => "Priority 2",
        2 => "Priority 3",
        _ => "Priority 4",
    }
}

/// The groups of `view`. `from` is the first day Upcoming shows.
pub fn groups(
    data: &Data<'_>,
    view: &ActiveView,
    options: &ViewOptions,
    search: &str,
    from: &str,
) -> Vec<Group> {
    let project = match view {
        ActiveView::Project(id) => Some(id.as_str()),
        ActiveView::Inbox => inbox_project_id(data.projects),
        _ => None,
    };
    let only: Vec<Query> = [&options.only_date, &options.only_deadline]
        .into_iter()
        .flatten()
        .filter_map(|q| filter::parse(q, parse_day(data.today)).ok())
        .collect();
    let cx = filter::Context {
        projects: data.projects,
        sections: data.sections,
        today: parse_day(data.today),
        user: data.user,
    };
    let mut tasks: Vec<&Task> = members(data, view)
        .into_iter()
        .filter(|t| matches_search(t, search))
        .filter(|t| only.iter().all(|q| q.matches(t, &cx)))
        .filter(|t| options.only_priority.is_none_or(|p| t.priority == p))
        .filter(|t| options.only_label.as_ref().is_none_or(|l| t.labels.contains(l)))
        .collect();
    tasks.sort_by(|a, b| compare(a, b, options, project.is_some()));

    // Empty groups are worth showing where a task can be dropped or added, not in a search.
    let narrowed = options.is_filtering() || !search.trim().is_empty();
    let keep_empty = options.layout == Layout::Board && !narrowed;
    let group = |id: String, title: String, place: Place, tasks: Vec<&Task>| Group {
        id,
        title,
        is_overdue: false,
        place,
        rows: nest(tasks, data),
    };
    let pick = |test: &dyn Fn(&Task) -> bool| -> Vec<&Task> {
        tasks.iter().copied().filter(|t| test(t)).collect()
    };
    let overdue = || {
        let late = pick(&|t| is_overdue(t, data.today));
        (!late.is_empty()).then(|| Group {
            is_overdue: true,
            ..group("overdue".into(), "Overdue".into(), Place::Nowhere, late)
        })
    };
    let day = |date: &str, tasks: Vec<&Task>| {
        group(
            format!("day-{date}"),
            friendly_date_heading(date, data.today),
            Place::Day(date.to_owned()),
            tasks,
        )
    };

    let mut out: Vec<Group> = Vec::new();
    match (options.group_by, view) {
        (GroupBy::Default, ActiveView::Today) => {
            out.extend(overdue());
            let today = pick(&|t| t.due_date_ymd() == Some(data.today));
            if !today.is_empty() || !out.is_empty() {
                out.push(day(data.today, today));
            }
        }
        (GroupBy::Default, ActiveView::Upcoming) => {
            if from <= data.today {
                out.extend(overdue());
            }
            let first = parse_day(from);
            let mut dates: BTreeSet<String> = tasks
                .iter()
                .filter_map(|t| t.due_date_ymd())
                .filter(|d| *d >= from)
                .map(str::to_owned)
                .collect();
            if !narrowed {
                dates.extend((0..7).map(|n| ymd(first + Duration::days(n))));
            }
            out.extend(dates.iter().map(|date| day(date, pick(&|t| t.due_date_ymd() == Some(date)))));
        }
        (GroupBy::Default, _) if project.is_some() => {
            let project = project.unwrap_or_default();
            let mut sections: Vec<&Section> = data
                .sections
                .iter()
                .filter(|s| s.project_id == project && !s.is_deleted && !s.is_archived)
                .collect();
            sections.sort_by_key(|s| s.section_order);
            let place = |section_id: Option<String>| Place::Section {
                project_id: project.to_owned(),
                section_id,
            };
            let loose = pick(&|t| {
                t.section_id.as_ref().is_none_or(|id| !sections.iter().any(|s| s.id == *id))
            });
            // Always there to add to, but only a board needs a name for it.
            if !loose.is_empty() || !narrowed {
                let title = if options.layout == Layout::Board { "(No Section)" } else { "" };
                out.push(group("unsectioned".into(), title.into(), place(None), loose));
            }
            for section in sections {
                let tasks = pick(&|t| t.section_id.as_ref() == Some(&section.id));
                if !tasks.is_empty() || !narrowed {
                    out.push(group(
                        format!("sec-{}", section.id),
                        section.name.clone(),
                        place(Some(section.id.clone())),
                        tasks,
                    ));
                }
            }
        }
        (GroupBy::Default, ActiveView::Filter(_) | ActiveView::Query(_)) => {
            let queries = queries(data, view).unwrap_or_default();
            let several = queries.len() > 1;
            let cx = filter::Context {
                projects: data.projects,
                sections: data.sections,
                today: parse_day(data.today),
                user: data.user,
            };
            for (i, (text, query)) in queries.into_iter().enumerate() {
                let title = if several { text } else { String::new() };
                let tasks = pick(&|t| query.matches(t, &cx));
                if several || !tasks.is_empty() {
                    out.push(group(format!("list-{i}"), title, Place::Nowhere, tasks));
                }
            }
        }
        (GroupBy::Date, _) => {
            out.extend(overdue());
            let dates: BTreeSet<&str> = tasks
                .iter()
                .filter_map(|t| t.due_date_ymd())
                .filter(|d| *d >= data.today)
                .collect();
            out.extend(dates.iter().map(|d| day(d, pick(&|t| t.due_date_ymd() == Some(*d)))));
            let undated = pick(&|t| t.due.is_none());
            if !undated.is_empty() {
                out.push(group("no-date".into(), "No date".into(), Place::NoDate, undated));
            }
        }
        (GroupBy::Deadline, _) => {
            let dates: BTreeSet<&str> = tasks.iter().filter_map(|t| t.deadline_date_ymd()).collect();
            for date in dates {
                out.push(group(
                    format!("deadline-{date}"),
                    friendly_date_heading(date, data.today),
                    Place::Nowhere,
                    pick(&|t| t.deadline_date_ymd() == Some(date)),
                ));
            }
            let none = pick(&|t| t.deadline_date_ymd().is_none());
            if !none.is_empty() {
                out.push(group("no-deadline".into(), "No deadline".into(), Place::Nowhere, none));
            }
        }
        (GroupBy::Added, _) => {
            let added = |t: &Task| t.added_at.as_deref().and_then(|at| at.get(..10)).map(str::to_owned);
            let days: BTreeSet<Option<String>> = tasks.iter().map(|t| added(t)).collect();
            for date in days.into_iter().rev() {
                let title = date.as_ref().map_or("Unknown".to_owned(), |d| {
                    format!("Added {}", friendly_date_heading(d, data.today))
                });
                let id = format!("added-{}", date.as_deref().unwrap_or("unknown"));
                out.push(group(id, title, Place::Nowhere, pick(&|t| added(t) == date)));
            }
        }
        (GroupBy::Priority, _) => {
            for p in (1..=4).rev() {
                let tasks = pick(&|t| t.priority == p);
                if !tasks.is_empty() || keep_empty {
                    out.push(group(format!("prio-{p}"), priority_name(p).into(), Place::Priority(p), tasks));
                }
            }
        }
        (GroupBy::Label, _) => {
            let names: BTreeSet<&String> = tasks.iter().flat_map(|t| &t.labels).collect();
            for name in names {
                out.push(group(
                    format!("label-{name}"),
                    format!("@{name}"),
                    Place::Label(name.clone()),
                    pick(&|t| t.labels.contains(name)),
                ));
            }
            let none = pick(&|t| t.labels.is_empty());
            if !none.is_empty() {
                out.push(group("no-label".into(), "No labels".into(), Place::Nowhere, none));
            }
        }
        (GroupBy::Project, _) => {
            for p in data.projects {
                let tasks = pick(&|t| t.project_id == p.id);
                if !tasks.is_empty() {
                    out.push(group(
                        format!("project-{}", p.id),
                        p.name.clone(),
                        Place::Project(p.id.clone()),
                        tasks,
                    ));
                }
            }
        }
        _ if !tasks.is_empty() => {
            let place = match view {
                ActiveView::Label(name) => Place::Label(name.clone()),
                _ => Place::Nowhere,
            };
            out.push(group("all".into(), String::new(), place, tasks));
        }
        _ => {}
    }
    out
}

/// Projects in tree order with their depth, leaving out what collapsed ones hold.
pub fn project_tree(projects: &[Project], collapsed: &BTreeSet<String>) -> Vec<(Project, usize, bool)> {
    let ids: HashSet<&str> = projects.iter().map(|p| p.id.as_str()).collect();
    let under = |parent: Option<&str>| -> Vec<&Project> {
        let mut list: Vec<&Project> = projects
            .iter()
            .filter(|p| !p.is_inbox_project)
            .filter(|p| p.parent_id.as_deref().filter(|id| ids.contains(id)) == parent)
            .collect();
        list.sort_by_key(|p| p.child_order);
        list
    };
    let mut out = Vec::new();
    let mut stack: Vec<(&Project, usize)> = under(None).into_iter().rev().map(|p| (p, 0)).collect();
    while let Some((project, depth)) = stack.pop() {
        let children = under(Some(&project.id));
        out.push((project.clone(), depth, !children.is_empty()));
        if !collapsed.contains(&project.id) {
            stack.extend(children.into_iter().rev().map(|p| (p, depth + 1)));
        }
    }
    out
}

/// The task and all tasks under it.
pub fn family(tasks: &[Task], id: &str) -> Vec<Task> {
    let mut out: Vec<Task> = tasks.iter().filter(|t| t.id == id).cloned().collect();
    let mut at = 0;
    while at < out.len() {
        let parent = out[at].id.clone();
        out.extend(tasks.iter().filter(|t| t.parent_id.as_ref() == Some(&parent)).cloned());
        at += 1;
    }
    out
}

/// The open sub-tasks right under a task.
pub fn subtasks_of(tasks: &[Task], parent: &str) -> Vec<Task> {
    let mut out: Vec<Task> = tasks
        .iter()
        .filter(|t| t.is_open() && t.parent_id.as_deref() == Some(parent))
        .cloned()
        .collect();
    out.sort_by_key(|t| t.child_order);
    out
}

/// Label names from the account and from tasks (shared labels exist only there), sorted.
pub fn label_names(labels: &[Label], tasks: &[Task]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in labels.iter().map(|l| &l.name).chain(tasks.iter().flat_map(|t| &t.labels)) {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            names.push(name.clone());
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TODAY: &str = "2026-12-29";

    struct Fixture {
        tasks: Vec<Task>,
        projects: Vec<Project>,
        sections: Vec<Section>,
        filters: Vec<Filter>,
        collapsed: BTreeSet<String>,
        done_subtasks: BTreeMap<String, u32>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                tasks: serde_json::from_value(json!([
                    {"id": "late", "project_id": "in", "content": "Late", "due": {"date": "2026-12-20"}, "child_order": 2},
                    {"id": "b", "project_id": "p", "section_id": "s2", "content": "Beta", "priority": 4, "child_order": 2},
                    {"id": "a", "project_id": "p", "section_id": "s2", "content": "Alpha", "child_order": 1},
                    {"id": "kid", "project_id": "p", "section_id": "s2", "parent_id": "b", "content": "Kid",
                     "due": {"date": "2026-12-29"}, "labels": ["x"]},
                    {"id": "far", "project_id": "p", "content": "Far", "due": {"date": "2027-03-01"}},
                    {"id": "done", "project_id": "p", "content": "Done", "checked": true, "due": {"date": "2026-12-29"}},
                ]))
                .unwrap(),
                projects: serde_json::from_value(json!([
                    {"id": "in", "name": "Inbox", "inbox_project": true},
                    {"id": "p", "name": "Work", "child_order": 1},
                    {"id": "q", "name": "Sub", "parent_id": "p"},
                ]))
                .unwrap(),
                sections: serde_json::from_value(json!([
                    {"id": "s1", "project_id": "p", "name": "One", "section_order": 0},
                    {"id": "s2", "project_id": "p", "name": "Two", "section_order": 1},
                ]))
                .unwrap(),
                filters: Vec::new(),
                collapsed: BTreeSet::new(),
                done_subtasks: BTreeMap::from([("b".to_owned(), 2)]),
            }
        }

        fn data(&self) -> Data<'_> {
            Data {
                tasks: &self.tasks,
                projects: &self.projects,
                sections: &self.sections,
                filters: &self.filters,
                collapsed: &self.collapsed,
                done_subtasks: &self.done_subtasks,
                today: TODAY,
                user: None,
            }
        }

        /// `group: id id` per group, `>` marking each level of nesting.
        fn show(&self, view: ActiveView, options: &ViewOptions, search: &str) -> Vec<String> {
            groups(&self.data(), &view, options, search, TODAY)
                .iter()
                .map(|g| {
                    let rows: Vec<String> = g
                        .rows
                        .iter()
                        .map(|r| format!("{}{}", ">".repeat(r.depth), r.task.id))
                        .collect();
                    format!("{}: {}", g.id, rows.join(" "))
                })
                .collect()
        }
    }

    #[test]
    fn today_shows_overdue_and_dated_subtasks() {
        let f = Fixture::new();
        let shown = f.show(ActiveView::Today, &ViewOptions::default(), "");
        assert_eq!(shown, ["overdue: late", "day-2026-12-29: kid"]);
    }

    #[test]
    fn a_project_shows_sections_in_manual_order_with_nested_subtasks() {
        let mut f = Fixture::new();
        let view = || ActiveView::Project("p".into());
        let options = ViewOptions::default();
        assert_eq!(f.show(view(), &options, ""), ["unsectioned: far", "sec-s1: ", "sec-s2: a b >kid"]);
        assert_eq!(f.show(view(), &options, "kid"), ["sec-s2: kid"]);
        f.collapsed.insert("b".into());
        assert_eq!(f.show(view(), &options, "")[2], "sec-s2: a b");
    }

    #[test]
    fn a_card_holds_its_subtasks_and_counts_the_completed_ones() {
        let f = Fixture::new();
        let options = ViewOptions { layout: Layout::Board, ..Default::default() };
        let groups = groups(&f.data(), &ActiveView::Project("p".into()), &options, "", TODAY);
        assert_eq!(groups[0].title, "(No Section)");
        let cards = cards(groups[2].rows.clone());
        let ids: Vec<(&str, usize)> = cards.iter().map(|(r, under)| (r.task.id.as_str(), under.len())).collect();
        assert_eq!(ids, [("a", 0), ("b", 1)]);
        assert_eq!((cards[1].0.done, cards[1].0.children), (2, 1));
    }

    #[test]
    fn a_project_starts_in_the_layout_of_the_account() {
        let mut f = Fixture::new();
        f.projects[1].view_style = Some("board".into());
        let layout = |view| ViewOptions::initial(&view, &f.projects).layout;
        assert_eq!(layout(ActiveView::Project("p".into())), Layout::Board);
        assert_eq!(layout(ActiveView::Inbox), Layout::List);
        assert_eq!(layout(ActiveView::Today), Layout::List);
        let changed = ViewOptions { group_by: GroupBy::Deadline, layout: Layout::Board, ..Default::default() };
        assert_eq!(changed.changes(), 1);
    }

    #[test]
    fn upcoming_lists_a_week_of_days_and_everything_later() {
        let f = Fixture::new();
        let shown = f.show(ActiveView::Upcoming, &ViewOptions::default(), "");
        assert_eq!(shown.len(), 1 + 7 + 1);
        assert_eq!(shown[0], "overdue: late");
        assert_eq!(shown[8], "day-2027-03-01: far");
    }

    #[test]
    fn options_group_sort_and_narrow() {
        let f = Fixture::new();
        let view = || ActiveView::Project("p".into());
        let by = |group_by, sort_by, descending| ViewOptions { group_by, sort_by, descending, ..Default::default() };
        assert_eq!(
            f.show(view(), &by(GroupBy::Priority, SortBy::Name, false), ""),
            ["prio-4: b", "prio-1: a far kid"]
        );
        assert_eq!(f.show(view(), &by(GroupBy::None, SortBy::Name, true), ""), ["all: far b >kid a"]);
        // No date sorts last either way.
        assert_eq!(f.show(view(), &by(GroupBy::None, SortBy::Date, true), "a"), ["all: far a b"]);
        let only = ViewOptions { only_label: Some("x".into()), ..Default::default() };
        assert_eq!(f.show(view(), &only, ""), ["sec-s2: kid"]);
    }

    #[test]
    fn filters_split_into_their_lists() {
        let f = Fixture::new();
        let shown = f.show(ActiveView::Query("overdue, @x".into()), &ViewOptions::default(), "");
        assert_eq!(shown, ["list-0: late", "list-1: kid"]);
        assert!(query_error(&f.data(), &ActiveView::Query("huh".into())).is_some());
        assert_eq!(count(&f.data(), &ActiveView::Filter("p1".into())), 1);
    }

    #[test]
    fn projects_form_a_tree_that_collapses() {
        let f = Fixture::new();
        let names = |c: &BTreeSet<String>| -> Vec<(String, usize)> {
            project_tree(&f.projects, c).into_iter().map(|(p, d, _)| (p.name, d)).collect()
        };
        assert_eq!(names(&BTreeSet::new()), [("Work".to_owned(), 0), ("Sub".to_owned(), 1)]);
        assert_eq!(names(&BTreeSet::from(["p".to_owned()])).len(), 1);
    }
}
