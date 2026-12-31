//! A small in-memory server with the API's contract, for the demo mode and the tests.
//!
//! It is as strict as the real one where the app could get it wrong: a move takes one
//! destination, a token is required, and only known sync commands succeed.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use serde_json::{Value, json};

use crate::dates;

const PAGE: usize = 50;

#[derive(Default)]
struct Store {
    projects: Vec<Value>,
    sections: Vec<Value>,
    labels: Vec<Value>,
    filters: Vec<Value>,
    tasks: Vec<Value>,
    completed: Vec<Value>,
    comments: Vec<Value>,
    daily_goal: u64,
    hides_counts: bool,
    hides_settings: bool,
    theme_id: String,
    theme_appearance: String,
    user_settings: Value,
    notices: Value,
    next_id: u32,
    log: Vec<String>,
}

pub struct DemoServer {
    address: SocketAddr,
    store: Arc<Mutex<Store>>,
    offline: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl DemoServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free local port");
        let address = listener.local_addr().expect("a bound address");
        let server = Self {
            address,
            store: Arc::new(Mutex::new(Store::seeded())),
            offline: Arc::default(),
            stop: Arc::default(),
        };
        let (store, offline, stop) =
            (server.store.clone(), server.offline.clone(), server.stop.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                if offline.load(Ordering::SeqCst) {
                    continue; // Hung up on, as with no network.
                }
                let store = store.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, &store);
                });
            }
        });
        server
    }

    pub fn base_url(&self) -> String {
        format!("http://{}/api/v1", self.address)
    }

    /// Requests fail from now on, or work again.
    pub fn set_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::SeqCst);
    }

    /// A sync says nothing about completed sub-tasks from now on.
    pub fn hide_completed_counts(&self) {
        self.store.lock().expect("store").hides_counts = true;
    }

    /// The account's theme, and its settings for reminders and notifications.
    pub fn settings(&self) -> (String, String, Value, Value) {
        let store = self.store.lock().expect("store");
        let theme = (store.theme_id.clone(), store.theme_appearance.clone());
        (theme.0, theme.1, store.user_settings.clone(), store.notices.clone())
    }

    /// The server says nothing about reminders and notifications from now on.
    pub fn hide_settings(&self) {
        self.store.lock().expect("store").hides_settings = true;
    }

    /// The account's theme is changed on another device.
    pub fn change_theme(&self, id: &str, appearance: &str) {
        let mut store = self.store.lock().expect("store");
        store.theme_id = id.to_owned();
        store.theme_appearance = appearance.to_owned();
    }

    /// The open task with that content, as the server has it.
    pub fn task(&self, content: &str) -> Option<Value> {
        let store = self.store.lock().expect("store");
        store.tasks.iter().find(|t| t["content"] == content).cloned()
    }

    pub fn is_completed(&self, content: &str) -> bool {
        let store = self.store.lock().expect("store");
        store.completed.iter().any(|t| t["content"] == content)
    }

    /// The items of `kind` (`"projects"`, `"labels"`, ...).
    pub fn all(&self, kind: &str) -> Vec<Value> {
        self.store.lock().expect("store").list(kind).clone()
    }

    pub fn daily_goal(&self) -> u64 {
        self.store.lock().expect("store").daily_goal
    }

    /// `"POST /tasks"` and so on, in the order they came.
    pub fn log(&self) -> Vec<String> {
        self.store.lock().expect("store").log.clone()
    }
}

impl Drop for DemoServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.address); // Wakes the accept loop.
    }
}

fn ymd(offset: i64) -> String {
    (Local::now().date_naive() + Duration::days(offset))
        .format("%Y-%m-%d")
        .to_string()
}

