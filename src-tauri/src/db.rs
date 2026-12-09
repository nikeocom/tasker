use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::model::{
    next_color, normalize_branch, normalize_http_url, normalize_task_number, AppState, ProjectDetails, StatusCounts, Task, TaskStatus,
};

pub struct Db {
    pub conn: Mutex<Connection>,
    pub revision: AtomicU64,
}

pub struct RepoTarget {
    pub id: String,
    pub repo_path: String,
    pub watch_branch: String,
}

pub fn open_at(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("Не удалось создать папку базы: {error}"))?;
    }
    let conn = Connection::open(path).map_err(|error| format!("Не удалось открыть базу: {error}"))?;
    prepare(&conn, true)?;
    Ok(conn)
}

#[cfg(test)]
pub fn open_memory() -> Connection {
    let conn = Connection::open_in_memory().expect("in-memory sqlite");
    prepare(&conn, false).expect("migrate memory db");
    conn
}

fn prepare(conn: &Connection, wal: bool) -> Result<(), String> {
    conn.busy_timeout(Duration::from_secs(3))
        .map_err(|error| error.to_string())?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|error| error.to_string())?;
    if wal {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|error| error.to_string())?;
    }
    migrate(conn)
}

fn migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            color TEXT NOT NULL,
            repo_path TEXT,
            watch_branch TEXT NOT NULL DEFAULT 'dev',
            git_error TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS tasks (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            number INTEGER NOT NULL,
            title TEXT NOT NULL,
            status TEXT NOT NULL,
            task_url TEXT,
            mr_url TEXT,
            merged_commit TEXT,
            merged_subject TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            UNIQUE(project_id, number)
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS tasks_project_idx ON tasks(project_id);
        ",
    )
    .map_err(|error| format!("Не удалось создать схему: {error}"))?;
    ensure_task_link_columns(conn)
}

