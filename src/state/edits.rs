//! Changes to tasks, filters and labels. Every change shows at once, is sent to the server, and is
//! rolled back if the server refuses it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nsh_base::alert_dialog;
use nsh_core::prelude::*;

use super::{ActiveView, AppState, PendingUndoKind, run_io, today_ymd};
use crate::api::{
    ApiError, CreateLabelRequest, Deadline, Due, Filter, MoveTaskRequest, Task, TaskDuration,
    TodoistClient, UpdateTaskRequest,
};
use crate::dates;
use crate::lists::{self, Data, Group, Place, ViewOptions};

/// One change to one task.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    Content(String),
    Description(String),
    /// A date phrase, or no date.
    Due(Option<String>),
    /// `YYYY-MM-DD`, or none.
    Deadline(Option<String>),
    /// Minutes, or none.
    Duration(Option<u32>),
    Priority(u8),
    Labels(Vec<String>),
    Order(i32),
    Move(MoveTaskRequest),
}

/// The phrase that puts `task` on `day` and keeps its time and its repetition.
pub fn reschedule_phrase(task: &Task, day: &str) -> String {
    match &task.due {
        Some(due) if due.is_recurring && !due.string.is_empty() => {
            let typed = due.string.as_str();
            // The old start goes; a starting time and an end ("until", "for") stay.
            let start = [" starting ", " from "]
                .iter()
                .filter_map(|word| typed.find(word))
                .find(|at| !typed[*at..].starts_with(" starting at "));
            let Some(start) = start else { return format!("{typed} starting {day}") };
            let end = [" until ", " ending ", " for "]
                .iter()
                .filter_map(|word| typed[start..].find(word))
                .min()
                .map_or("", |at| &typed[start + at..]);
            format!("{} starting {day}{end}", &typed[..start])
        }
        _ => match task.due_time() {
            Some(time) => format!("{day} at {time}"),
            None => day.to_owned(),
        },
    }
}

/// The phrase that restores the due date `task` has.
fn due_phrase(task: &Task) -> Option<String> {
    task.due_date_ymd().map(|day| reschedule_phrase(task, day))
}

impl Edit {
    fn apply(&self, task: &mut Task) {
        match self {
            Self::Content(text) => task.content.clone_from(text),
            Self::Description(text) => task.description.clone_from(text),
            Self::Due(None) => task.due = None,
            Self::Due(Some(phrase)) => {
                // What only the server understands shows once it answers.
                let today = chrono::Local::now().date_naive();
                if let Some(due) = dates::parse_due(phrase, today) {
                    let day = due.date.format("%Y-%m-%d").to_string();
                    task.due = Some(Due {
                        date: due.time.map_or(day.clone(), |t| format!("{day}T{}", t.format("%H:%M:%S"))),
                        string: phrase.clone(),
                        is_recurring: due.recurrence.is_some(),
                        ..Default::default()
                    });
                }
            }
            Self::Deadline(date) => {
                task.deadline = date.clone().map(|date| Deadline { date, ..Default::default() });
            }
            Self::Duration(minutes) => {
                task.duration = minutes.map(|amount| TaskDuration { amount, unit: "minute".into() });
            }
            Self::Priority(p) => task.priority = *p,
            Self::Labels(labels) => task.labels.clone_from(labels),
            Self::Order(order) => task.child_order = *order,
            Self::Move(_) => {} // Needs the other lists: `AppState::apply`.
        }
    }

    fn inverse(&self, task: &Task) -> Self {
        match self {
            Self::Content(_) => Self::Content(task.content.clone()),
            Self::Description(_) => Self::Description(task.description.clone()),
            Self::Due(_) => Self::Due(due_phrase(task)),
            Self::Deadline(_) => Self::Deadline(task.deadline_date_ymd().map(str::to_owned)),
            Self::Duration(_) => Self::Duration(task.duration_minutes()),
            Self::Priority(_) => Self::Priority(task.priority),
            Self::Labels(_) => Self::Labels(task.labels.clone()),
            Self::Order(_) => Self::Order(task.child_order),
            Self::Move(_) => Self::Move(match &task.parent_id {
                Some(parent) => MoveTaskRequest::ParentId(parent.clone()),
                None => MoveTaskRequest::into_place(task.project_id.clone(), task.section_id.clone()),
            }),
        }
    }

    async fn send(self, client: &TodoistClient, id: &str) -> Result<Task, ApiError> {
        let mut request = UpdateTaskRequest::default();
        match self {
            Self::Move(to) => return client.move_task(id, &to).await,
            Self::Content(text) => request.content = Some(text),
            Self::Description(text) => request.description = Some(text),
            Self::Due(phrase) => {
                request.due_string = Some(phrase.unwrap_or_else(|| "no date".to_owned()));
            }
            Self::Deadline(date) => request.deadline_date = Some(date),
            Self::Duration(minutes) => {
                request.duration = Some(minutes);
                request.duration_unit = Some(minutes.map(|_| "minute".to_owned()));
            }
            Self::Priority(p) => request.priority = Some(p),
            Self::Labels(labels) => request.labels = Some(labels),
            Self::Order(order) => request.child_order = Some(order),
        }
        client.update_task(id, &request).await
    }
}

/// Which tasks a date picked in the date dialog is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateTarget {
    Tasks(Vec<String>),
    QuickAdd,
}

/// The dialog that edits a saved filter or a label.
#[derive(Debug, Clone, PartialEq)]
pub enum Editor {
    Filter(Filter),
    Label { id: String, old_name: String },
}

fn plural(n: usize, what: &str) -> String {
    match n {
        1 => format!("1 task {what}"),
        n => format!("{n} tasks {what}"),
    }
}