fn stamp(days_ago: i64) -> String {
    (Utc::now() - Duration::days(days_ago))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

impl Store {
    fn seeded() -> Self {
        let mut s = Self {
            next_id: 1000,
            daily_goal: 5,
            theme_id: "0".to_owned(),
            theme_appearance: "system".to_owned(),
            user_settings: json!({
                "reminder_push": true, "reminder_desktop": true, "reminder_email": false,
            }),
            ..Self::default()
        };
        for kind in [
            "note_added", "item_assigned", "item_completed", "item_uncompleted", "project_archived",
            "share_invitation_accepted", "share_invitation_rejected", "user_left_project",
            "user_removed_from_project",
        ] {
            s.notices[kind] = json!({"notify_email": kind != "item_completed", "notify_push": true});
        }
        for (i, (id, name, color, parent, favorite)) in [
            ("inbox", "Inbox", "charcoal", None, false),
            ("studio", "Studio", "teal", None, true),
            ("launch", "Launch plan", "grape", Some("studio"), false),
            ("home", "Home", "orange", None, false),
        ]
        .into_iter()
        .enumerate()
        {
            s.projects.push(json!({
                "id": id, "name": name, "color": color, "parent_id": parent,
                "inbox_project": id == "inbox", "is_favorite": favorite, "child_order": i,
            }));
        }
        for (i, (id, name)) in [("todo", "To do"), ("doing", "Doing"), ("review", "Review")]
            .into_iter()
            .enumerate()
        {
            s.sections.push(json!({
                "id": id, "project_id": "studio", "name": name, "section_order": i,
            }));
        }
        for (i, (name, color)) in [("focus", "blue"), ("errand", "green"), ("waiting", "yellow")]
            .into_iter()
            .enumerate()
        {
            s.labels.push(json!({
                "id": format!("label{i}"), "name": name, "color": color, "order": i,
                "is_favorite": false,
            }));
        }
        s.filters.push(json!({
            "id": "f1", "name": "Do first", "query": "(today | overdue) & (p1 | p2)",
            "color": "red", "is_favorite": true, "item_order": 0,
        }));
        s.filters.push(json!({
            "id": "f2", "name": "Undated studio work", "query": "##Studio & no date",
            "color": "teal", "is_favorite": false, "item_order": 1,
        }));

        let seeds: [(&str, Value); 13] = [
            ("Send the invoice to Rara", json!({"project_id": "studio", "section_id": "todo", "priority": 4, "due_date": ymd(-2)})),
            ("Renew the domain", json!({"project_id": "inbox", "priority": 3, "due_date": ymd(-1)})),
            ("Write release notes", json!({"project_id": "studio", "section_id": "doing", "priority": 4, "due_string": "today at 23:30", "labels": ["focus"], "description": "Cover the filter page and the calendar.", "duration": 45, "duration_unit": "minute"})),
            ("Water the plants", json!({"project_id": "home", "due_string": "every day"})),
            ("Buy coffee beans", json!({"project_id": "home", "priority": 2, "due_string": "today", "labels": ["errand"]})),
            ("Review the landing page", json!({"project_id": "launch", "priority": 3, "due_string": "tomorrow", "deadline_date": ymd(5)})),
            ("Book the dentist", json!({"project_id": "inbox", "due_date": ymd(3), "labels": ["errand"]})),
            ("Plan the workshop", json!({"project_id": "studio", "section_id": "todo", "due_date": ymd(9)})),
            ("Sketch the onboarding flow", json!({"project_id": "studio", "section_id": "doing", "labels": ["focus"]})),
            ("Collect feedback from testers", json!({"project_id": "studio", "section_id": "review", "labels": ["waiting"]})),
            ("Read the framework guide", json!({"project_id": "inbox"})),
            ("Fix the garden light", json!({"project_id": "home", "priority": 2})),
            ("Pick a launch date", json!({"project_id": "launch", "priority": 4})),
        ];
        for (content, mut args) in seeds {
            args["content"] = content.into();
            s.add_task(&args);
        }
        let parent = s.tasks[2]["id"].clone();
        for content in ["List the changes", "Take screenshots"] {
            s.add_task(&json!({"content": content, "parent_id": parent}));
        }
        for (days, content) in [(0, "Reply to Dimas"), (1, "Pay the rent"), (1, "Back up photos"), (3, "Clean the desk")] {
            let mut task = s.new_task(&json!({"content": content, "project_id": "inbox"}));
            task["checked"] = true.into();
            task["completed_at"] = stamp(days).into();
            s.completed.push(task);
        }
        let mut outline = s.new_task(&json!({"content": "Agree on the outline", "parent_id": parent}));
        outline["checked"] = true.into();
        outline["completed_at"] = stamp(2).into();
        s.completed.push(outline);
        s
    }

    fn list(&mut self, kind: &str) -> &mut Vec<Value> {
        match kind {
            "projects" => &mut self.projects,
            "sections" => &mut self.sections,
            "labels" => &mut self.labels,
            "filters" => &mut self.filters,
            "comments" => &mut self.comments,
            "completed" => &mut self.completed,
            _ => &mut self.tasks,
        }
    }

    fn id(&mut self) -> String {
        self.next_id += 1;
        self.next_id.to_string()
    }

    fn new_task(&mut self, args: &Value) -> Value {
        let order = self.tasks.len();
        let mut task = json!({
            "id": self.id(), "project_id": "inbox", "content": "", "description": "",
            "labels": [], "priority": 1, "child_order": order, "checked": false,
            "section_id": null, "parent_id": null, "added_at": stamp(0), "note_count": 0,
        });
        // A sub-task lives where its parent does.
        if let Some(parent) = self.tasks.iter().find(|t| t["id"] == args["parent_id"]) {
            task["project_id"] = parent["project_id"].clone();
            task["section_id"] = parent["section_id"].clone();
        }
        for key in ["project_id", "section_id", "parent_id"] {
            if args[key].is_string() {
                task[key] = args[key].clone();
            }
        }
        update_task(&mut task, args);
        task
    }

    fn add_task(&mut self, args: &Value) -> Value {
        let task = self.new_task(args);
        self.tasks.push(task.clone());
        task
    }

    /// The ids of the task and everything under it.
    fn family(&self, id: &str) -> Vec<String> {
        let mut ids = vec![id.to_owned()];
        let mut at = 0;
        while at < ids.len() {
            for task in &self.tasks {
                if task["parent_id"] == ids[at].as_str() {
                    ids.push(task["id"].as_str().unwrap_or_default().to_owned());
                }
            }
            at += 1;
        }
        ids
    }

    fn close(&mut self, id: &str) {
        let today = Local::now().date_naive();
        if let Some(task) = self.tasks.iter_mut().find(|t| t["id"] == id) {
            let phrase = task["due"]["string"].as_str().unwrap_or_default();
            let repeats = dates::parse_due(phrase, today).and_then(|d| d.recurrence);
            if let (Some(r), Some(date)) = (repeats, task["due"]["date"].as_str()) {
                let (day, time) = date.split_at(10);
                if let Ok(day) = day.parse::<NaiveDate>() {
                    let from = if phrase.contains("every!") { today } else { day };
                    let next = dates::next_occurrence(&r, from, today);
                    let next = format!("{}{time}", next.format("%Y-%m-%d"));
                    task["due"]["date"] = next.into();
                    return;
                }
            }
        }
        self.archive(id);
    }

    /// Completes a task and what is under it, repeating or not.
    fn archive(&mut self, id: &str) {
        let family = self.family(id);
        let done = |t: &Value| family.iter().any(|id| t["id"] == id.as_str());
        for task in self.tasks.iter().filter(|t| done(t)) {
            let mut task = task.clone();
            task["checked"] = true.into();
            task["completed_at"] = stamp(0).into();
            self.completed.push(task);
        }
        self.tasks.retain(|t| !done(t));
    }

    fn answer(&mut self, method: &str, path: &str, query: &str, body: &Value) -> (u16, Value) {
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        let found = |list: &[Value], id: &str| list.iter().position(|v| v["id"] == id);
        match (method, parts.as_slice()) {
            ("POST", ["sync"]) => self.sync(body),
            ("PUT", ["notification_setting"]) => {
                let kind = body["notification_type"].as_str().unwrap_or_default();
                let channel = if body["service"] == "email" { "notify_email" } else { "notify_push" };
                self.notices[kind][channel] = json!(body["dont_notify"] == false);
                (200, self.notices.clone())
            }
            ("GET", ["tasks", "completed", "by_completion_date"]) => {
                let mut items = self.completed.clone();
                if let Some(parent) = query.split('&').find_map(|p| p.strip_prefix("parent_id=")) {
                    items.retain(|t| t["parent_id"] == parent);
                }
                items.sort_by_key(|t| std::cmp::Reverse(t["completed_at"].to_string()));
                (200, json!({"items": items, "next_cursor": null}))
            }
            ("GET", ["comments"]) => {
                let task = query.split('&').find_map(|p| p.strip_prefix("task_id="));
                let list = self.comments.iter().filter(|c| c["task_id"].as_str() == task);
                (200, json!({"results": list.collect::<Vec<_>>(), "next_cursor": null}))
            }
            ("GET", ["tasks", id]) => match found(&self.tasks, id) {
                Some(i) => (200, self.tasks[i].clone()),
                None => (404, json!({"error": "not found"})),
            },
            ("GET", [kind @ ("projects" | "sections" | "labels" | "tasks")]) => {
                let from = query
                    .split('&')
                    .find_map(|p| p.strip_prefix("cursor=")?.parse::<usize>().ok())
                    .unwrap_or(0);
                let list = self.list(kind);
                let page: Vec<_> = list.iter().skip(from).take(PAGE).cloned().collect();
                let next = (from + PAGE < list.len()).then(|| (from + PAGE).to_string());
                (200, json!({"results": page, "next_cursor": next}))
            }
            ("POST", ["tasks"]) if body["content"].as_str().is_none_or(str::is_empty) => {
                (400, json!({"error": "content is required"}))
            }
            ("POST", ["tasks"]) => (200, self.add_task(body)),
            ("POST", [kind @ ("projects" | "sections" | "labels" | "comments")]) => {
                let mut item = body.clone();
                item["id"] = self.id().into();
                if *kind == "comments" {
                    item["posted_at"] = stamp(0).into();
                }
                let list = self.list(kind);
                item[if *kind == "sections" { "section_order" } else { "child_order" }] =
                    list.len().into();
                list.push(item.clone());
                if *kind == "sections" {
                    // The documented answer to a new section does not say where it is.
                    item.as_object_mut().unwrap().remove("section_order");
                }
                (200, item)
            }
            ("POST", ["tasks", id, "close"]) => {
                self.close(id);
                (204, Value::Null)
            }
            ("POST", ["tasks", id, "reopen"]) => {
                if let Some(i) = found(&self.completed, id) {
                    let mut task = self.completed.remove(i);
                    task["checked"] = false.into();
                    task["completed_at"] = Value::Null;
                    self.tasks.push(task);
                }
                (204, Value::Null)
            }
            ("POST", ["tasks", id, "move"]) => {
                let keys = ["project_id", "section_id", "parent_id"];
                let given: Vec<_> = keys.into_iter().filter(|k| body[*k].is_string()).collect();
                let ([key], Some(i)) = (given.as_slice(), found(&self.tasks, id)) else {
                    return (400, json!({"error": "exactly one destination is required"}));
                };
                let target = body[*key].clone();
                let (project, section, parent) = match *key {
                    "section_id" => {
                        let Some(s) = self.sections.iter().find(|s| s["id"] == target) else {
                            return (404, json!({"error": "no such section"}));
                        };
                        (s["project_id"].clone(), target, Value::Null)
                    }
                    "parent_id" => {
                        let Some(p) = self.tasks.iter().find(|t| t["id"] == target) else {
                            return (404, json!({"error": "no such task"}));
                        };
                        (p["project_id"].clone(), p["section_id"].clone(), target)
                    }
                    _ => (target, Value::Null, Value::Null),
                };
                for id in self.family(id) {
                    if let Some(j) = found(&self.tasks, &id) {
                        self.tasks[j]["project_id"] = project.clone();
                        self.tasks[j]["section_id"] = section.clone();
                    }
                }
                self.tasks[i]["parent_id"] = parent;
                (200, self.tasks[i].clone())
            }
            ("POST", [kind, id]) => {
                let is_task = *kind == "tasks";
                let list = self.list(kind);
                let Some(i) = found(list, id) else {
                    return (404, json!({"error": "not found"}));
                };
                let before = list[i]["name"].clone();
                if is_task {
                    update_task(&mut list[i], body);
                } else if let (Some(item), Some(changes)) = (list[i].as_object_mut(), body.as_object()) {
                    item.extend(changes.clone());
                }
                let item = list[i].clone();
                if *kind == "labels" && item["name"] != before {
                    for labels in self.tasks.iter_mut().filter_map(|t| t["labels"].as_array_mut()) {
                        labels.iter_mut().filter(|l| **l == before).for_each(|l| *l = item["name"].clone());
                    }
                }
                (200, item)
            }
            ("DELETE", [kind, id]) => {
                let family = self.family(id);
                let Some(i) = found(self.list(kind), id) else {
                    return (404, json!({"error": "not found"}));
                };
                let gone = self.list(kind).remove(i);
                match *kind {
                    "projects" => self.tasks.retain(|t| t["project_id"] != *id),
                    "sections" => self.tasks.retain(|t| t["section_id"] != *id),
                    "tasks" => self.tasks.retain(|t| !family.iter().any(|id| t["id"] == id.as_str())),
                    "labels" => {
                        for labels in self.tasks.iter_mut().filter_map(|t| t["labels"].as_array_mut()) {
                            labels.retain(|l| *l != gone["name"]);
                        }
                    }
                    _ => {}
                }
                (204, Value::Null)
            }
            _ => (404, json!({"error": "no such endpoint"})),
        }
    }

    fn sync(&mut self, body: &Value) -> (u16, Value) {
        let mut reply = json!({"sync_status": {}, "temp_id_mapping": {}});
        if body["resource_types"].as_str().is_some_and(|r| r.contains("filters")) {
            reply["filters"] = self.filters.clone().into();
            reply["user"] = json!({
                "id": "me", "full_name": "Sari Demo", "email": "sari@example.com",
                "daily_goal": self.daily_goal,
                "theme_id": self.theme_id, "theme_appearance": self.theme_appearance,
            });
            let done = self.completed.iter().filter(|t| {
                let at = t["completed_at"].as_str().and_then(|at| at.parse::<DateTime<Local>>().ok());
                at.is_some_and(|at| at.date_naive() == Local::now().date_naive())
            });
            let parents: std::collections::BTreeSet<&str> =
                self.completed.iter().filter_map(|t| t["parent_id"].as_str()).collect();
            reply["completed_info"] = parents
                .into_iter()
                .filter(|_| !self.hides_counts)
                .map(|id| {
                    let done = self.completed.iter().filter(|t| t["parent_id"] == id).count();
                    json!({"item_id": id, "completed_items": done})
                })
                .collect();
            reply["stats"] = json!({"days_items": [{"date": ymd(0), "total_completed": done.count()}]});
        }
        if body["resource_types"].as_str().is_some_and(|r| r.contains("notification_settings"))
            && !self.hides_settings
        {
            reply["user_settings"] = self.user_settings.clone();
            reply["settings_notifications"] = self.notices.clone();
        }
        let commands = body["commands"].as_str().unwrap_or("[]");
        let commands: Vec<Value> = serde_json::from_str(commands).unwrap_or_default();
        for command in commands {
            let uuid = command["uuid"].as_str().unwrap_or_default();
            let mut args = command["args"].clone();
            let at = self.filters.iter().position(|f| f["id"] == args["id"]);
            let ok = match (command["type"].as_str(), at) {
                (Some("item_complete"), _) => {
                    let id = args["id"].as_str().unwrap_or_default().to_owned();
                    self.archive(&id);
                    true
                }
                (Some("user_settings_update"), _) => {
                    for (key, on) in args.as_object().into_iter().flatten() {
                        self.user_settings[key] = on.clone();
                    }
                    true
                }
                (Some("user_update"), _) => {
                    self.theme_id = args["theme_id"].as_str().unwrap_or_default().to_owned();
                    self.theme_appearance = args["theme_appearance"].as_str().unwrap_or_default().to_owned();
                    true
                }
                (Some("update_goals"), _) => {
                    self.daily_goal = args["daily_goal"].as_u64().unwrap_or(self.daily_goal);
                    true
                }
                (Some("filter_add"), _) => {
                    let id = self.id();
                    args["id"] = id.clone().into();
                    self.filters.push(args);
                    reply["temp_id_mapping"][command["temp_id"].as_str().unwrap_or_default()] = id.into();
                    true
                }
                (Some("filter_update"), Some(i)) => {
                    self.filters[i] = args;
                    true
                }
                (Some("filter_delete"), Some(i)) => {
                    self.filters.remove(i);
                    true
                }
                _ => false,
            };
            reply["sync_status"][uuid] = if ok {
                "ok".into()
            } else {
                json!({"error": "Invalid command", "error_code": 15})
            };
        }
        (200, reply)
    }
}

/// Applies a create or update request's fields to a task.
fn update_task(task: &mut Value, args: &Value) {
    for key in ["content", "description", "labels", "priority", "child_order"] {
        if !args[key].is_null() {
            task[key] = args[key].clone();
        }
    }
    let today = Local::now().date_naive();
    if let Some(phrase) = args["due_string"].as_str() {
        task["due"] = match dates::parse_due(phrase, today) {
            Some(due) => {
                let date = due.date.format("%Y-%m-%d").to_string();
                let date = due.time.map_or(date.clone(), |t| format!("{date}T{}", t.format("%H:%M:%S")));
                json!({"date": date, "string": phrase, "lang": "en", "is_recurring": due.recurrence.is_some()})
            }
            None => Value::Null,
        };
    } else if let Some(date) = args["due_date"].as_str() {
        task["due"] = json!({"date": date, "string": date, "lang": "en", "is_recurring": false});
    }
    if let Some(fields) = args.as_object() {
        if let Some(date) = fields.get("deadline_date") {
            task["deadline"] = if date.is_null() { Value::Null } else { json!({"date": date}) };
        }
        if let (Some(amount), Some(unit)) = (fields.get("duration"), fields.get("duration_unit")) {
            task["duration"] = json!({"amount": amount, "unit": unit});
        }
    }
}

fn percent_decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let hex = [bytes.next().unwrap_or(b'0'), bytes.next().unwrap_or(b'0')];
                let hex = std::str::from_utf8(&hex).unwrap_or("0");
                u8::from_str_radix(hex, 16).unwrap_or(b'?')
            }
            b => b,
        });
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve(stream: TcpStream, store: &Mutex<Store>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (method, target) = (
        words.next().unwrap_or_default().to_owned(),
        words.next().unwrap_or_default().to_owned(),
    );
    let (mut length, mut form, mut token) = (0, false, None);
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap_or(0),
            "content-type" => form = value.contains("form-urlencoded"),
            "authorization" => token = value.strip_prefix("Bearer ").map(str::to_owned),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body);
    let body: Value = if form {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (percent_decode(k), Value::from(percent_decode(v))))
            .collect::<serde_json::Map<_, _>>()
            .into()
    } else {
        serde_json::from_str(&body).unwrap_or(Value::Null)
    };
    let target = target.strip_prefix("/api/v1").unwrap_or(&target);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let (status, reply) = if token.as_deref() == Some("demo-token") {
        let mut store = store.lock().expect("store");
        store.log.push(format!("{method} {path}"));
        store.answer(&method, path, query, &body)
    } else {
        (401, json!({"error": "invalid token"}))
    };
    let reply = if reply.is_null() { String::new() } else { reply.to_string() };
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    )
}