fn task_column_names(conn: &Connection) -> Result<Vec<String>, String> {
    let mut statement = conn
        .prepare("PRAGMA table_info(tasks)")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

fn ensure_task_link_columns(conn: &Connection) -> Result<(), String> {
    let columns = task_column_names(conn)?;
    if !columns.iter().any(|column| column == "task_url") {
        conn.execute("ALTER TABLE tasks ADD COLUMN task_url TEXT", [])
            .map_err(|error| format!("Не удалось добавить ссылку на задачу: {error}"))?;
    }
    if !columns.iter().any(|column| column == "mr_url") {
        conn.execute("ALTER TABLE tasks ADD COLUMN mr_url TEXT", [])
            .map_err(|error| format!("Не удалось добавить ссылку на MR: {error}"))?;
    }
    Ok(())
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn lock(db: &Db) -> std::sync::MutexGuard<'_, Connection> {
    db.conn.lock().unwrap_or_else(|poison| poison.into_inner())
}

pub fn read_state(db: &Db, after: impl FnOnce(&AppState)) -> Result<AppState, String> {
    let conn = lock(db);
    let mut state = load_state(&conn)?;
    state.revision = db.revision.load(Ordering::Relaxed);
    after(&state);
    Ok(state)
}

pub fn write_state(
    db: &Db,
    change: impl FnOnce(&Connection) -> Result<(), String>,
    after: impl FnOnce(&AppState),
) -> Result<AppState, String> {
    let conn = lock(db);
    change(&conn)?;
    let revision = db.revision.fetch_add(1, Ordering::Relaxed) + 1;
    let mut state = load_state(&conn)?;
    state.revision = revision;
    after(&state);
    Ok(state)
}

pub fn load_state(conn: &Connection) -> Result<AppState, String> {
    let view = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'view'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .unwrap_or_else(|| "compact".to_string());

    let mut project_query = conn
        .prepare(
            "SELECT id, name, color, repo_path, watch_branch, git_error, created_at, updated_at
             FROM projects ORDER BY created_at ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let project_rows = project_query
        .query_map([], |row| {
            Ok(ProjectRow {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                repo_path: row.get(3)?,
                watch_branch: row.get(4)?,
                git_error: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })
        .map_err(|error| error.to_string())?;

    let mut projects = Vec::new();
    for project in project_rows {
        let project = project.map_err(|error| error.to_string())?;
        let tasks = load_tasks(conn, &project.id)?;
        let mut counts = StatusCounts::default();
        for task in &tasks {
            counts.bump(task.status);
        }
        projects.push(ProjectDetails {
            id: project.id,
            name: project.name,
            color: project.color,
            repo_path: project.repo_path,
            watch_branch: project.watch_branch,
            git_error: project.git_error,
            created_at: project.created_at,
            updated_at: project.updated_at,
            counts,
            tasks,
        });
    }
    let review_count = projects.iter().map(|project| project.counts.review).sum();
    Ok(AppState {
        view,
        projects,
        review_count,
        revision: 0,
    })
}

struct ProjectRow {
    id: String,
    name: String,
    color: String,
    repo_path: Option<String>,
    watch_branch: String,
    git_error: Option<String>,
    created_at: String,
    updated_at: String,
}

fn load_tasks(conn: &Connection, project_id: &str) -> Result<Vec<Task>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, project_id, number, title, status, task_url, mr_url, merged_commit, merged_subject, created_at, updated_at
             FROM tasks WHERE project_id = ?1 ORDER BY number ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![project_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, String>(10)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut tasks = Vec::new();
    for row in rows {
        let (id, project_id, number, title, status, task_url, mr_url, merged_commit, merged_subject, created_at, updated_at) =
            row.map_err(|error| error.to_string())?;
        tasks.push(Task {
            id,
            project_id,
            number,
            title,
            status: TaskStatus::parse(&status)?,
            task_url,
            mr_url,
            merged_commit,
            merged_subject,
            created_at,
            updated_at,
        });
    }
    Ok(tasks)
}

pub fn create_project(conn: &Connection, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Введите название проекта".into());
    }
    if name.chars().count() > 120 {
        return Err("Название проекта слишком длинное".into());
    }
    let mut statement = conn
        .prepare("SELECT color FROM projects")
        .map_err(|error| error.to_string())?;
    let colors = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let timestamp = now();
    conn.execute(
        "INSERT INTO projects (id, name, color, repo_path, watch_branch, git_error, created_at, updated_at)
         VALUES (?1, ?2, ?3, NULL, 'dev', NULL, ?4, ?4)",
        params![Uuid::new_v4().to_string(), name, next_color(&colors), timestamp],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn delete_project(conn: &Connection, id: &str) -> Result<(), String> {
    let deleted = conn
        .execute("DELETE FROM projects WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    if deleted == 0 {
        return Err("Проект не найден".into());
    }
    Ok(())
}

pub fn set_project_repo(conn: &Connection, id: &str, repo_path: Option<String>, watch_branch: &str) -> Result<(), String> {
    let branch = normalize_branch(watch_branch)?;
    let path = match repo_path {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.contains('\0') || trimmed.starts_with('-') {
                return Err("Некорректный путь к репозиторию".into());
            } else {
                Some(trimmed.to_string())
            }
        }
        None => None,
    };
    let updated = conn
        .execute(
            "UPDATE projects SET repo_path = ?1, watch_branch = ?2, git_error = NULL, updated_at = ?3 WHERE id = ?4",
            params![path, branch, now(), id],
        )
        .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Проект не найден".into());
    }
    Ok(())
}

pub fn create_task(conn: &Connection, project_id: &str, number: &str, title: &str) -> Result<(), String> {
    let number = normalize_task_number(number)?;
    let title = title.trim();
    if title.is_empty() {
        return Err("Введите название задачи".into());
    }
    if title.chars().count() > 200 {
        return Err("Название задачи слишком длинное".into());
    }
    let exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM projects WHERE id = ?1", params![project_id], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if exists == 0 {
        return Err("Проект не найден".into());
    }
    let timestamp = now();
    match conn.execute(
        "INSERT INTO tasks (id, project_id, number, title, status, task_url, mr_url, merged_commit, merged_subject, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'todo', NULL, NULL, NULL, NULL, ?5, ?5)",
        params![Uuid::new_v4().to_string(), project_id, number, title, timestamp],
    ) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(error, _))
            if error.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Err("Задача с таким номером уже есть".into())
        }
        Err(error) => Err(error.to_string()),
    }
}

pub fn set_task_status(conn: &Connection, id: &str, status: TaskStatus) -> Result<(), String> {
    if status == TaskStatus::Merged {
        return Err("Статус «влита» ставится по коммиту в ветке".into());
    }
    let current: String = conn
        .query_row("SELECT status FROM tasks WHERE id = ?1", params![id], |row| row.get(0))
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Задача не найдена".to_string())?;
    let current = TaskStatus::parse(&current)?;
    if current == TaskStatus::Merged && status != TaskStatus::Testing {
        return Err("Влитую задачу можно вернуть только на тестирование".into());
    }
    let clear_merge = current == TaskStatus::Merged;
    let updated = if clear_merge {
        conn.execute(
            "UPDATE tasks SET status = ?1, merged_commit = NULL, merged_subject = NULL, updated_at = ?2 WHERE id = ?3",
            params![status.as_str(), now(), id],
        )
    } else {
        conn.execute(
            "UPDATE tasks SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status.as_str(), now(), id],
        )
    }
    .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Задача не найдена".into());
    }
    Ok(())
}