impl AppState {
    /// Runs `read` on what the lists are made from; reactive to all of it.
    pub fn with_data<R>(self, read: impl FnOnce(&Data<'_>) -> R) -> R {
        let today = today_ymd();
        let profile = self.profile.get();
        let (user, done_subtasks) = (profile.id.as_deref(), &profile.done_subtasks);
        self.tasks.with(|tasks| {
            self.projects.with(|projects| {
                self.sections.with(|sections| {
                    self.filters.with(|filters| {
                        self.collapsed.with(|collapsed| {
                            read(&Data {
                                tasks,
                                projects,
                                sections,
                                filters,
                                collapsed,
                                done_subtasks,
                                today: &today,
                                user,
                            })
                        })
                    })
                })
            })
        })
    }

    pub fn count(self, view: &ActiveView) -> usize {
        self.with_data(|data| lists::count(data, view))
    }

    /// The groups on screen.
    pub fn groups(self) -> Vec<Group> {
        let (view, options) = (self.active_view.get(), self.options());
        let (search, from) = (self.search_query.get(), self.upcoming_from.get());
        self.with_data(|data| lists::groups(data, &view, &options, &search, &from))
    }

    pub fn options(self) -> ViewOptions {
        let view = self.active_view.get();
        let chosen = self.view_options.with(|all| all.get(&view.key()).cloned());
        chosen.unwrap_or_else(|| self.projects.with(|projects| ViewOptions::initial(&view, projects)))
    }

    pub fn set_options(self, change: impl FnOnce(&mut ViewOptions)) {
        Self::animate_ui();
        let view = self.active_view.get_untracked();
        let key = view.key();
        let initial = self.projects.with_untracked(|projects| ViewOptions::initial(&view, projects));
        self.view_options.update(|all| {
            let options = all.entry(key.clone()).or_insert_with(|| initial.clone());
            change(options);
            if *options == initial {
                all.remove(&key);
            }
        });
        self.save_json("view_options", self.view_options.get_untracked());
    }

    /// Tasks completed today, here or elsewhere, if the server said.
    pub fn done_today(self) -> Option<u32> {
        self.profile.get().done_on(&today_ymd())
    }

    /// Counts tasks just completed; the next sync brings the server's own number.
    fn count_done(self, more: usize) {
        let today = today_ymd();
        self.profile.update(|p| {
            if let Some(done) = p.done_on(&today) {
                p.done = Some((today, done + more as u32));
            }
        });
    }

    /// Counts sub-tasks that were just completed (1) or opened again (-1) for their parents.
    pub(super) fn count_subtasks(self, tasks: &[Task], by: i32) {
        let open = self.selected_task_id.get_untracked();
        batch(|| {
            for task in tasks {
                let Some(parent) = &task.parent_id else { continue };
                self.profile.update(|p| {
                    let done = p.done_subtasks.entry(parent.clone()).or_default();
                    *done = done.saturating_add_signed(by);
                });
                if open.as_ref() == Some(parent) {
                    self.done_children.update(|list| {
                        list.retain(|t| t.id != task.id);
                        if by > 0 {
                            list.insert(0, task.clone());
                        }
                    });
                }
            }
        });
    }

    pub fn change_daily_goal(self, by: i32) {
        let Some(client) = self.client() else { return };
        let before = self.daily_goal.get_untracked();
        let goal = before.saturating_add_signed(by).clamp(1, 50);
        if goal == before {
            return;
        }
        self.daily_goal.set(goal);
        self.spawn(async move {
            match self.write(async move { client.set_daily_goal(goal).await }).await {
                Ok(()) => self.save_json("daily_goal", goal),
                Err(error) => batch(|| {
                    self.daily_goal.set(before);
                    self.error_banner.set(Some(format!("Couldn't change the daily goal: {error}")));
                }),
            }
        });
    }

    pub fn save_json<T: serde::Serialize + Send + 'static>(self, key: &'static str, value: T) {
        self.spawn(async move {
            self.with_cache(move |cache| {
                let _ = cache.set_json(key, &value);
            })
            .await;
        });
    }

    /// Folds or unfolds the sub-tasks of a task, or the sub-projects of a project.
    pub fn toggle_collapsed(self, id: &str) {
        Self::animate_ui();
        self.collapsed.update(|set| {
            if !set.remove(id) {
                set.insert(id.to_owned());
            }
        });
        self.save_json("collapsed", self.collapsed.get_untracked());
    }

    pub fn task(self, id: &str) -> Option<Task> {
        self.tasks.with_untracked(|list| list.iter().find(|t| t.id == id).cloned())
    }

