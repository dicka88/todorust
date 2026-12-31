//! The open task: its fields save themselves, and nothing typed is lost on the way out.

use std::time::{Duration, Instant};

use nsh_core::element::desktop::{on_app_quit, on_quit_request, quit};
use nsh_core::prelude::*;

use super::edits::Edit;
use super::{AppState, not_a_day, parse_labels_csv, run_io};
use crate::api::{ApiError, MoveTaskRequest, Task};
use crate::dates;

/// How long typing must pause before a name or a description is saved.
const PAUSE: Duration = Duration::from_millis(1000);
/// How long quitting waits for the server at most.
const QUIT_PATIENCE: Duration = Duration::from_secs(3);

/// The fields of the open task, as typed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    pub content: String,
    pub description: String,
    pub due: String,
    pub deadline: String,
    pub labels: String,
    pub priority: u8,
    pub project_id: String,
    pub section_id: Option<String>,
}

impl From<&Task> for Form {
    fn from(task: &Task) -> Self {
        let due = task.due.as_ref();
        Self {
            content: task.content.clone(),
            description: task.description.clone(),
            due: due
                .map(|d| if d.string.is_empty() { d.date.clone() } else { d.string.clone() })
                .unwrap_or_default(),
            deadline: task.deadline_date_ymd().unwrap_or_default().to_owned(),
            labels: task.labels.join(", "),
            priority: task.priority.clamp(1, 4),
            project_id: task.project_id.clone(),
            section_id: task.section_id.clone(),
        }
    }
}

impl AppState {
    fn form(self) -> Form {
        Form {
            content: self.edit_content.get_untracked(),
            description: self.edit_description.get_untracked(),
            due: self.edit_due.get_untracked(),
            deadline: self.edit_deadline.get_untracked(),
            labels: self.edit_labels.get_untracked(),
            priority: self.edit_priority.get_untracked(),
            project_id: self.edit_project_id.get_untracked(),
            section_id: self.edit_section_id.get_untracked(),
        }
    }

    fn show_form(self, form: Form) {
        batch(|| {
            self.edit_content.set(form.content);
            self.edit_description.set(form.description);
            self.edit_due.set(form.due);
            self.edit_deadline.set(form.deadline);
            self.edit_labels.set(form.labels);
            self.edit_priority.set(form.priority);
            self.edit_project_id.set(form.project_id);
            self.edit_section_id.set(form.section_id);
        });
    }

    pub fn open_inspector(self, task: Task) {
        if self.selected_task_id.get_untracked().as_ref() == Some(&task.id) {
            return;
        }
        self.leave_inspector();
        // Leaving may have saved something about this very task.
        let task = self.task(&task.id).unwrap_or(task);
        let base = Form::from(&task);
        let mut unsaved = self.unsaved.get_untracked();
        let form = unsaved.remove(&task.id).unwrap_or_else(|| base.clone());
        let comment = self.comment_drafts.get_untracked().remove(&task.id).unwrap_or_default();
        Self::animate_ui();
        batch(|| {
            self.unsaved.set(unsaved);
            self.edit_base.set(base);
            self.show_form(form);
            self.new_comment_text.set(comment);
            self.new_subtask_text.set(String::new());
            self.deadline_open.set(false);
            self.done_children.set(Vec::new());
            self.selected_task_id.set(Some(task.id.clone()));
        });
        self.load_done_children(task.id.clone());
        self.load_comments(task.id);
    }

    fn load_done_children(self, id: String) {
        let known = self.profile.with_untracked(|p| p.done_subtasks.get(&id).is_some_and(|n| *n > 0));
        let Some(client) = self.client().filter(|_| known) else { return };
        self.spawn(async move {
            let parent = id.clone();
            let found = run_io(async move { client.get_completed_subtasks(&parent).await }).await;
            // Without them the count above the list still says how many there are.
            if let Ok(Ok(mut tasks)) = found
                && self.selected_task_id.get_untracked() == Some(id)
            {
                let open = self.tasks.get_untracked();
                tasks.retain(|t| !open.iter().any(|o| o.id == t.id));
                self.done_children.set(tasks);
            }
        });
    }