pub fn set_task_links(conn: &Connection, id: &str, task_url: &str, mr_url: &str) -> Result<(), String> {
    let task_url = normalize_http_url(task_url)?;
    let mr_url = normalize_http_url(mr_url)?;
    let updated = conn
        .execute(
            "UPDATE tasks SET task_url = ?1, mr_url = ?2, updated_at = ?3 WHERE id = ?4",
            params![task_url, mr_url, now(), id],
        )
        .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Задача не найдена".into());
    }
    Ok(())
}

pub fn delete_task(conn: &Connection, id: &str) -> Result<(), String> {
    let deleted = conn
        .execute("DELETE FROM tasks WHERE id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    if deleted == 0 {
        return Err("Задача не найдена".into());
    }
    Ok(())
}

pub fn set_view(conn: &Connection, view: &str) -> Result<(), String> {
    if view != "compact" && view != "full" {
        return Err("Неизвестный вид".into());
    }
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('view', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![view],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn repo_targets(conn: &Connection) -> Result<Vec<RepoTarget>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, repo_path, watch_branch FROM projects
             WHERE repo_path IS NOT NULL AND repo_path != ''
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(RepoTarget {
                id: row.get(0)?,
                repo_path: row.get(1)?,
                watch_branch: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

pub struct OpenTask {
    pub id: String,
    pub number: i64,
}

pub fn open_tasks(conn: &Connection, project_id: &str) -> Result<Vec<OpenTask>, String> {
    let mut statement = conn
        .prepare("SELECT id, number FROM tasks WHERE project_id = ?1 AND status != 'merged'")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![project_id], |row| {
            Ok(OpenTask {
                id: row.get(0)?,
                number: row.get(1)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

pub fn mark_merged_if_open(conn: &Connection, task_id: &str, sha: &str, subject: &str) -> Result<bool, String> {
    let updated = conn
        .execute(
            "UPDATE tasks
             SET status = 'merged', merged_commit = ?1, merged_subject = ?2, updated_at = ?3
             WHERE id = ?4 AND status != 'merged'",
            params![sha, subject, now(), task_id],
        )
        .map_err(|error| error.to_string())?;
    Ok(updated == 1)
}

pub fn set_git_error(conn: &Connection, project_id: &str, error: Option<&str>) -> Result<bool, String> {
    let current: Option<Option<String>> = conn
        .query_row("SELECT git_error FROM projects WHERE id = ?1", params![project_id], |row| row.get(0))
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(current) = current else {
        return Ok(false);
    };
    if current.as_deref() == error {
        return Ok(false);
    }
    conn.execute(
        "UPDATE projects SET git_error = ?1, updated_at = ?2 WHERE id = ?3",
        params![error, now(), project_id],
    )
    .map_err(|error| error.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_and_clears_task_and_mr_links() {
        let conn = open_memory();
        create_project(&conn, "glcore").unwrap();
        let project_id = load_state(&conn).unwrap().projects[0].id.clone();
        create_task(&conn, &project_id, "12", "Оплата").unwrap();
        let task_id = load_state(&conn).unwrap().projects[0].tasks[0].id.clone();

        set_task_links(&conn, &task_id, "https://tracker.example/12", "https://gitlab.example/mr/3").unwrap();
        let task = load_state(&conn).unwrap().projects.into_iter().next().unwrap().tasks.into_iter().next().unwrap();
        assert_eq!(task.task_url.as_deref(), Some("https://tracker.example/12"));
        assert_eq!(task.mr_url.as_deref(), Some("https://gitlab.example/mr/3"));

        set_task_links(&conn, &task_id, "", "  ").unwrap();
        let task = load_state(&conn).unwrap().projects.into_iter().next().unwrap().tasks.into_iter().next().unwrap();
        assert_eq!(task.task_url, None);
        assert_eq!(task.mr_url, None);
        assert!(set_task_links(&conn, &task_id, "javascript:alert(1)", "").is_err());
    }

    #[test]
    fn adds_link_columns_to_an_existing_database() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                color TEXT NOT NULL,
                repo_path TEXT,
                watch_branch TEXT NOT NULL DEFAULT 'dev',
                git_error TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                number INTEGER NOT NULL,
                title TEXT NOT NULL,
                status TEXT NOT NULL,
                merged_commit TEXT,
                merged_subject TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(project_id, number)
            );
            CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            ",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let columns = task_column_names(&conn).unwrap();
        assert!(columns.iter().any(|column| column == "task_url"));
        assert!(columns.iter().any(|column| column == "mr_url"));
        migrate(&conn).unwrap();
    }
}