    /// Runs one server write. A sync that overlaps it is not trusted: it may predate the write.
    pub(super) async fn write<T: Send + 'static>(
        self,
        request: impl Future<Output = Result<T, ApiError>> + Send + 'static,
    ) -> Result<T, String> {
        self.writes.update(|(running, count)| {
            *running += 1;
            *count += 1;
        });
        let result = run_io(request).await;
        self.writes.update(|(running, _)| *running -= 1);
        result.and_then(|r| r.map_err(|e| e.to_string()))
    }

    fn apply(self, id: &str, edit: &Edit) {
        let sections = self.sections.get_untracked();
        self.tasks.update(|list| {
            if let Edit::Move(to) = edit {
                let place = match to {
                    MoveTaskRequest::ProjectId(p) => Some((p.clone(), None, None)),
                    MoveTaskRequest::SectionId(s) => sections
                        .iter()
                        .find(|x| x.id == *s)
                        .map(|x| (x.project_id.clone(), Some(s.clone()), None)),
                    MoveTaskRequest::ParentId(p) => list
                        .iter()
                        .find(|t| t.id == *p)
                        .map(|t| (t.project_id.clone(), t.section_id.clone(), Some(p.clone()))),
                };
                let Some((project, section, parent)) = place else { return };
                let family: BTreeSet<String> =
                    lists::family(list, id).into_iter().map(|t| t.id).collect();
                for task in list.iter_mut().filter(|t| family.contains(&t.id)) {
                    task.project_id.clone_from(&project);
                    task.section_id.clone_from(&section);
                    if task.id == id {
                        task.parent_id.clone_from(&parent);
                    }
                }
            } else if let Some(task) = list.iter_mut().find(|t| t.id == id) {
                edit.apply(task);
            }
        });
    }

    fn replace_tasks(self, updated: Vec<Task>) {
        self.tasks.update(|list| {
            for task in &updated {
                if let Some(slot) = list.iter_mut().find(|t| t.id == task.id) {
                    slot.clone_from(task);
                }
            }
        });
        self.spawn(async move {
            self.with_cache(move |cache| {
                for task in &updated {
                    let _ = cache.upsert_task(task);
                }
            })
            .await;
        });
    }

    /// Applies `edits`; with a `message`, a toast offers to undo them.
    pub fn edit_tasks(self, edits: Vec<(String, Edit)>, message: Option<String>) {
        self.edit_tasks_or(edits, message, || {});
    }

    /// Like [`Self::edit_tasks`]; `refused` runs once the edits are rolled back.
    pub(super) fn edit_tasks_or(
        self,
        edits: Vec<(String, Edit)>,
        message: Option<String>,
        refused: impl FnOnce() + 'static,
    ) {
        let Some(client) = self.client() else { return };
        if edits.is_empty() {
            return;
        }
        let before = self.tasks.get_untracked();
        let inverse: Vec<(String, Edit)> = edits
            .iter()
            .rev()
            .filter_map(|(id, edit)| {
                let task = before.iter().find(|t| t.id == *id)?;
                Some((id.clone(), edit.inverse(task)))
            })
            .collect();
        Self::animate_ui();
        batch(|| {
            self.error_banner.set(None);
            for (id, edit) in &edits {
                self.apply(id, edit);
            }
            if let Some(message) = message {
                self.show_undo_toast(message, PendingUndoKind::Edit(inverse));
            }
        });
        self.spawn(async move {
            let ids: BTreeSet<String> = edits.iter().map(|(id, _)| id.clone()).collect();
            let result = self
                .write(async move {
                    let mut updated: BTreeMap<String, Task> = BTreeMap::new();
                    for (id, edit) in edits {
                        let task = edit.send(&client, &id).await?;
                        updated.insert(id, task);
                    }
                    Ok(updated.into_values().collect::<Vec<Task>>())
                })
                .await;
            match result {
                // Another change is under way: its answer, or the next sync, is newer than this.
                Ok(_) if self.writes.get_untracked().0 > 0 => {}
                Ok(updated) => self.replace_tasks(updated),
                Err(error) => {
                    let old = before.into_iter().filter(|t| ids.contains(&t.id)).collect();
                    self.replace_tasks(old);
                    self.error_banner.set(Some(format!("Couldn't save the change: {error}")));
                    refused();
                    // Part of it may have gone through.
                    self.sync_quietly();
                }
            }
        });
    }

    fn edit_each(self, ids: &[String], what: &str, edit: impl Fn(&Task) -> Option<Edit>) {
        let edits: Vec<(String, Edit)> = ids
            .iter()
            .filter_map(|id| Some((id.clone(), edit(&self.task(id)?)?)))
            .collect();
        let message = plural(edits.len(), what);
        self.edit_tasks(edits, Some(message));
    }

    pub fn set_priority(self, ids: &[String], priority: u8) {
        self.edit_each(ids, "reprioritized", |t| {
            (t.priority != priority).then_some(Edit::Priority(priority))
        });
    }

    /// Moves the tasks to `day` (`YYYY-MM-DD`), keeping times and repetition.
    pub fn move_to_day(self, ids: &[String], day: &str) {
        self.edit_each(ids, "rescheduled", |t| {
            (t.due_date_ymd() != Some(day)).then(|| Edit::Due(Some(reschedule_phrase(t, day))))
        });
    }

    /// Sets a typed date phrase, or removes the date.
    pub fn set_due(self, ids: &[String], phrase: Option<&str>) {
        self.edit_each(ids, "rescheduled", |_| Some(Edit::Due(phrase.map(str::to_owned))));
    }

    pub fn set_duration(self, ids: &[String], minutes: Option<u32>) {
        self.edit_each(ids, "updated", |_| Some(Edit::Duration(minutes)));
    }

    /// Adds the label where it is missing, or removes it when every task has it.
    pub fn toggle_label(self, ids: &[String], label: &str) {
        let all = ids
            .iter()
            .filter_map(|id| self.task(id))
            .all(|t| t.labels.iter().any(|l| l == label));
        self.edit_each(ids, "relabeled", |t| {
            let mut labels = t.labels.clone();
            labels.retain(|l| l != label);
            if !all {
                labels.push(label.to_owned());
            }
            (labels != t.labels).then_some(Edit::Labels(labels))
        });
    }

    /// Moves the overdue ones among `ids` to today.
    pub fn reschedule_overdue(self, ids: &[String]) {
        let today = today_ymd();
        let late: Vec<String> = ids
            .iter()
            .filter(|id| self.task(id).is_some_and(|t| t.is_open() && super::is_overdue(&t, &today)))
            .cloned()
            .collect();
        self.move_to_day(&late, &today);
    }

    /// Moves every overdue task to today, in whichever project.
    pub fn reschedule_all_overdue(self) {
        let all: Vec<String> = self.tasks.with_untracked(|l| l.iter().map(|t| t.id.clone()).collect());
        self.reschedule_overdue(&all);
    }

    fn move_edit(self, task: &Task, to: MoveTaskRequest) -> Option<Edit> {
        let edit = Edit::Move(to);
        (edit != edit.inverse(task)).then_some(edit)
    }

    /// Drops the tasks on a group.
    pub fn drop_on_place(self, ids: &[String], place: &Place) {
        match place {
            Place::Nowhere => {}
            Place::Day(day) => self.move_to_day(ids, day),
            Place::NoDate => self.set_due(ids, None),
            Place::Priority(p) => self.set_priority(ids, *p),
            Place::Label(label) => self.edit_each(ids, "relabeled", |t| {
                (!t.labels.contains(label))
                    .then(|| Edit::Labels(t.labels.iter().chain([label]).cloned().collect()))
            }),
            Place::Project(id) => self.edit_each(ids, "moved", |t| {
                (t.project_id != *id).then(|| Edit::Move(MoveTaskRequest::ProjectId(id.clone())))
            }),
            Place::Section { project_id, section_id } => self.edit_each(ids, "moved", |t| {
                self.move_edit(t, MoveTaskRequest::into_place(project_id.clone(), section_id.clone()))
            }),
        }
    }

    /// Drops the tasks next to `target`, as its siblings.
    pub fn drop_beside(self, ids: &[String], target: &str, after: bool) {
        self.place_beside(ids, target, after, Some(plural(ids.len(), "moved")));
    }

    fn place_beside(self, ids: &[String], target: &str, after: bool, message: Option<String>) {
        let all = self.tasks.get_untracked();
        let Some(anchor) = all.iter().find(|t| t.id == target) else { return };
        // A task cannot go inside itself.
        let inside = ids
            .iter()
            .any(|id| lists::family(&all, id).iter().any(|t| t.id == target));
        if inside {
            return;
        }
        let to = match &anchor.parent_id {
            Some(parent) => MoveTaskRequest::ParentId(parent.clone()),
            None => MoveTaskRequest::into_place(anchor.project_id.clone(), anchor.section_id.clone()),
        };
        let mut siblings: Vec<&Task> = all
            .iter()
            .filter(|t| t.is_open() && !ids.contains(&t.id))
            .filter(|t| {
                t.project_id == anchor.project_id
                    && t.section_id == anchor.section_id
                    && t.parent_id == anchor.parent_id
            })
            .collect();
        siblings.sort_by_key(|t| t.child_order);
        let at = siblings.iter().position(|t| t.id == target).unwrap_or(0) + usize::from(after);
        let moved: Vec<&Task> = ids.iter().filter_map(|id| all.iter().find(|t| t.id == *id)).collect();
        let mut edits: Vec<(String, Edit)> = moved
            .iter()
            .filter_map(|t| Some((t.id.clone(), self.move_edit(t, to.clone())?)))
            .collect();
        siblings.splice(at..at, moved.iter().copied());
        edits.extend(
            siblings
                .iter()
                .zip(1..)
                .filter(|(t, order)| t.child_order != *order)
                .map(|(t, order)| (t.id.clone(), Edit::Order(order))),
        );
        self.edit_tasks(edits, message);
    }

    /// Puts a new task before its siblings.
    pub(super) fn move_to_top(self, id: &str) {
        let Some(task) = self.task(id) else { return };
        let first = self.tasks.with_untracked(|all| {
            all.iter()
                .filter(|t| t.is_open() && t.id != id && t.parent_id == task.parent_id)
                .filter(|t| t.project_id == task.project_id && t.section_id == task.section_id)
                .min_by_key(|t| t.child_order)
                .map(|t| t.id.clone())
        });
        if let Some(first) = first {
            self.place_beside(&[id.to_owned()], &first, false, None);
        }
    }

    /// Makes the tasks sub-tasks of the task shown above them.
    pub fn indent(self, ids: &[String]) {
        let rows: Vec<_> = self.groups().into_iter().flat_map(|g| g.rows).collect();
        let Some(at) = rows.iter().position(|r| ids.contains(&r.task.id)) else { return };
        let depth = rows[at].depth;
        let above = rows[..at].iter().rev().take_while(|r| r.depth >= depth).find(|r| r.depth == depth);
        if let Some(parent) = above.map(|r| r.task.id.clone()) {
            self.edit_each(ids, "moved", |t| {
                self.move_edit(t, MoveTaskRequest::ParentId(parent.clone()))
            });
        }
    }

    /// Moves sub-tasks one level up.
    pub fn outdent(self, ids: &[String]) {
        self.edit_each(ids, "moved", |t| {
            let parent = self.task(t.parent_id.as_ref()?)?;
            Some(Edit::Move(match parent.parent_id {
                Some(grandparent) => MoveTaskRequest::ParentId(grandparent),
                None => MoveTaskRequest::into_place(parent.project_id, parent.section_id),
            }))
        });
    }

    /// Completes the tasks and everything under them; repeating tasks move to their next date.
    pub fn complete_tasks(self, ids: &[String]) {
        self.complete(ids, false);
    }

    /// Completes the tasks, ending the repetition of repeating ones.
    pub fn complete_forever(self, ids: &[String]) {
        self.complete(ids, true);
    }

    fn complete(self, ids: &[String], forever: bool) {
        let Some(client) = self.client() else { return };
        self.save_inspector();
        let all = self.tasks.get_untracked();
        let today = chrono::Local::now().date_naive();
        let (repeating, single): (Vec<Task>, Vec<Task>) = ids
            .iter()
            .filter_map(|id| all.iter().find(|t| t.id == *id).cloned())
            .filter(|t| !t.is_note())
            .partition(|t| !forever && t.due.as_ref().is_some_and(|d| d.is_recurring));
        let mut gone: Vec<Task> = Vec::new();
        for task in &single {
            for member in lists::family(&all, &task.id) {
                if !gone.iter().any(|t| t.id == member.id) {
                    gone.push(member);
                }
            }
        }
        if gone.is_empty() && repeating.is_empty() {
            return;
        }
        let undo = PendingUndoKind::Complete {
            tasks: gone.clone(),
            closed: single.iter().map(|t| t.id.clone()).collect(),
            dates: repeating.iter().map(|t| (t.id.clone(), Edit::Due(due_phrase(t)))).collect(),
        };
        Self::animate_ui();
        batch(|| {
            self.error_banner.set(None);
            self.forget(&gone);
            self.count_subtasks(&single, 1);
            self.tasks.update(|list| {
                for task in list.iter_mut().filter(|t| repeating.iter().any(|r| r.id == t.id)) {
                    let rule = task.due.as_ref().and_then(|d| dates::parse_due(&d.string, today));
                    let day = task.due_date_ymd().and_then(|d| d.parse().ok());
                    let from_completion = rule.as_ref().is_some_and(|r| r.from_completion);
                    if let (Some(rule), Some(day)) = (rule.and_then(|d| d.recurrence), day) {
                        let day = if from_completion { today } else { day };
                        let next = dates::next_occurrence(&rule, day, today).format("%Y-%m-%d");
                        if let Some(due) = task.due.as_mut() {
                            due.date.replace_range(..10, &next.to_string());
                            due.datetime = None;
                        }
                    }
                }
            });
            self.show_undo_toast(plural(single.len() + repeating.len(), "completed"), undo);
        });
        let completed = single.len() + repeating.len();
        let counted = single.clone();
        self.spawn(async move {
            let result = self
                .write(async move {
                    let mut updated = Vec::new();
                    for task in &single {
                        if task.due.as_ref().is_some_and(|d| d.is_recurring) {
                            client.complete_forever(&task.id).await?;
                        } else {
                            client.close_task(&task.id).await?;
                        }
                    }
                    for task in &repeating {
                        client.close_task(&task.id).await?;
                        updated.push(client.get_task(&task.id).await?);
                    }
                    Ok(updated)
                })
                .await;
            match result {
                Ok(updated) => {
                    self.replace_tasks(updated);
                    self.count_done(completed);
                }
                Err(error) => {
                    self.remember(gone);
                    self.count_subtasks(&counted, -1);
                    self.error_banner.set(Some(format!("Couldn't complete the task: {error}")));
                    self.sync_quietly();
                }
            }
        });
    }

    /// Takes tasks off the lists and out of the cache.
    fn forget(self, gone: &[Task]) {
        let ids: BTreeSet<String> = gone.iter().map(|t| t.id.clone()).collect();
        if self.selected_task_id.get_untracked().is_some_and(|id| ids.contains(&id)) {
            self.selected_task_id.set(None);
        }
        self.selection.update(|s| s.retain(|id| !ids.contains(id)));
        self.tasks.update(|list| list.retain(|t| !ids.contains(&t.id)));
        self.spawn(async move {
            self.with_cache(move |cache| {
                for id in &ids {
                    let _ = cache.remove_task(id);
                }
            })
            .await;
        });
    }

    /// Puts tasks back.
    fn remember(self, tasks: Vec<Task>) {
        self.tasks.update(|list| {
            list.retain(|t| !tasks.iter().any(|x| x.id == t.id));
            list.extend(tasks.iter().cloned());
        });
        self.spawn(async move {
            self.with_cache(move |cache| {
                for task in &tasks {
                    let _ = cache.upsert_task(task);
                }
            })
            .await;
        });
    }

    /// Removes the tasks and what is under them. The server hears of it when the toast is gone.
    pub fn delete_tasks(self, ids: &[String]) {
        let Some(client) = self.client() else { return };
        let all = self.tasks.get_untracked();
        let gone: Vec<Task> = ids.iter().flat_map(|id| lists::family(&all, id)).collect();
        if gone.is_empty() {
            return;
        }
        let roots = ids.to_vec();
        let settled = roots.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        Self::animate_ui();
        batch(|| {
            self.error_banner.set(None);
            self.pending_deletes.update(|set| set.extend(gone.iter().map(|t| t.id.clone())));
            self.unsent_deletes.update(|map| {
                for id in ids {
                    let family = lists::family(&all, id).into_iter().map(|t| t.id).collect();
                    map.insert(id.clone(), family);
                }
            });
            self.save_json("unsent_deletes", self.unsent_deletes.get_untracked());
            self.forget(&gone);
            self.show_undo_toast(
                plural(ids.len(), "deleted"),
                PendingUndoKind::Delete { tasks: gone.clone(), cancelled: cancelled.clone() },
            );
        });
        let wait = self.config.get_untracked().undo_window;
        self.spawn(async move {
            let flag = cancelled.clone();
            let _ = run_io(tokio::time::sleep(wait)).await;
            let result = self
                .write(async move {
                    // From here on it is too late to undo.
                    if flag.swap(true, Ordering::SeqCst) {
                        return Ok(());
                    }
                    for id in &roots {
                        client.delete_task(id).await?;
                    }
                    Ok(())
                })
                .await;
            self.delete_is_settled(&settled);
            if let Err(error) = result {
                self.remember(gone);
                self.error_banner.set(Some(format!("Couldn't delete the task: {error}")));
            }
        });
    }

    /// The server has deleted these tasks, or they are back.
    pub(super) fn delete_is_settled(self, roots: &[String]) {
        let mut unsent = self.unsent_deletes.get_untracked();
        let ids: BTreeSet<String> = roots.iter().filter_map(|id| unsent.remove(id)).flatten().collect();
        if ids.is_empty() {
            return;
        }
        self.pending_deletes.update(|set| set.retain(|id| !ids.contains(id)));
        self.unsent_deletes.set(unsent.clone());
        self.save_json("unsent_deletes", unsent);
    }

    fn show_undo_toast(self, message: String, kind: PendingUndoKind) {
        let id = self.undo_counter.get_untracked() + 1;
        self.undo_counter.set(id);
        self.undo_toast.set(Some(super::UndoToast { id, message, kind }));
        self.later(self.config.get_untracked().undo_window, move || {
            if self.undo_toast.get_untracked().is_some_and(|toast| toast.id == id) {
                self.dismiss_undo_toast();
            }
        });
    }

    pub fn dismiss_undo_toast(self) {
        Self::animate_ui();
        self.undo_toast.set(None);
    }

    pub fn trigger_undo(self) {
        let Some(toast) = self.undo_toast.get_untracked() else { return };
        self.dismiss_undo_toast();
        match toast.kind {
            PendingUndoKind::Edit(edits) => self.edit_tasks(edits, None),
            PendingUndoKind::Delete { tasks, cancelled } => {
                if !cancelled.swap(true, Ordering::SeqCst) {
                    let ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
                    self.delete_is_settled(&ids);
                    self.remember(tasks);
                }
            }
            PendingUndoKind::Complete { tasks, closed, dates } => {
                self.edit_tasks(dates, None);
                let Some(client) = self.client() else { return };
                if closed.is_empty() {
                    return;
                }
                let reopened: Vec<Task> = tasks.iter().filter(|t| closed.contains(&t.id)).cloned().collect();
                self.remember(tasks);
                self.count_subtasks(&reopened, -1);
                self.spawn(async move {
                    let result = self
                        .write(async move {
                            for id in &closed {
                                client.reopen_task(id).await?;
                            }
                            Ok(())
                        })
                        .await;
                    if let Err(error) = result {
                        self.error_banner.set(Some(format!("Couldn't reopen the task: {error}")));
                    }
                    self.sync_quietly();
                });
            }
        }
    }

    // Selection and keyboard

    /// What a keyboard command acts on: the selection, else the open or highlighted task.
    pub fn targets(self) -> Vec<String> {
        let selection = self.selection.get_untracked();
        if !selection.is_empty() {
            return self.visible_ids().into_iter().filter(|id| selection.contains(id)).collect();
        }
        self.selected_task_id
            .get_untracked()
            .or_else(|| self.cursor.get_untracked())
            .filter(|id| self.task(id).is_some())
            .into_iter()
            .collect()
    }

    /// `id`, or the whole selection when `id` is part of it.
    pub fn with_selection(self, id: &str) -> Vec<String> {
        if self.selection.get_untracked().contains(id) {
            self.targets()
        } else {
            vec![id.to_owned()]
        }
    }

    pub fn visible_ids(self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let folded = self.collapsed.get_untracked();
        let groups = self.groups().into_iter().filter(|g| !folded.contains(&g.id));
        let rows = groups.flat_map(|g| g.rows).map(|r| r.task.id);
        rows.filter(|id| seen.insert(id.clone())).collect()
    }

    /// Highlights a task for the keyboard.
    pub fn highlight(self, id: String) {
        if let Some(at) = self.visible_ids().iter().position(|x| *x == id) {
            self.cursor_at.set(at);
        }
        self.cursor.set(Some(id));
    }

    pub fn move_cursor(self, by: isize) {
        if self.selected_task_id.get_untracked().is_some() {
            return self.open_neighbor(by);
        }
        let ids = self.visible_ids();
        let Some(last) = ids.len().checked_sub(1) else { return };
        let next = match self.cursor.get_untracked() {
            Some(id) => match ids.iter().position(|x| *x == id) {
                Some(at) => at.saturating_add_signed(by).min(last),
                // Its task left the list: the next one took its place.
                None => {
                    let at = self.cursor_at.get_untracked();
                    if by > 0 { at.min(last) } else { at.saturating_sub(1).min(last) }
                }
            },
            None if by > 0 => 0,
            None => last,
        };
        self.cursor_at.set(next);
        self.cursor.set(Some(ids[next].clone()));
    }

    /// Runs `change`; if that takes the highlighted task off the list, its neighbor is next.
    pub fn keep_place(self, change: impl FnOnce(Self)) {
        let before = self.visible_ids();
        change(self);
        let Some(id) = self.cursor.get_untracked() else { return };
        let Some(at) = before.iter().position(|x| *x == id) else { return };
        let now = self.visible_ids();
        if now.contains(&id) {
            return;
        }
        let next = before[at..].iter().chain(before[..at].iter().rev()).find(|x| now.contains(x));
        match next {
            Some(next) => self.highlight(next.clone()),
            None => self.cursor.set(None),
        }
    }

    pub fn toggle_selected(self, id: &str) {
        self.cursor.set(Some(id.to_owned()));
        self.selection.update(|set| {
            if !set.remove(id) {
                set.insert(id.to_owned());
            }
        });
    }

    /// Selects everything from the highlighted task to `id`.
    pub fn select_to(self, id: &str) {
        let ids = self.visible_ids();
        let at = |id: &str| ids.iter().position(|x| x == id);
        let Some(to) = at(id) else { return };
        let from = self.cursor.get_untracked().and_then(|c| at(&c)).unwrap_or(to);
        self.selection
            .update(|set| set.extend(ids[from.min(to)..=from.max(to)].iter().cloned()));
    }

    /// Folds every section and every task with sub-tasks on screen, or unfolds them all.
    pub fn toggle_all_folds(self) {
        let groups = self.groups();
        let mut ids: Vec<String> =
            groups.iter().map(|g| g.id.clone()).filter(|id| id.starts_with("sec-")).collect();
        let rows = groups.iter().flat_map(|g| &g.rows);
        ids.extend(rows.filter(|r| r.children > 0).map(|r| r.task.id.clone()));
        let fold = !ids.iter().any(|id| self.collapsed.get_untracked().contains(id));
        Self::animate_ui();
        self.collapsed.update(|set| {
            for id in ids {
                if fold {
                    set.insert(id);
                } else {
                    set.remove(&id);
                }
            }
        });
        self.save_json("collapsed", self.collapsed.get_untracked());
    }

    pub fn copy_link(self, id: &str) {
        let _ = set_clipboard_text(format!("https://app.todoist.com/app/task/{id}"));
    }

    /// Shows a task where it lives.
    pub fn open_in_project(self, id: &str) {
        let Some(task) = self.task(id) else { return };
        let inbox = self.projects.with_untracked(|p| super::inbox_project_id(p) == Some(&task.project_id));
        self.set_view(if inbox { ActiveView::Inbox } else { ActiveView::Project(task.project_id) });
        self.cursor.set(Some(id.to_owned()));
    }

    /// Moves the week Upcoming starts with; never before today.
    pub fn move_week(self, days: i64) {
        let from: chrono::NaiveDate = self.week_from.get_untracked().parse().unwrap_or_default();
        // The past is only what is overdue, which the first page shows.
        let to = (from + chrono::Duration::days(days)).format("%Y-%m-%d").to_string().max(today_ymd());
        Self::animate_ui();
        batch(|| {
            self.upcoming_from.set(to.clone());
            self.week_from.set(to);
        });
    }

    pub fn show_today(self) {
        batch(|| {
            self.upcoming_from.set(today_ymd());
            self.week_from.set(today_ymd());
        });
    }

    /// What is typed in Quick Add, read as a task.
    pub fn parse_draft(self, content: &str) -> crate::api::ParsedQuickAdd {
        let dates = !self.quick_add_plain.get();
        self.projects.with(|projects| crate::api::parse_quick_add_with(content, projects, dates))
    }

    pub fn pick_date(self, target: DateTarget) {
        batch(|| {
            self.date_text.set(String::new());
            self.calendar_month.set(super::this_month());
            self.date_target.set(Some(target));
        });
    }

    // Filters

    pub fn save_filter(self, filter: Filter) {
        let Some(client) = self.client() else { return };
        self.spawn(async move {
            match self.write(async move { client.save_filter(filter).await }).await {
                Ok(saved) => batch(|| {
                    let id = saved.id.clone();
                    let is_new = self.filters.with_untracked(|l| l.iter().all(|f| f.id != id));
                    self.filters.update(|list| {
                        list.retain(|f| f.id != saved.id);
                        list.push(saved);
                        list.sort_by_key(|f| f.item_order);
                    });
                    self.editor.set(None);
                    if is_new {
                        self.set_view(ActiveView::Filter(id));
                    }
                    self.save_json("filters", self.filters.get_untracked());
                }),
                Err(error) => {
                    self.error_banner.set(Some(format!("Couldn't save the filter: {error}")));
                }
            }
        });
    }

    pub fn delete_filter(self, filter: Filter) {
        let Some(client) = self.client() else { return };
        self.spawn(async move {
            if !confirm_delete(&filter.name, "Your tasks stay as they are.").await {
                return;
            }
            let id = filter.id.clone();
            match self.write(async move { client.delete_filter(&id).await }).await {
                Ok(()) => {
                    self.filters.update(|list| list.retain(|f| f.id != filter.id));
                    self.save_json("filters", self.filters.get_untracked());
                    self.leave(&ActiveView::Filter(filter.id));
                }
                Err(error) => {
                    self.error_banner.set(Some(format!("Couldn't delete the filter: {error}")));
                }
            }
        });
    }

    fn leave(self, view: &ActiveView) {
        if self.active_view.get_untracked() == *view {
            self.set_view(ActiveView::FiltersLabels);
        }
    }

    // Labels

    pub fn edit_label(self, name: &str) {
        let label = self.labels.get_untracked().into_iter().find(|l| l.name == name);
        let id = label.as_ref().map(|l| l.id.clone()).unwrap_or_default();
        batch(|| {
            self.editor_name.set(name.to_owned());
            self.editor_color
                .set(label.and_then(|l| l.color).unwrap_or_else(|| "charcoal".to_owned()));
            self.editor.set(Some(Editor::Label { id, old_name: name.to_owned() }));
        });
    }

    pub fn edit_filter(self, filter: Filter) {
        batch(|| {
            self.editor_name.set(filter.name.clone());
            self.editor_query.set(filter.query.clone());
            self.editor_color
                .set(filter.color.clone().unwrap_or_else(|| "charcoal".to_owned()));
            self.editor.set(Some(Editor::Filter(filter)));
        });
    }

    pub fn new_filter(self, query: &str) {
        self.edit_filter(Filter {
            id: String::new(),
            name: String::new(),
            query: query.to_owned(),
            color: None,
            is_favorite: false,
            is_deleted: false,
            item_order: i32::MAX,
        });
    }

    /// Creates the label, or saves it when `id` is not empty.
    /// Favorite labels are in the sidebar. A label only typed in tasks becomes one of the account.
    pub fn toggle_label_favorite(self, name: &str) {
        let label = self.labels.get_untracked().into_iter().find(|l| l.name == name);
        let request = CreateLabelRequest {
            name: name.to_owned(),
            color: label.as_ref().and_then(|l| l.color.clone()),
            is_favorite: Some(!label.as_ref().is_some_and(|l| l.is_favorite)),
        };
        self.save_label(label.map(|l| l.id).unwrap_or_default(), name.to_owned(), request);
    }

    pub fn save_label(self, id: String, old_name: String, request: CreateLabelRequest) {
        let Some(client) = self.client() else { return };
        self.spawn(async move {
            let label_id = id.clone();
            let result = self
                .write(async move {
                    if label_id.is_empty() {
                        client.create_label(&request).await
                    } else {
                        client.update_label(&label_id, &request).await
                    }
                })
                .await;
            match result {
                Ok(label) => batch(|| {
                    let name = label.name.clone();
                    self.labels.update(|list| match list.iter_mut().find(|l| l.id == label.id) {
                        Some(slot) => *slot = label,
                        None => list.push(label),
                    });
                    if !id.is_empty() && name != old_name {
                        self.tasks.update(|list| {
                            for label in list.iter_mut().flat_map(|t| &mut t.labels) {
                                if *label == old_name {
                                    label.clone_from(&name);
                                }
                            }
                        });
                        if self.active_view.get_untracked() == ActiveView::Label(old_name) {
                            self.set_view(ActiveView::Label(name));
                        }
                    }
                    self.editor.set(None);
                }),
                Err(error) => {
                    self.error_banner.set(Some(format!("Couldn't save the label: {error}")));
                }
            }
        });
    }

    pub fn delete_label(self, name: String) {
        let Some(client) = self.client() else { return };
        let Some(label) = self.labels.get_untracked().into_iter().find(|l| l.name == name) else {
            return;
        };
        self.spawn(async move {
            if !confirm_delete(&format!("@{name}"), "The label is removed from every task.").await {
                return;
            }
            match self.write(async move { client.delete_label(&label.id).await }).await {
                Ok(()) => batch(|| {
                    self.labels.update(|list| list.retain(|l| l.name != name));
                    self.tasks.update(|list| {
                        list.iter_mut().for_each(|t| t.labels.retain(|l| *l != name));
                    });
                    self.leave(&ActiveView::Label(name));
                }),
                Err(error) => {
                    self.error_banner.set(Some(format!("Couldn't delete the label: {error}")));
                }
            }
        });
    }

    // Quick Add

    /// Fills in what adding a task at `place` means.
    pub fn draft_for(self, place: &Place) {
        let view = self.active_view.get_untracked();
        let inbox = self.projects.with_untracked(|p| super::inbox_project_id(p).map(str::to_owned));
        batch(|| {
            self.quick_add_project_id.set(match &view {
                ActiveView::Project(id) => Some(id.clone()),
                _ => inbox,
            });
            self.quick_add_section_id.set(None);
            self.quick_add_due.set(if view == ActiveView::Today { "today".into() } else { String::new() });
            self.quick_add_priority.set(1);
            self.quick_add_labels.set(match &view {
                ActiveView::Label(name) => name.clone(),
                _ => String::new(),
            });
            match place {
                Place::Nowhere | Place::NoDate => {}
                Place::Section { project_id, section_id } => {
                    self.quick_add_project_id.set(Some(project_id.clone()));
                    self.quick_add_section_id.set(section_id.clone());
                }
                Place::Day(day) => self.quick_add_due.set(day.clone()),
                Place::Priority(p) => self.quick_add_priority.set(*p),
                Place::Label(name) => self.quick_add_labels.set(name.clone()),
                Place::Project(id) => self.quick_add_project_id.set(Some(id.clone())),
            }
        });
    }

    /// The project the quick-add task goes to: the one typed as `#Name`, else the chosen one.
    pub fn quick_add_target(self) -> Option<String> {
        self.parse_draft(&self.quick_add_content.get())
            .project_id
            .or_else(|| self.quick_add_project_id.get())
    }

    /// What can complete the `#`, `@` or `/` word being typed: the text shown and the full token.
    pub fn quick_add_suggestions(self) -> Vec<String> {
        let content = self.quick_add_content.get();
        // The last token start, so a project name may contain spaces while it is typed.
        let Some(at) = content
            .char_indices()
            .filter(|(i, c)| {
                matches!(c, '#' | '@' | '/') && (*i == 0 || content[..*i].ends_with(' '))
            })
            .map(|(i, _)| i)
            .next_back()
        else {
            return Vec::new();
        };
        let (mark, typed) = (&content[at..=at], content[at + 1..].to_lowercase());
        let names: Vec<String> = match mark {
            "#" => self.projects.get().into_iter().map(|p| p.name).collect(),
            "@" => lists::label_names(&self.labels.get(), &self.tasks.get()),
            _ => {
                let parsed = self.parse_draft(&content[..at]);
                let project = parsed.project_id.or_else(|| self.quick_add_project_id.get());
                let sections = self.sections.get().into_iter();
                sections
                    .filter(|s| Some(&s.project_id) == project.as_ref())
                    .map(|s| s.name)
                    .collect()
            }
        };
        if names.iter().any(|n| n.to_lowercase() == typed.trim_end()) {
            return Vec::new();
        }
        names
            .into_iter()
            .filter(|n| n.to_lowercase().starts_with(&typed))
            .take(6)
            .map(|n| format!("{mark}{n}"))
            .collect()
    }

    pub fn accept_suggestion(self, token: &str) {
        let content = self.quick_add_content.get_untracked();
        let mark = &token[..1];
        if let Some(at) = content.rfind(mark) {
            // A section name is one word in the text; spaces are left out.
            let token = if mark == "/" { token.replace(' ', "") } else { token.to_owned() };
            self.quick_add_content.set(format!("{}{token} ", &content[..at]));
        }
        self.quick_add_ref.focus();
    }

    /// Enter in Quick Add: takes the first suggestion while there is one, else adds the task.
    pub fn submit_quick_add(self) {
        match self.quick_add_suggestions().first() {
            Some(token) => self.accept_suggestion(token),
            None => self.add_task(),
        }
    }
}

