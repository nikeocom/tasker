use tauri::{AppHandle, State};

use crate::db::{self, Db};
use crate::git::{PollKind, Poller};
use crate::model::{normalize_http_url, AppState};
use crate::tray;

fn paint_tray(app: &AppHandle, state: &AppState) {
    tray::set_review_count(app, state.review_count);
}

#[tauri::command]
pub fn get_state(app: AppHandle, db: State<Db>) -> Result<AppState, String> {
    db::read_state(&db, |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn create_project(app: AppHandle, db: State<Db>, name: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| db::create_project(conn, &name), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn delete_project(app: AppHandle, db: State<Db>, id: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| db::delete_project(conn, &id), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn set_project_repo(
    app: AppHandle,
    db: State<Db>,
    poller: State<Poller>,
    id: String,
    repo_path: Option<String>,
    watch_branch: String,
) -> Result<AppState, String> {
    let should_poll = repo_path.as_deref().is_some_and(|path| !path.trim().is_empty());
    let state = db::write_state(
        &db,
        |conn| db::set_project_repo(conn, &id, repo_path, &watch_branch),
        |state| paint_tray(&app, state),
    )?;
    if should_poll {
        if let Ok(sender) = poller.tx.lock() {
            let _ = sender.send(PollKind::Project(id));
        }
    }
    Ok(state)
}

#[tauri::command]
pub fn create_task(app: AppHandle, db: State<Db>, project_id: String, number: String, title: String) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| db::create_task(conn, &project_id, &number, &title),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn create_column(app: AppHandle, db: State<Db>, project_id: String, name: String) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| db::create_column(conn, &project_id, &name),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn delete_column(app: AppHandle, db: State<Db>, id: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| db::delete_column(conn, &id), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn set_task_column(app: AppHandle, db: State<Db>, id: String, column_id: String) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| db::set_task_column(conn, &id, &column_id),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn set_task_links(app: AppHandle, db: State<Db>, id: String, task_url: String, mr_url: String) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| db::set_task_links(conn, &id, &task_url, &mr_url),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let url = normalize_http_url(&url)?.ok_or_else(|| "Пустая ссылка".to_string())?;
    let status = std::process::Command::new("open")
        .arg(&url)
        .status()
        .map_err(|error| format!("Не удалось открыть ссылку: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Не удалось открыть ссылку".into())
    }
}

#[tauri::command]
pub fn delete_task(app: AppHandle, db: State<Db>, id: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| db::delete_task(conn, &id), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn set_view(app: AppHandle, db: State<Db>, view: String) -> Result<AppState, String> {
    let state = db::write_state(&db, |conn| db::set_view(conn, &view), |state| paint_tray(&app, state))?;
    tray::resize_for_view(&app, &state.view);
    Ok(state)
}
