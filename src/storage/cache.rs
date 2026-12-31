use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rusqlite::{Connection, params};
use thiserror::Error;

use crate::api::{Label, Project, Section, Task};

const META_LAST_SYNCED_AT: &str = "last_synced_at";
const META_APPEARANCE: &str = "appearance";

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("Could not find the application data folder")]
    NoDataDir,
    #[error("Could not create the cache folder: {0}")]
    Io(#[from] std::io::Error),
    #[error("Kesalahan database SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Could not read or write cached data: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct Cache {
    conn: Connection,
}

impl Cache {
    /// Resolves `~/Library/Application Support/dev.nsh.todoist/cache.db` on macOS.
    pub fn default_path() -> Result<PathBuf, CacheError> {
        let dirs = ProjectDirs::from("dev", "nsh", "todoist").ok_or(CacheError::NoDataDir)?;
        Ok(dirs.data_dir().join("cache.db"))
    }

    /// Opens the default on-disk SQLite cache, creating parent directories and schema if needed.
    pub fn open_default() -> Result<Self, CacheError> {
        let path = Self::default_path()?;
        Self::open_path(&path)
    }

    /// Opens a SQLite cache at the given path.
    pub fn open_path(path: &Path) -> Result<Self, CacheError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let cache = Self { conn };
        cache.init_schema()?;
        Ok(cache)
    }

    /// Opens an isolated in-memory SQLite cache (useful for unit tests).
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, CacheError> {
        let conn = Connection::open_in_memory()?;
        let cache = Self { conn };
        cache.init_schema()?;
        Ok(cache)
    }

    fn init_schema(&self) -> Result<(), CacheError> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sections (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS labels (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_tasks_project_id ON tasks (project_id);
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;
        Ok(())
    }

    pub fn replace_projects(&mut self, projects: &[Project]) -> Result<(), CacheError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM projects", [])?;
        {
            let mut stmt = tx.prepare("INSERT INTO projects (id, json) VALUES (?1, ?2)")?;
            for project in projects {
                let json = serde_json::to_string(project)?;
                stmt.execute(params![project.id, json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_projects(&self) -> Result<Vec<Project>, CacheError> {
        let mut stmt = self
            .conn
            .prepare("SELECT json FROM projects ORDER BY rowid ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(serde_json::from_str(&row?)?);
        }
        Ok(items)
    }

    pub fn replace_sections(&mut self, sections: &[Section]) -> Result<(), CacheError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM sections", [])?;
        {
            let mut stmt =
                tx.prepare("INSERT INTO sections (id, project_id, json) VALUES (?1, ?2, ?3)")?;
            for section in sections {
                let json = serde_json::to_string(section)?;
                stmt.execute(params![section.id, section.project_id, json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_sections(&self) -> Result<Vec<Section>, CacheError> {
        let mut stmt = self
            .conn
            .prepare("SELECT json FROM sections ORDER BY rowid ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(serde_json::from_str(&row?)?);
        }
        Ok(items)
    }

    pub fn replace_labels(&mut self, labels: &[Label]) -> Result<(), CacheError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM labels", [])?;
        {
            let mut stmt = tx.prepare("INSERT INTO labels (id, json) VALUES (?1, ?2)")?;
            for label in labels {
                let json = serde_json::to_string(label)?;
                stmt.execute(params![label.id, json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_labels(&self) -> Result<Vec<Label>, CacheError> {
        let mut stmt = self
            .conn
            .prepare("SELECT json FROM labels ORDER BY rowid ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(serde_json::from_str(&row?)?);
        }
        Ok(items)
    }

    pub fn replace_tasks(&mut self, tasks: &[Task]) -> Result<(), CacheError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM tasks", [])?;
        {
            let mut stmt =
                tx.prepare("INSERT INTO tasks (id, project_id, json) VALUES (?1, ?2, ?3)")?;
            for task in tasks {
                let json = serde_json::to_string(task)?;
                stmt.execute(params![task.id, task.project_id, json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_task(&self, task: &Task) -> Result<(), CacheError> {
        let json = serde_json::to_string(task)?;
        self.conn.execute(
            "INSERT INTO tasks (id, project_id, json) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET project_id = excluded.project_id, json = excluded.json",
            params![task.id, task.project_id, json],
        )?;
        Ok(())
    }

    pub fn remove_task(&self, id: &str) -> Result<(), CacheError> {
        self.conn
            .execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn load_tasks(&self) -> Result<Vec<Task>, CacheError> {
        let mut stmt = self
            .conn
            .prepare("SELECT json FROM tasks ORDER BY rowid ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut tasks = Vec::new();
        for row in rows {
            tasks.push(serde_json::from_str(&row?)?);
        }
        Ok(tasks)
    }

    fn set_meta(&self, key: &str, value: &str) -> Result<(), CacheError> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn get_meta(&self, key: &str) -> Result<Option<String>, CacheError> {
        let mut stmt = self.conn.prepare("SELECT value FROM meta WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get::<_, String>(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_last_synced_at(&self, value: &str) -> Result<(), CacheError> {
        self.set_meta(META_LAST_SYNCED_AT, value)
    }

    pub fn get_last_synced_at(&self) -> Result<Option<String>, CacheError> {
        self.get_meta(META_LAST_SYNCED_AT)
    }

    pub fn set_appearance(&self, value: &str) -> Result<(), CacheError> {
        self.set_meta(META_APPEARANCE, value)
    }

    pub fn get_appearance(&self) -> Result<Option<String>, CacheError> {
        self.get_meta(META_APPEARANCE)
    }

    /// Keeps any value under `key` in the meta table.
    pub fn set_json<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<(), CacheError> {
        self.set_meta(key, &serde_json::to_string(value)?)
    }

    pub fn get_json<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>, CacheError> {
        Ok(self
            .get_meta(key)?
            .map(|json| serde_json::from_str(&json))
            .transpose()?)
    }

    pub fn clear_sync_data(&mut self) -> Result<(), CacheError> {
        self.conn.execute_batch(
            "DELETE FROM tasks;
             DELETE FROM sections;
             DELETE FROM labels;
             DELETE FROM projects;
             DELETE FROM meta WHERE key NOT IN ('appearance', 'prefs');",
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Deadline, Due};

    fn sample_project(id: &str, name: &str, inbox: bool) -> Project {
        Project {
            id: id.to_owned(),
            name: name.to_owned(),
            color: Some("blue".to_owned()),
            is_inbox_project: inbox,
            is_favorite: false,
            is_archived: false,
            is_deleted: false,
            parent_id: None,
            view_style: None,
            is_shared: false,
            child_order: 0,
        }
    }

    fn sample_task(id: &str, project_id: &str, content: &str) -> Task {
        Task {
            id: id.to_owned(),
            project_id: project_id.to_owned(),
            section_id: Some("s1".to_owned()),
            parent_id: None,
            content: content.to_owned(),
            description: "note".to_owned(),
            is_completed: false,
            checked: false,
            is_deleted: false,
            labels: vec!["work".to_owned()],
            priority: 2,
            due: Some(Due {
                date: "2026-12-28".to_owned(),
                string: "today".to_owned(),
                lang: None,
                is_recurring: false,
                datetime: None,
                timezone: None,
            }),
            deadline: Some(Deadline {
                date: "2026-12-31".to_owned(),
                lang: None,
            }),
            url: None,
            child_order: 0,
            duration: None,
            added_at: None,
            completed_at: None,
            note_count: 0,
            responsible_uid: None,
            added_by_uid: None,
        }
    }

    #[test]
    fn roundtrips_projects_sections_labels_tasks_and_meta() {
        let mut cache = Cache::open_in_memory().unwrap();

        let projects = vec![
            sample_project("p1", "Inbox", true),
            sample_project("p2", "Work", false),
        ];
        cache.replace_projects(&projects).unwrap();
        assert_eq!(cache.load_projects().unwrap(), projects);

        let sections = vec![Section {
            id: "s1".to_owned(),
            project_id: "p2".to_owned(),
            name: "In Progress".to_owned(),
            section_order: 1,
            is_archived: false,
            is_deleted: false,
        }];
        cache.replace_sections(&sections).unwrap();
        assert_eq!(cache.load_sections().unwrap(), sections);

        let labels = vec![Label {
            id: "l1".to_owned(),
            name: "work".to_owned(),
            color: Some("blue".to_owned()),
            is_favorite: false,
            order: 0,
        }];
        cache.replace_labels(&labels).unwrap();
        assert_eq!(cache.load_labels().unwrap(), labels);

        let tasks = vec![
            sample_task("t1", "p1", "First"),
            sample_task("t2", "p2", "Second"),
        ];
        cache.replace_tasks(&tasks).unwrap();
        assert_eq!(cache.load_tasks().unwrap(), tasks);

        cache.set_appearance("dark").unwrap();
        cache.set_json("prefs", &7).unwrap();
        cache.set_last_synced_at("18:10").unwrap();
        assert_eq!(cache.get_appearance().unwrap().as_deref(), Some("dark"));
        assert_eq!(cache.get_last_synced_at().unwrap().as_deref(), Some("18:10"));

        cache.clear_sync_data().unwrap();
        assert!(cache.load_projects().unwrap().is_empty());
        assert!(cache.load_sections().unwrap().is_empty());
        assert!(cache.load_labels().unwrap().is_empty());
        assert!(cache.load_tasks().unwrap().is_empty());
        assert_eq!(cache.get_last_synced_at().unwrap(), None);
        // What is about the app survives disconnect!
        assert_eq!(cache.get_json::<u32>("prefs").unwrap(), Some(7));
        assert_eq!(cache.get_appearance().unwrap().as_deref(), Some("dark"));
    }
}