    /// The task before (-1) or after (1) the open one in the list behind it.
    pub fn neighbor(self, by: isize) -> Option<Task> {
        let ids = self.visible_ids();
        let id = self.selected_task_id.get()?;
        let at = match ids.iter().position(|x| *x == id) {
            Some(at) => at.checked_add_signed(by)?,
            // An edit took it off the list: the next one is where it was.
            None if self.cursor.get().as_ref() == Some(&id) => {
                self.cursor_at.get().checked_add_signed(by.min(0))?
            }
            None => return None,
        };
        self.task(ids.get(at)?)
    }

    pub fn open_neighbor(self, by: isize) {
        if let Some(task) = self.neighbor(by) {
            self.highlight(task.id.clone());
            self.open_inspector(task);
        }
    }

    pub fn close_inspector(self) {
        self.leave_inspector();
        Self::animate_ui();
        self.selected_task_id.set(None);
    }

    /// Saves the open task, and keeps the comment being written.
    fn leave_inspector(self) {
        self.save_inspector();
        let Some(id) = self.selected_task_id.get_untracked() else { return };
        let comment = self.new_comment_text.get_untracked();
        self.comment_drafts.update(|drafts| {
            if comment.trim().is_empty() {
                drafts.remove(&id);
            } else {
                drafts.insert(id, comment);
            }
        });
    }

    /// Saves the name and the description once typing pauses. The other fields wait until they are
    /// left: half a date is no date.
    pub fn save_after_pause(self) {
        let count = self.edit_count.get_untracked() + 1;
        self.edit_count.set(count);
        let id = self.selected_task_id.get_untracked();
        self.later(PAUSE, move || {
            if self.edit_count.get_untracked() == count && self.selected_task_id.get_untracked() == id {
                self.save_fields(true);
            }
        });
    }

    /// Saves what was changed in the open task.
    pub fn save_inspector(self) {
        self.save_fields(false);
    }

    fn save_fields(self, text_only: bool) {
        let Some(id) = self.selected_task_id.get_untracked() else { return };
        if self.task(&id).is_none() {
            return;
        }
        let (typed, before) = (self.form(), self.edit_base.get_untracked());
        let mut base = before.clone();
        let mut edits = Vec::new();

        let name = typed.content.trim();
        if name.is_empty() {
            // A task needs a name: the old one comes back.
            if !text_only {
                self.edit_content.set(before.content.clone());
            }
        } else if name != before.content {
            base.content = name.to_owned();
            edits.push(Edit::Content(name.to_owned()));
        }
        if typed.description != before.description {
            base.description.clone_from(&typed.description);
            edits.push(Edit::Description(typed.description.clone()));
        }
        let texts = edits.len();
        if !text_only {
            let due = typed.due.trim();
            if due != before.due {
                base.due = due.to_owned();
                self.edit_due.set(due.to_owned());
                edits.push(Edit::Due((!due.is_empty()).then(|| due.to_owned())));
            }
            let deadline = typed.deadline.trim();
            if deadline != before.deadline {
                let day = dates::read_day(deadline);
                if day.is_none() && !deadline.is_empty() {
                    self.error_banner.set(Some(not_a_day(deadline)));
                } else {
                    base.deadline = day.clone().unwrap_or_default();
                    self.edit_deadline.set(base.deadline.clone());
                    if base.deadline != before.deadline {
                        edits.push(Edit::Deadline(day));
                    }
                }
            }
            let labels = parse_labels_csv(&typed.labels);
            if labels != parse_labels_csv(&before.labels) {
                base.labels = labels.join(", ");
                self.edit_labels.set(base.labels.clone());
                edits.push(Edit::Labels(labels));
            }
            if typed.priority != before.priority {
                base.priority = typed.priority;
                edits.push(Edit::Priority(typed.priority));
            }
            if (&typed.project_id, &typed.section_id) != (&before.project_id, &before.section_id) {
                base.project_id.clone_from(&typed.project_id);
                base.section_id.clone_from(&typed.section_id);
                let to = MoveTaskRequest::into_place(typed.project_id.clone(), typed.section_id.clone());
                edits.push(Edit::Move(to));
            }
        }
        if edits.is_empty() {
            return;
        }
        // What one press changes, one press takes back. Text has the undo of its field.
        let message = (edits.len() > texts).then(|| "1 task updated".to_owned());
        let edits = edits.into_iter().map(|edit| (id.clone(), edit)).collect();
        self.edit_base.set(base);
        self.edit_tasks_or(edits, message, move || {
            if self.selected_task_id.get_untracked().as_ref() == Some(&id) {
                self.show_form(typed);
            } else {
                self.unsaved.update(|all| drop(all.insert(id, typed)));
            }
        });
    }

