use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::model::{
    next_color, normalize_branch, normalize_column_name, normalize_http_url, normalize_task_number, AppState, Column, ProjectDetails, Task,
    TaskStatus,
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
            column_id TEXT,
            merged_commit TEXT,
            merged_subject TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            UNIQUE(project_id, number)
        );
        CREATE TABLE IF NOT EXISTS columns (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            position INTEGER NOT NULL,
            is_review INTEGER NOT NULL DEFAULT 0,
            is_testing INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS tasks_project_idx ON tasks(project_id);
        CREATE INDEX IF NOT EXISTS columns_project_idx ON columns(project_id);
        ",
    )
    .map_err(|error| format!("Не удалось создать схему: {error}"))?;
    ensure_task_link_columns(conn)?;
    ensure_task_mr_links(conn)?;
    ensure_task_column_id(conn)?;
    ensure_project_columns(conn)?;
    crate::notes::ensure(conn)?;
    crate::workout::ensure(conn)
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

fn ensure_task_mr_links(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS task_mr_links (
            task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
            position INTEGER NOT NULL,
            url TEXT NOT NULL,
            PRIMARY KEY (task_id, position)
        );
        CREATE INDEX IF NOT EXISTS task_mr_links_task_idx ON task_mr_links(task_id);
        ",
    )
    .map_err(|error| format!("Не удалось создать ссылки на MR: {error}"))?;
    let transaction = conn.unchecked_transaction().map_err(|error| error.to_string())?;
    transaction
        .execute(
            "INSERT INTO task_mr_links (task_id, position, url)
             SELECT id, 0, mr_url FROM tasks
             WHERE mr_url IS NOT NULL AND mr_url != ''
               AND id NOT IN (SELECT task_id FROM task_mr_links)",
            [],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute("UPDATE tasks SET mr_url = NULL WHERE mr_url IS NOT NULL", [])
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(())
}

fn ensure_task_column_id(conn: &Connection) -> Result<(), String> {
    let columns = task_column_names(conn)?;
    if !columns.iter().any(|column| column == "column_id") {
        conn.execute("ALTER TABLE tasks ADD COLUMN column_id TEXT", [])
            .map_err(|error| format!("Не удалось добавить колонку задачи: {error}"))?;
    }
    Ok(())
}

const DEFAULT_COLUMNS: [(&str, &str, i64, i64, i64); 4] = [
    ("todo", "Надо сделать", 0, 0, 0),
    ("in_progress", "В работе", 1, 0, 0),
    ("review", "На ревью", 2, 1, 0),
    ("testing", "На тестировании", 3, 0, 1),
];

fn seed_default_columns(conn: &Connection, project_id: &str) -> Result<[String; 4], String> {
    let mut ids = [String::new(), String::new(), String::new(), String::new()];
    for (index, (_status, name, position, is_review, is_testing)) in DEFAULT_COLUMNS.iter().enumerate() {
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO columns (id, project_id, name, position, is_review, is_testing)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, project_id, name, position, is_review, is_testing],
        )
        .map_err(|error| error.to_string())?;
        ids[index] = id;
    }
    Ok(ids)
}