async fn confirm_delete(name: &str, detail: &str) -> bool {
    alert_dialog()
        .title(format!("Delete \u{201c}{name}\u{201d}?"))
        .description(detail.to_owned())
        .cancel("Cancel", "Cancel")
        .destructive("delete", "Delete")
        .show()
        .await
        .is_ok_and(|answer| answer.action.as_deref() == Some("delete"))
}

/// How long the toast stays by default.
pub const UNDO_WINDOW: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task(due: serde_json::Value) -> Task {
        serde_json::from_value(json!({"id": "1", "project_id": "p", "content": "x", "due": due})).unwrap()
    }

    #[test]
    fn moving_a_task_to_a_day_keeps_its_time_and_repetition() {
        let day = "2027-01-02";
        let phrase = |due| reschedule_phrase(&task(due), day);
        assert_eq!(phrase(json!(null)), "2027-01-02");
        assert_eq!(phrase(json!({"date": "2026-12-29T09:30:00"})), "2027-01-02 at 09:30");
        assert_eq!(
            phrase(json!({"date": "2026-12-29", "string": "every fri at 9am starting jan 1", "is_recurring": true})),
            "every fri at 9am starting 2027-01-02"
        );
        for (typed, moved) in [
            ("every! 2 months", "every! 2 months starting 2027-01-02"),
            ("every day from 10 May until 20 May", "every day starting 2027-01-02 until 20 May"),
            ("every 12 hours starting at 9pm", "every 12 hours starting at 9pm starting 2027-01-02"),
        ] {
            assert_eq!(phrase(json!({"date": "2026-12-29", "string": typed, "is_recurring": true})), moved);
        }
    }

    #[test]
    fn an_edit_and_its_inverse_cancel_out() {
        let original = task(json!({"date": "2026-12-29T09:30:00", "string": "today 9:30"}));
        for edit in [
            Edit::Due(None),
            Edit::Due(Some("2027-01-05".into())),
            Edit::Priority(4),
            Edit::Labels(vec!["a".into()]),
            Edit::Deadline(Some("2027-01-05".into())),
            Edit::Duration(Some(30)),
        ] {
            let mut changed = original.clone();
            let inverse = edit.inverse(&original);
            edit.apply(&mut changed);
            assert_ne!(changed, original, "{edit:?}");
            inverse.apply(&mut changed);
            assert_eq!(changed.due_date_ymd(), original.due_date_ymd());
            assert_eq!(changed.due_time(), original.due_time());
            assert_eq!(changed.labels, original.labels);
            assert_eq!(changed.priority, original.priority);
            assert_eq!((changed.deadline, changed.duration), (None, None));
        }
    }
}
