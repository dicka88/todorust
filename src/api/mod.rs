pub mod models;
pub mod nlp;

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::LazyLock;
use std::time::Duration;

use reqwest::{Client, ClientBuilder, Method, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

pub use models::{
    AccountSettings, Channel, Comment, CompletedTasksResponse, CreateCommentRequest, CreateLabelRequest,
    CreateProjectRequest, CreateSectionRequest, CreateTaskRequest, Deadline, Due, Filter, Label,
    MoveTaskRequest, PaginatedResponse, Profile, Project, Section, Task, TaskDuration,
    UpdateProjectRequest, UpdateSectionRequest, UpdateTaskRequest, priority_color_hex,
    priority_label, project_color_hex,
};
pub use nlp::{ParsedQuickAdd, parse_quick_add, parse_quick_add_with};

pub const DEFAULT_BASE_URL: &str = "https://api.todoist.com/api/v1";
const MAX_RETRIES_429: u32 = 3;
/// How long to wait before each new try of a request whose connection failed.
const RECONNECT_AFTER: [Duration; 3] =
    [Duration::from_millis(150), Duration::from_millis(500), Duration::from_millis(1200)];

/// Shared by every [`TodoistClient`], so that requests reuse open connections.
static HTTP: LazyLock<Client> = LazyLock::new(|| build(http()));
/// Connects over IPv4 only: some networks reset part of the IPv6 connections.
static HTTP_V4: LazyLock<Client> =
    LazyLock::new(|| build(http().local_address(Some(Ipv4Addr::UNSPECIFIED.into()))));

fn http() -> ClientBuilder {
    Client::builder()
        .timeout(Duration::from_secs(20))
        // Less than between two syncs: a connection from before a sleep is never reused.
        .pool_idle_timeout(Duration::from_secs(60))
        .user_agent("todorust/2.0")
}

fn build(builder: ClientBuilder) -> Client {
    builder.build().expect("failed to build reqwest HTTP client")
}

/// Sends a request, again when its connection fails. One that may have reached the server is
/// sent again only if it is `repeatable`: doing it twice is the same as doing it once.
async fn send(
    repeatable: bool,
    request: impl Fn(&Client) -> RequestBuilder,
) -> Result<Response, reqwest::Error> {
    crate::usage::REQUESTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut waits = RECONNECT_AFTER.into_iter();
    let mut v4 = false;
    loop {
        let err = match request(if v4 { &HTTP_V4 } else { &HTTP }).send().await {
            Ok(response) => return Ok(response),
            Err(err) => err,
        };
        let again = !err.is_timeout() && (err.is_connect() || (repeatable && err.is_request()));
        let Some(wait) = waits.next().filter(|_| again) else { return Err(err) };
        tokio::time::sleep(wait).await;
        v4 = !v4;
    }
}

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Invalid or expired Todoist API token (401).")]
    Unauthorized,
    #[error("Rate limit reached (429). Please wait a moment and try again.")]
    RateLimited,
    #[error("{}", friendly_http_error(.0))]
    Http(#[from] reqwest::Error),
    #[error("Could not parse response from Todoist API: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Todoist API returned status {0}.")]
    Server(u16, String),
    #[error("{0}")]
    Refused(String),
}

fn friendly_http_error(err: &reqwest::Error) -> &'static str {
    if err.is_timeout() {
        "Connection to Todoist timed out. Please try again."
    } else if err.is_connect() {
        "Unable to connect to Todoist. Check your internet connection."
    } else {
        "Network request to Todoist failed. Showing cached tasks."
    }
}

#[derive(Debug, Clone)]
pub struct TodoistClient {
    token: String,
    base_url: String,
}