    /// Shows what changes about the open task elsewhere, in the fields that are not being edited.
    pub(super) fn keep_inspector_current(self) {
        effect(move || {
            let Some(id) = self.selected_task_id.get() else { return };
            let now = self.tasks.with(|list| list.iter().find(|t| t.id == id).map(Form::from));
            let (Some(now), base) = (now, self.edit_base.get_untracked()) else { return };
            if now == base {
                return;
            }
            let mut form = self.form();
            fn follow<T: PartialEq + Clone>(shown: &mut T, base: &T, now: &T) {
                if shown == base {
                    shown.clone_from(now);
                }
            }
            follow(&mut form.content, &base.content, &now.content);
            follow(&mut form.description, &base.description, &now.description);
            follow(&mut form.due, &base.due, &now.due);
            follow(&mut form.deadline, &base.deadline, &now.deadline);
            follow(&mut form.labels, &base.labels, &now.labels);
            follow(&mut form.priority, &base.priority, &now.priority);
            // A section only means something in its project.
            if (&form.project_id, &form.section_id) == (&base.project_id, &base.section_id) {
                form.project_id.clone_from(&now.project_id);
                form.section_id.clone_from(&now.section_id);
            }
            batch(|| {
                self.edit_base.set(now);
                self.show_form(form);
            });
        });
    }

    /// Lets the changes of the last moments reach the server before the app is gone. Deletes that
    /// do not make it are sent at the next start.
    pub(super) fn finish_before_quitting(self) {
        on_quit_request(move || {
            self.save_inspector();
            self.send_deletes();
            self.quit_when_saved(Instant::now() + QUIT_PATIENCE);
        });
        // The system ends the app without asking.
        on_app_quit(move || {
            self.save_inspector();
            async {}
        });
    }

    fn quit_when_saved(self, end: Instant) {
        if self.writes.get_untracked().0 == 0 || Instant::now() >= end {
            quit();
        } else {
            self.later(Duration::from_millis(40), move || self.quit_when_saved(end));
        }
    }

    /// Sends the deletes that still wait for an undo.
    fn send_deletes(self) {
        let ids: Vec<String> = self.unsent_deletes.get_untracked().into_keys().collect();
        let Some(client) = self.client().filter(|_| !ids.is_empty()) else { return };
        self.writes.update(|(running, count)| {
            *running += 1;
            *count += 1;
        });
        self.spawn(async move {
            let sent = ids.clone();
            let result = run_io(async move {
                for id in &sent {
                    if let Err(error @ ApiError::Http(_)) = client.delete_task(id).await {
                        return Err(error);
                    }
                }
                Ok(())
            })
            .await;
            if let Ok(Ok(())) = result {
                self.delete_is_settled(&ids);
            }
            self.writes.update(|(running, _)| *running -= 1);
        });
    }
}