fn ensure_project_columns(conn: &Connection) -> Result<(), String> {
    let mut statement = conn
        .prepare("SELECT id FROM projects")
        .map_err(|error| error.to_string())?;
    let project_ids = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(statement);
    for project_id in project_ids {
        let existing: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM columns WHERE project_id = ?1",
                params![project_id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if existing > 0 {
            continue;
        }
        let ids = seed_default_columns(conn, &project_id)?;
        for (index, (status, _name, _position, _review, _testing)) in DEFAULT_COLUMNS.iter().enumerate() {
            conn.execute(
                "UPDATE tasks SET column_id = ?1
                 WHERE project_id = ?2 AND status = ?3 AND column_id IS NULL",
                params![ids[index], project_id, status],
            )
            .map_err(|error| error.to_string())?;
        }
        conn.execute(
            "UPDATE tasks SET column_id = ?1
             WHERE project_id = ?2 AND status != 'merged' AND column_id IS NULL",
            params![ids[0], project_id],
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) fn now() -> String {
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
        let notes = crate::notes::summaries(conn, &project.id)?;
        let mut columns = load_columns(conn, &project.id)?;
        for column in &mut columns {
            column.count = tasks
                .iter()
                .filter(|task| task.status != TaskStatus::Merged && task.column_id.as_deref() == Some(column.id.as_str()))
                .count() as i64;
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
            columns,
            tasks,
            notes,
        });
    }
    let review_count = projects
        .iter()
        .flat_map(|project| &project.columns)
        .filter(|column| column.is_review)
        .map(|column| column.count)
        .sum();
    let section = conn
        .query_row("SELECT value FROM settings WHERE key = 'section'", [], |row| row.get::<_, String>(0))
        .optional()
        .map_err(|error| error.to_string())?
        .filter(|value| value == "tasks" || value == "workouts")
        .unwrap_or_else(|| "tasks".to_string());
    let workout = crate::workout::load(conn)?;
    Ok(AppState {
        view,
        section,
        projects,
        review_count,
        workout,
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

fn load_columns(conn: &Connection, project_id: &str) -> Result<Vec<Column>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, name, position, is_review, is_testing
             FROM columns WHERE project_id = ?1 ORDER BY position ASC, id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![project_id], |row| {
            Ok(Column {
                id: row.get(0)?,
                name: row.get(1)?,
                position: row.get(2)?,
                is_review: row.get::<_, i64>(3)? != 0,
                is_testing: row.get::<_, i64>(4)? != 0,
                count: 0,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

fn load_tasks(conn: &Connection, project_id: &str) -> Result<Vec<Task>, String> {
    let mut statement = conn
        .prepare(
            "SELECT id, project_id, number, title, status, column_id, task_url, merged_commit, merged_subject, created_at, updated_at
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
        let (id, project_id, number, title, status, column_id, task_url, merged_commit, merged_subject, created_at, updated_at) =
            row.map_err(|error| error.to_string())?;
        let status = TaskStatus::from_db(&status);
        tasks.push(Task {
            id,
            project_id,
            number,
            title,
            column_id: if status == TaskStatus::Merged { None } else { column_id },
            status,
            task_url,
            mr_urls: Vec::new(),
            merged_commit,
            merged_subject,
            created_at,
            updated_at,
        });
    }
    drop(statement);
    let mr_urls = load_mr_urls(conn, project_id)?;
    for task in &mut tasks {
        if let Some(urls) = mr_urls.get(&task.id) {
            task.mr_urls.clone_from(urls);
        }
    }
    Ok(tasks)
}

fn load_mr_urls(conn: &Connection, project_id: &str) -> Result<HashMap<String, Vec<String>>, String> {
    let mut statement = conn
        .prepare(
            "SELECT link.task_id, link.url
             FROM task_mr_links link
             JOIN tasks ON tasks.id = link.task_id
             WHERE tasks.project_id = ?1
             ORDER BY link.position ASC, link.url ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![project_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|error| error.to_string())?;
    let mut urls = HashMap::new();
    for row in rows {
        let (task_id, url) = row.map_err(|error| error.to_string())?;
        urls.entry(task_id).or_insert_with(Vec::new).push(url);
    }
    Ok(urls)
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
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO projects (id, name, color, repo_path, watch_branch, git_error, created_at, updated_at)
         VALUES (?1, ?2, ?3, NULL, 'dev', NULL, ?4, ?4)",
        params![id, name, next_color(&colors), timestamp],
    )
    .map_err(|error| error.to_string())?;
    seed_default_columns(conn, &id)?;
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
    let column_id: Option<String> = conn
        .query_row(
            "SELECT id FROM columns WHERE project_id = ?1 ORDER BY position ASC, id ASC LIMIT 1",
            params![project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(column_id) = column_id else {
        return Err("У проекта нет колонок".into());
    };
    let timestamp = now();
    match conn.execute(
        "INSERT INTO tasks (id, project_id, number, title, status, column_id, task_url, mr_url, merged_commit, merged_subject, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'active', ?5, NULL, NULL, NULL, NULL, ?6, ?6)",
        params![Uuid::new_v4().to_string(), project_id, number, title, column_id, timestamp],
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

pub fn create_column(conn: &Connection, project_id: &str, name: &str) -> Result<(), String> {
    let name = normalize_column_name(name)?;
    let exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM projects WHERE id = ?1", params![project_id], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if exists == 0 {
        return Err("Проект не найден".into());
    }
    let duplicate: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM columns WHERE project_id = ?1 AND name = ?2",
            params![project_id, name],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if duplicate > 0 {
        return Err("Такая колонка уже есть".into());
    }
    let position: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM columns WHERE project_id = ?1",
            params![project_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO columns (id, project_id, name, position, is_review, is_testing)
         VALUES (?1, ?2, ?3, ?4, 0, 0)",
        params![Uuid::new_v4().to_string(), project_id, name, position],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn delete_column(conn: &Connection, id: &str) -> Result<(), String> {
    let project_id: String = conn
        .query_row("SELECT project_id FROM columns WHERE id = ?1", params![id], |row| row.get(0))
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Колонка не найдена".to_string())?;
    let mut statement = conn
        .prepare("SELECT id, position FROM columns WHERE project_id = ?1 ORDER BY position ASC, id ASC")
        .map_err(|error| error.to_string())?;
    let columns = statement
        .query_map(params![project_id], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    drop(statement);
    if columns.len() < 2 {
        return Err("Нужна хотя бы одна колонка".into());
    }
    let index = columns
        .iter()
        .position(|(column_id, _)| column_id == id)
        .ok_or_else(|| "Колонка не найдена".to_string())?;
    let fallback = if index > 0 { index - 1 } else { index + 1 };
    let fallback_id = &columns[fallback].0;
    conn.execute_batch("BEGIN").map_err(|error| error.to_string())?;
    let moved = conn.execute(
        "UPDATE tasks SET column_id = ?1, updated_at = ?2 WHERE column_id = ?3 AND status != 'merged'",
        params![fallback_id, now(), id],
    );
    if let Err(error) = moved {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(error.to_string());
    }
    let deleted = conn.execute("DELETE FROM columns WHERE id = ?1", params![id]);
    match deleted {
        Ok(0) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err("Колонка не найдена".into())
        }
        Ok(_) => conn.execute_batch("COMMIT").map_err(|error| error.to_string()),
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error.to_string())
        }
    }
}

pub fn set_task_column(conn: &Connection, id: &str, column_id: &str) -> Result<(), String> {
    let task: Option<(String, String)> = conn
        .query_row(
            "SELECT project_id, status FROM tasks WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((project_id, status)) = task else {
        return Err("Задача не найдена".into());
    };
    let column_project: Option<String> = conn
        .query_row("SELECT project_id FROM columns WHERE id = ?1", params![column_id], |row| row.get(0))
        .optional()
        .map_err(|error| error.to_string())?;
    if column_project.as_deref() != Some(project_id.as_str()) {
        return Err("Колонка не из этого проекта".into());
    }
    let updated = if status == "merged" {
        conn.execute(
            "UPDATE tasks
             SET status = 'active', column_id = ?1, merged_commit = NULL, merged_subject = NULL, updated_at = ?2
             WHERE id = ?3",
            params![column_id, now(), id],
        )
    } else {
        conn.execute(
            "UPDATE tasks SET column_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![column_id, now(), id],
        )
    }
    .map_err(|error| error.to_string())?;
    if updated == 0 {
        return Err("Задача не найдена".into());
    }
    Ok(())
}

pub fn set_task_links(conn: &Connection, id: &str, task_url: &str, mr_urls: &[String]) -> Result<(), String> {
    let task_url = normalize_http_url(task_url)?;
    let mut links = Vec::new();
    for url in mr_urls {
        let Some(url) = normalize_http_url(url)? else {
            continue;
        };
        if !links.iter().any(|existing: &String| existing == &url) {
            links.push(url);
        }
    }
    if links.len() > 20 {
        return Err("Можно добавить не больше 20 ссылок на MR".into());
    }
    let exists: i64 = conn
        .query_row("SELECT COUNT(*) FROM tasks WHERE id = ?1", params![id], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if exists == 0 {
        return Err("Задача не найдена".into());
    }
    let transaction = conn.unchecked_transaction().map_err(|error| error.to_string())?;
    transaction
        .execute(
            "UPDATE tasks SET task_url = ?1, updated_at = ?2 WHERE id = ?3",
            params![task_url, now(), id],
        )
        .map_err(|error| error.to_string())?;
    transaction
        .execute("DELETE FROM task_mr_links WHERE task_id = ?1", params![id])
        .map_err(|error| error.to_string())?;
    for (position, url) in links.iter().enumerate() {
        transaction
            .execute(
                "INSERT INTO task_mr_links (task_id, position, url) VALUES (?1, ?2, ?3)",
                params![id, position as i64, url],
            )
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())?;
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

pub fn set_section(conn: &Connection, section: &str) -> Result<(), String> {
    if section != "tasks" && section != "workouts" {
        return Err("Неизвестный раздел".into());
    }
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('section', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![section],
    )
    .map_err(|error| error.to_string())?;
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
             SET status = 'merged', column_id = NULL, merged_commit = ?1, merged_subject = ?2, updated_at = ?3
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

        set_task_links(
            &conn,
            &task_id,
            "https://tracker.example/12",
            &[
                "https://gitlab.example/mr/3".into(),
                "  ".into(),
                "https://gitlab.example/mr/4".into(),
                "https://gitlab.example/mr/3".into(),
            ],
        )
        .unwrap();
        let task = load_state(&conn).unwrap().projects.into_iter().next().unwrap().tasks.into_iter().next().unwrap();
        assert_eq!(task.task_url.as_deref(), Some("https://tracker.example/12"));
        assert_eq!(
            task.mr_urls,
            vec!["https://gitlab.example/mr/3".to_string(), "https://gitlab.example/mr/4".to_string()]
        );

        set_task_links(&conn, &task_id, "", &["  ".into()]).unwrap();
        let task = load_state(&conn).unwrap().projects.into_iter().next().unwrap().tasks.into_iter().next().unwrap();
        assert_eq!(task.task_url, None);
        assert!(task.mr_urls.is_empty());
        assert!(set_task_links(&conn, &task_id, "javascript:alert(1)", &[]).is_err());
    }

    #[test]
    fn keeps_an_existing_mr_link_when_several_are_allowed() {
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
                task_url TEXT,
                mr_url TEXT,
                merged_commit TEXT,
                merged_subject TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(project_id, number)
            );
            CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO projects (id, name, color, watch_branch, created_at, updated_at)
            VALUES ('p', 'glcore', '#E5484D', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
            INSERT INTO tasks (id, project_id, number, title, status, mr_url, created_at, updated_at)
            VALUES ('t', 'p', 12, 'Оплата', 'todo', 'https://gitlab.example/mr/9', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
            ",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let task = load_state(&conn).unwrap().projects.into_iter().next().unwrap().tasks.into_iter().next().unwrap();
        assert_eq!(task.mr_urls, vec!["https://gitlab.example/mr/9".to_string()]);
        let stored: Option<String> = conn.query_row("SELECT mr_url FROM tasks WHERE id = 't'", [], |row| row.get(0)).unwrap();
        assert_eq!(stored, None);
        migrate(&conn).unwrap();
        let task = load_state(&conn).unwrap().projects.into_iter().next().unwrap().tasks.into_iter().next().unwrap();
        assert_eq!(task.mr_urls, vec!["https://gitlab.example/mr/9".to_string()]);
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

    #[test]
    fn keeps_existing_review_tasks_in_the_review_column() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE projects (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT NOT NULL,
                repo_path TEXT, watch_branch TEXT NOT NULL DEFAULT 'dev', git_error TEXT,
                created_at TEXT NOT NULL, updated_at TEXT NOT NULL
            );
            CREATE TABLE tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                number INTEGER NOT NULL, title TEXT NOT NULL, status TEXT NOT NULL,
                merged_commit TEXT, merged_subject TEXT,
                created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
                UNIQUE(project_id, number)
            );
            CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            ",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, color, watch_branch, created_at, updated_at)
             VALUES ('p1', 'glcore', '#E5484D', 'dev', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tasks (id, project_id, number, title, status, created_at, updated_at)
             VALUES ('t1', 'p1', 12, 'Оплата', 'review', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        migrate(&conn).unwrap();
        let state = load_state(&conn).unwrap();
        assert_eq!(state.review_count, 1);
        let review = state.projects[0].columns.iter().find(|column| column.is_review).unwrap();
        assert_eq!(review.count, 1);
        assert_eq!(state.projects[0].tasks[0].column_id.as_deref(), Some(review.id.as_str()));
        assert_eq!(state.projects[0].tasks[0].status, TaskStatus::Active);
    }

    #[test]
    fn adds_a_column_and_moves_tasks_when_it_is_deleted() {
        let conn = open_memory();
        create_project(&conn, "glcore").unwrap();
        let project_id = load_state(&conn).unwrap().projects[0].id.clone();
        create_task(&conn, &project_id, "12", "Оплата").unwrap();
        create_column(&conn, &project_id, "  Готово ").unwrap();
        assert!(create_column(&conn, &project_id, "Готово").is_err());

        let state = load_state(&conn).unwrap();
        let custom = state.projects[0].columns.iter().find(|column| column.name == "Готово").unwrap();
        let task_id = state.projects[0].tasks[0].id.clone();
        set_task_column(&conn, &task_id, &custom.id).unwrap();
        delete_column(&conn, &custom.id).unwrap();

        let state = load_state(&conn).unwrap();
        let testing = state.projects[0].columns.iter().find(|column| column.is_testing).unwrap();
        assert_eq!(state.projects[0].tasks[0].column_id.as_deref(), Some(testing.id.as_str()));
        assert!(state.projects[0].columns.iter().all(|column| column.name != "Готово"));

        let mut ids: Vec<String> = state.projects[0].columns.iter().map(|column| column.id.clone()).collect();
        while ids.len() > 1 {
            delete_column(&conn, ids.last().unwrap()).unwrap();
            ids.pop();
        }
        assert!(delete_column(&conn, &ids[0]).is_err());
    }
}