impl TodoistClient {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into().trim().to_owned(),
            base_url: DEFAULT_BASE_URL.to_owned(),
        }
    }

    pub fn with_base_url(token: impl Into<String>, base_url: impl Into<String>) -> Self {
        let mut client = Self::new(token);
        client.base_url = base_url.into().trim_end_matches('/').to_owned();
        client
    }

    async fn send_with_retry<B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&B>,
    ) -> Result<reqwest::Response, ApiError> {
        let url = format!("{}{}", self.base_url, path);

        for attempt in 0..=MAX_RETRIES_429 {
            let resp = send(method == Method::GET, |http| {
                let mut req = http.request(method.clone(), &url).bearer_auth(&self.token);
                if !query.is_empty() {
                    req = req.query(query);
                }
                if let Some(payload) = body {
                    req = req.json(payload);
                }
                req
            })
            .await?;
            let status = resp.status();

            if status == StatusCode::TOO_MANY_REQUESTS {
                if attempt < MAX_RETRIES_429 {
                    let delay_secs = 1_u64 << attempt; // 1s, 2s, 4s
                    tokio::time::sleep(Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(ApiError::RateLimited);
            }

            if status == StatusCode::UNAUTHORIZED {
                return Err(ApiError::Unauthorized);
            }

            if !status.is_success() {
                let code = status.as_u16();
                let text = resp.text().await.unwrap_or_default();
                return Err(ApiError::Server(code, text));
            }

            return Ok(resp);
        }

        Err(ApiError::RateLimited)
    }

    async fn get_all_paginated<T: DeserializeOwned>(
        &self,
        path: &str,
        extra_params: &[(&str, &str)],
    ) -> Result<Vec<T>, ApiError> {
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;

        loop {
            let mut query: Vec<(&str, &str)> = Vec::with_capacity(extra_params.len() + 2);
            query.extend_from_slice(extra_params);
            query.push(("limit", "200"));
            if let Some(ref c) = cursor {
                query.push(("cursor", c.as_str()));
            }

            let resp = self
                .send_with_retry::<()>(Method::GET, path, &query, None)
                .await?;
            let body = resp.text().await?;
            let page: PaginatedResponse<T> = serde_json::from_str(&body)?;
            all.extend(page.results);

            match page.next_cursor {
                Some(next) if !next.is_empty() => cursor = Some(next),
                _ => break,
            }
        }

        Ok(all)
    }

    /// Lightweight check that verifies the Bearer token against API v1.
    pub async fn validate_token(&self) -> Result<(), ApiError> {
        let resp = self
            .send_with_retry::<()>(Method::GET, "/projects", &[("limit", "1")], None)
            .await?;
        let body = resp.text().await?;
        let _: PaginatedResponse<Project> = serde_json::from_str(&body)?;
        Ok(())
    }

    /// Fetches all active (non-deleted, non-archived) projects across every cursor page.
    pub async fn get_projects(&self) -> Result<Vec<Project>, ApiError> {
        let mut projects: Vec<Project> = self.get_all_paginated("/projects", &[]).await?;
        projects.retain(|p| !p.is_deleted && !p.is_archived);
        projects.sort_by_key(|p| p.child_order);
        Ok(projects)
    }

    /// Fetches all active sections across every cursor page.
    pub async fn get_sections(&self) -> Result<Vec<Section>, ApiError> {
        let mut sections: Vec<Section> = self.get_all_paginated("/sections", &[]).await?;
        sections.retain(|s| !s.is_deleted && !s.is_archived);
        sections.sort_by_key(|s| s.section_order);
        Ok(sections)
    }

    /// Fetches all personal labels across every cursor page.
    pub async fn get_labels(&self) -> Result<Vec<Label>, ApiError> {
        let mut labels: Vec<Label> = self.get_all_paginated("/labels", &[]).await?;
        labels.sort_by_key(|l| l.order);
        Ok(labels)
    }

    /// Fetches all active tasks, optionally filtered by `project_id`.
    pub async fn get_tasks(&self, project_id: Option<&str>) -> Result<Vec<Task>, ApiError> {
        let mut tasks: Vec<Task> = match project_id {
            Some(pid) => self.get_all_paginated("/tasks", &[("project_id", pid)]).await?,
            None => self.get_all_paginated("/tasks", &[]).await?,
        };
        tasks.retain(|t| !t.is_deleted && !t.is_completed && !t.checked);
        Ok(tasks)
    }

    pub async fn get_task(&self, id: &str) -> Result<Task, ApiError> {
        let path = format!("/tasks/{id}");
        let resp = self
            .send_with_retry::<()>(Method::GET, &path, &[], None)
            .await?;
        Ok(serde_json::from_str(&resp.text().await?)?)
    }

    /// Creates a new task via `POST /api/v1/tasks`.
    pub async fn create_task(&self, req: &CreateTaskRequest) -> Result<Task, ApiError> {
        let resp = self
            .send_with_retry(Method::POST, "/tasks", &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Updates an existing task via `POST /api/v1/tasks/{id}`.
    pub async fn update_task(&self, id: &str, req: &UpdateTaskRequest) -> Result<Task, ApiError> {
        let path = format!("/tasks/{id}");
        let resp = self
            .send_with_retry(Method::POST, &path, &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Moves a task to another project and/or section via `POST /api/v1/tasks/{id}/move`.
    pub async fn move_task(&self, id: &str, req: &MoveTaskRequest) -> Result<Task, ApiError> {
        let path = format!("/tasks/{id}/move");
        let resp = self
            .send_with_retry(Method::POST, &path, &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Marks a task completed via `POST /api/v1/tasks/{id}/close`.
    pub async fn close_task(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/tasks/{id}/close");
        let _ = self
            .send_with_retry::<()>(Method::POST, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Reopens a completed task via `POST /api/v1/tasks/{id}/reopen`.
    pub async fn reopen_task(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/tasks/{id}/reopen");
        let _ = self
            .send_with_retry::<()>(Method::POST, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Deletes a task via `DELETE /api/v1/tasks/{id}`.
    pub async fn delete_task(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/tasks/{id}");
        let _ = self
            .send_with_retry::<()>(Method::DELETE, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Creates a new project via `POST /api/v1/projects`.
    pub async fn create_project(&self, req: &CreateProjectRequest) -> Result<Project, ApiError> {
        let resp = self
            .send_with_retry(Method::POST, "/projects", &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Updates a project via `POST /api/v1/projects/{id}`.
    pub async fn update_project(
        &self,
        id: &str,
        req: &UpdateProjectRequest,
    ) -> Result<Project, ApiError> {
        let path = format!("/projects/{id}");
        let resp = self
            .send_with_retry(Method::POST, &path, &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Deletes a project via `DELETE /api/v1/projects/{id}`.
    pub async fn delete_project(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/projects/{id}");
        let _ = self
            .send_with_retry::<()>(Method::DELETE, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Creates a new section inside a project via `POST /api/v1/sections`.
    pub async fn create_section(&self, req: &CreateSectionRequest) -> Result<Section, ApiError> {
        let resp = self
            .send_with_retry(Method::POST, "/sections", &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Renames a section via `POST /api/v1/sections/{id}`.
    pub async fn update_section(
        &self,
        id: &str,
        req: &UpdateSectionRequest,
    ) -> Result<Section, ApiError> {
        let path = format!("/sections/{id}");
        let resp = self
            .send_with_retry(Method::POST, &path, &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Deletes a section via `DELETE /api/v1/sections/{id}`.
    pub async fn delete_section(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/sections/{id}");
        let _ = self
            .send_with_retry::<()>(Method::DELETE, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Creates a personal label via `POST /api/v1/labels`.
    pub async fn create_label(&self, req: &CreateLabelRequest) -> Result<Label, ApiError> {
        let resp = self
            .send_with_retry(Method::POST, "/labels", &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Deletes a personal label via `DELETE /api/v1/labels/{id}`.
    pub async fn delete_label(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/labels/{id}");
        let _ = self
            .send_with_retry::<()>(Method::DELETE, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Updates a personal label via `POST /api/v1/labels/{id}`.
    pub async fn update_label(&self, id: &str, req: &CreateLabelRequest) -> Result<Label, ApiError> {
        let path = format!("/labels/{id}");
        let resp = self
            .send_with_retry(Method::POST, &path, &[], Some(req))
            .await?;
        Ok(serde_json::from_str(&resp.text().await?)?)
    }

    async fn sync(&self, form: &[(&str, String)]) -> Result<serde_json::Value, ApiError> {
        // The server runs a command once, however often its uuid arrives.
        let resp = send(true, |http| {
            http.post(format!("{}/sync", self.base_url)).bearer_auth(&self.token).form(form)
        })
        .await?;
        match resp.status() {
            StatusCode::UNAUTHORIZED => return Err(ApiError::Unauthorized),
            StatusCode::TOO_MANY_REQUESTS => return Err(ApiError::RateLimited),
            status if !status.is_success() => {
                return Err(ApiError::Server(status.as_u16(), resp.text().await.unwrap_or_default()));
            }
            _ => {}
        }
        Ok(serde_json::from_str(&resp.text().await?)?)
    }

    /// The saved filters, and the account.
    pub async fn get_filters(&self) -> Result<(Vec<Filter>, Profile), ApiError> {
        let mut reply = self
            .sync(&[
                ("sync_token", "*".to_owned()),
                ("resource_types", r#"["filters","user","stats","completed_info"]"#.to_owned()),
            ])
            .await?;
        let mut filters: Vec<Filter> = serde_json::from_value(reply["filters"].take())?;
        filters.retain(|f| !f.is_deleted);
        filters.sort_by_key(|f| f.item_order);
        Ok((filters, Profile::from_sync(&reply)))
    }

    /// Changes how many tasks the account aims for each day.
    pub async fn set_daily_goal(&self, goal: u32) -> Result<(), ApiError> {
        self.command("update_goals", serde_json::json!({ "daily_goal": goal })).await.map(drop)
    }

    /// How the account is reminded and notified. Apart from the sync, which it must not break.
    pub async fn get_account_settings(&self) -> Result<AccountSettings, ApiError> {
        let reply = self
            .sync(&[
                ("sync_token", "*".to_owned()),
                ("resource_types", r#"["user_settings","notification_settings"]"#.to_owned()),
            ])
            .await?;
        Ok(AccountSettings::from_sync(&reply))
    }

    pub async fn set_user_setting(&self, key: &str, on: bool) -> Result<(), ApiError> {
        self.command("user_settings_update", serde_json::json!({ key: on })).await.map(drop)
    }

    pub async fn set_notice(&self, kind: &str, channel: Channel, on: bool) -> Result<(), ApiError> {
        let service = match channel {
            Channel::Email => "email",
            Channel::Push => "push",
        };
        let body = serde_json::json!({ "notification_type": kind, "service": service, "dont_notify": !on });
        self.send_with_retry(Method::PUT, "/notification_setting", &[], Some(&body)).await.map(drop)
    }

    pub async fn set_theme(&self, theme_id: u32, appearance: &str) -> Result<(), ApiError> {
        let args = serde_json::json!({ "theme_id": theme_id.to_string(), "theme_appearance": appearance });
        self.command("user_update", args).await.map(drop)
    }

    /// Completes a task for good, a repeating one too.
    pub async fn complete_forever(&self, id: &str) -> Result<(), ApiError> {
        self.command("item_complete", serde_json::json!({ "id": id })).await.map(drop)
    }

    /// Runs one sync command; the id the server gave a created resource, if any.
    async fn command(
        &self,
        kind: &str,
        args: serde_json::Value,
    ) -> Result<Option<String>, ApiError> {
        let uuid = unique_id();
        let commands = serde_json::json!([
            {"type": kind, "uuid": uuid, "temp_id": uuid, "args": args}
        ]);
        let reply = self.sync(&[("commands", commands.to_string())]).await?;
        let status = &reply["sync_status"][&uuid];
        if status != "ok" {
            let message = status["error"].as_str().unwrap_or("The change was refused");
            return Err(ApiError::Refused(message.to_owned()));
        }
        Ok(reply["temp_id_mapping"][&uuid].as_str().map(str::to_owned))
    }

    /// Creates the filter, or updates it when it has an id. Returns it as saved.
    pub async fn save_filter(&self, mut filter: Filter) -> Result<Filter, ApiError> {
        let mut args = serde_json::json!({
            "name": filter.name,
            "query": filter.query,
            "color": filter.color,
            "is_favorite": filter.is_favorite,
        });
        if filter.id.is_empty() {
            filter.id = self
                .command("filter_add", args)
                .await?
                .ok_or_else(|| ApiError::Refused("The filter got no id".to_owned()))?;
        } else {
            args["id"] = filter.id.clone().into();
            self.command("filter_update", args).await?;
        }
        Ok(filter)
    }

    pub async fn delete_filter(&self, id: &str) -> Result<(), ApiError> {
        self.command("filter_delete", serde_json::json!({"id": id}))
            .await?;
        Ok(())
    }

    /// Fetches comments for a specific task via `GET /api/v1/comments?task_id=...`.
    pub async fn get_comments(&self, task_id: &str) -> Result<Vec<Comment>, ApiError> {
        self.get_all_paginated("/comments", &[("task_id", task_id)])
            .await
    }

    /// Posts a new comment on a task via `POST /api/v1/comments`.
    pub async fn create_comment(&self, req: &CreateCommentRequest) -> Result<Comment, ApiError> {
        let resp = self
            .send_with_retry(Method::POST, "/comments", &[], Some(req))
            .await?;
        let body = resp.text().await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// Deletes a comment via `DELETE /api/v1/comments/{id}`.
    pub async fn delete_comment(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/comments/{id}");
        let _ = self
            .send_with_retry::<()>(Method::DELETE, &path, &[], None)
            .await?;
        Ok(())
    }

    /// Fetches recently completed tasks (last 60 days; API v1 max range is 3 months).
    pub async fn get_completed_tasks(&self) -> Result<Vec<Task>, ApiError> {
        self.get_completed(60, None, 1).await
    }

    /// The sub-tasks of a task that were completed in the last three months, the most the server
    /// looks back.
    pub async fn get_completed_subtasks(&self, parent: &str) -> Result<Vec<Task>, ApiError> {
        self.get_completed(88, Some(parent), 1).await
    }

    /// How many sub-tasks of each open task are completed, from the list of completed tasks. For
    /// when a sync does not say; it knows the last three months only.
    pub async fn count_completed_subtasks(&self) -> Result<BTreeMap<String, u32>, ApiError> {
        let mut counts = BTreeMap::new();
        for parent in self.get_completed(88, None, 5).await?.into_iter().filter_map(|t| t.parent_id) {
            *counts.entry(parent).or_default() += 1;
        }
        Ok(counts)
    }

    /// Reads up to `pages` pages of 200, the latest first.
    async fn get_completed(
        &self,
        days: i64,
        parent: Option<&str>,
        pages: usize,
    ) -> Result<Vec<Task>, ApiError> {
        let now = chrono::Utc::now();
        let since = (now - chrono::Duration::days(days))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let until = (now + chrono::Duration::days(1))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        let (mut items, mut cursor) = (Vec::new(), None::<String>);
        for _ in 0..pages {
            let mut query = vec![("since", since.as_str()), ("until", until.as_str()), ("limit", "200")];
            query.extend(parent.map(|id| ("parent_id", id)));
            query.extend(cursor.as_deref().map(|at| ("cursor", at)));
            let resp = self
                .send_with_retry::<()>(
                    Method::GET,
                    "/tasks/completed/by_completion_date",
                    &query,
                    None,
                )
                .await?;
            let page: CompletedTasksResponse = serde_json::from_str(&resp.text().await?)?;
            items.extend(page.items);
            cursor = page.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
        Ok(items)
    }
}

/// A random id in UUID form, which makes a retried sync command run once.
fn unique_id() -> String {
    use std::hash::{BuildHasher, RandomState};
    let (a, b) = (RandomState::new().hash_one(0), RandomState::new().hash_one(1));
    format!(
        "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        (b >> 48) & 0xfff,
        b & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// A server that drops the first `drops` connections; and how many it got.
    fn flaky(drops: usize) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(AtomicUsize::new(0));
        let count = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                if count.fetch_add(1, Ordering::SeqCst) >= drops {
                    let body = r#"{"results": [], "next_cursor": null}"#;
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                }
            }
        });
        (url, seen)
    }

    #[tokio::test]
    async fn reading_survives_dropped_connections() {
        let (url, seen) = flaky(3);
        assert!(TodoistClient::with_base_url("t", url).get_projects().await.is_ok());
        assert_eq!(seen.load(Ordering::SeqCst), 4);

        let (url, seen) = flaky(usize::MAX);
        let failed = TodoistClient::with_base_url("t", url).get_projects().await;
        assert!(matches!(failed, Err(ApiError::Http(_))));
        assert_eq!(seen.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn a_change_that_may_have_arrived_is_not_sent_twice() {
        let (url, seen) = flaky(usize::MAX);
        assert!(TodoistClient::with_base_url("t", url).close_task("1").await.is_err());
        assert_eq!(seen.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_change_waits_for_a_server_that_is_not_there_yet() {
        let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            let (mut stream, _) = TcpListener::bind(address).unwrap().accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        });
        let client = TodoistClient::with_base_url("t", format!("http://{address}"));
        assert!(client.close_task("1").await.is_ok());
    }

    #[test]
    fn deserializes_paginated_tasks_with_due_deadline_and_null() {
        let json = r#"{
            "results": [
                {
                    "id": "101",
                    "project_id": "proj-1",
                    "section_id": "sec-1",
                    "content": "Review PR",
                    "description": "Check API v1 pagination",
                    "is_completed": false,
                    "checked": false,
                    "labels": ["work", "rust"],
                    "priority": 4,
                    "due": {
                        "date": "2026-12-28",
                        "string": "today",
                        "lang": "en",
                        "is_recurring": false,
                        "datetime": null
                    },
                    "deadline": {
                        "date": "2026-12-31",
                        "lang": "en"
                    },
                    "url": "https://app.todoist.com/app/task/101"
                },
                {
                    "id": "102",
                    "project_id": "proj-1",
                    "content": "No due date task",
                    "priority": 1,
                    "due": null,
                    "deadline": null
                }
            ],
            "next_cursor": "cursor-abc"
        }"#;

        let page: PaginatedResponse<Task> = serde_json::from_str(json).expect("valid JSON");
        assert_eq!(page.results.len(), 2);
        assert_eq!(page.next_cursor.as_deref(), Some("cursor-abc"));

        let t1 = &page.results[0];
        assert_eq!(t1.id, "101");
        assert_eq!(t1.section_id.as_deref(), Some("sec-1"));
        assert_eq!(t1.labels, vec!["work", "rust"]);
        assert_eq!(t1.priority, 4);
        assert_eq!(t1.due_date_ymd(), Some("2026-12-28"));
        assert_eq!(t1.deadline_date_ymd(), Some("2026-12-31"));

        let t2 = &page.results[1];
        assert_eq!(t2.id, "102");
        assert_eq!(t2.due, None);
        assert_eq!(t2.deadline, None);
        assert_eq!(t2.due_date_ymd(), None);
        assert_eq!(t2.deadline_date_ymd(), None);
        assert_eq!(t2.description, "");
        assert!(t2.labels.is_empty());
    }

    #[test]
    fn deserializes_paginated_projects_sections_and_labels() {
        let proj_json = r#"{
            "results": [
                {
                    "id": "inbox-1",
                    "name": "Inbox",
                    "color": "charcoal",
                    "inbox_project": true,
                    "is_favorite": false
                }
            ],
            "next_cursor": null
        }"#;
        let page: PaginatedResponse<Project> = serde_json::from_str(proj_json).unwrap();
        assert_eq!(page.results.len(), 1);
        assert!(page.results[0].is_inbox_project);

        let sec_json = r#"{
            "results": [
                {
                    "id": "s1",
                    "project_id": "p1",
                    "name": "Backlog",
                    "section_order": 2
                }
            ],
            "next_cursor": null
        }"#;
        let secs: PaginatedResponse<Section> = serde_json::from_str(sec_json).unwrap();
        assert_eq!(secs.results[0].name, "Backlog");
        assert_eq!(secs.results[0].section_order, 2);

        let lbl_json = r#"{
            "results": [
                { "id": "l1", "name": "urgent", "color": "red", "order": 1 }
            ],
            "next_cursor": null
        }"#;
        let lbls: PaginatedResponse<Label> = serde_json::from_str(lbl_json).unwrap();
        assert_eq!(lbls.results[0].name, "urgent");
    }

    #[test]
    fn update_task_serializes_clear_deadline_as_null_and_skips_none() {
        let req = UpdateTaskRequest {
            content: Some("Updated".to_owned()),
            deadline_date: Some(None),
            ..Default::default()
        };
        let value = serde_json::to_value(&req).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "content": "Updated",
                "deadline_date": null
            })
        );
    }

    #[test]
    fn maps_inverted_priority_scale_correctly() {
        assert_eq!(priority_label(4), "P1");
        assert_eq!(priority_label(3), "P2");
        assert_eq!(priority_label(2), "P3");
        assert_eq!(priority_label(1), "P4");
        assert_eq!(priority_label(0), "P4");
    }
}
