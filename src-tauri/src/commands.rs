use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::db::{self, Db};
use crate::git::{PollKind, Poller};
use crate::model::{normalize_http_url, AppState, Note, NoteBlock};
use crate::notes;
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
    let note_ids = {
        let conn = db::lock(&db);
        notes::ids_for_project(&conn, &id).unwrap_or_default()
    };
    let state = db::write_state(&db, |conn| db::delete_project(conn, &id), |state| paint_tray(&app, state))?;
    close_note_windows(&app, &note_ids);
    Ok(state)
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
pub fn set_task_links(app: AppHandle, db: State<Db>, id: String, task_url: String, mr_urls: Vec<String>) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| db::set_task_links(conn, &id, &task_url, &mr_urls),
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
    tray::resize_window(&app, &state.section, &state.view);
    Ok(state)
}

#[tauri::command]
pub fn set_section(app: AppHandle, db: State<Db>, section: String) -> Result<AppState, String> {
    let state = db::write_state(&db, |conn| db::set_section(conn, &section), |state| paint_tray(&app, state))?;
    tray::resize_window(&app, &state.section, &state.view);
    Ok(state)
}

#[tauri::command]
pub fn set_muscle_target(app: AppHandle, db: State<Db>, muscle: String, weekly_sets: i64) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::set_muscle_target(conn, &muscle, weekly_sets),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn create_muscle(app: AppHandle, db: State<Db>, name: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| crate::workout::create_muscle(conn, &name), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn delete_muscle(app: AppHandle, db: State<Db>, name: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| crate::workout::delete_muscle(conn, &name), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn create_template(
    app: AppHandle,
    db: State<Db>,
    name: String,
    muscle: String,
    sets: i64,
    weight: String,
) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::create_template(conn, &name, &muscle, sets, &weight),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn update_template(
    app: AppHandle,
    db: State<Db>,
    id: String,
    name: String,
    muscle: String,
    sets: i64,
    weight: String,
) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::update_template(conn, &id, &name, &muscle, sets, &weight),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn delete_template(app: AppHandle, db: State<Db>, id: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| crate::workout::delete_template(conn, &id), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn schedule_template(app: AppHandle, db: State<Db>, id: String, day: i64) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::schedule_template(conn, &id, day),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn move_exercise(app: AppHandle, db: State<Db>, id: String, day: i64) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::move_exercise(conn, &id, day),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn set_day_habit(app: AppHandle, db: State<Db>, day: i64, kind: String, done: bool) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::set_day_habit(conn, day, &kind, done),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn set_exercise_done(app: AppHandle, db: State<Db>, id: String, done: bool) -> Result<AppState, String> {
    db::write_state(
        &db,
        |conn| crate::workout::set_exercise_done(conn, &id, done),
        |state| paint_tray(&app, state),
    )
}

#[tauri::command]
pub fn delete_exercise(app: AppHandle, db: State<Db>, id: String) -> Result<AppState, String> {
    db::write_state(&db, |conn| crate::workout::delete_exercise(conn, &id), |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn reset_workout_week(app: AppHandle, db: State<Db>) -> Result<AppState, String> {
    db::write_state(&db, crate::workout::reset_week, |state| paint_tray(&app, state))
}

#[tauri::command]
pub fn create_note(app: AppHandle, db: State<Db>, project_id: String) -> Result<AppState, String> {
    let created = Mutex::new(None);
    let state = db::write_state(
        &db,
        |conn| {
            let id = notes::create(conn, &project_id)?;
            *created.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(id);
            Ok(())
        },
        |state| paint_tray(&app, state),
    )?;
    let _ = app.emit("state-changed", &state);
    if let Some(id) = created.into_inner().unwrap_or_else(|poison| poison.into_inner()) {
        let project_name = state
            .projects
            .iter()
            .find(|project| project.id == project_id)
            .map(|project| project.name.as_str())
            .unwrap_or("");
        open_note_window(&app, &id, &note_title("Заметка", project_name))?;
    }
    Ok(state)
}

#[tauri::command]
pub fn open_note(app: AppHandle, db: State<Db>, id: String) -> Result<(), String> {
    let note = {
        let conn = db::lock(&db);
        notes::get(&conn, &id)?
    };
    open_note_window(&app, &note.id, &note_title(&note.title, &note.project_name))
}

#[tauri::command]
pub fn get_note(db: State<Db>, id: String) -> Result<Note, String> {
    let conn = db::lock(&db);
    notes::get(&conn, &id)
}

#[tauri::command]
pub fn update_note(app: AppHandle, db: State<Db>, id: String, title: String, blocks: Vec<NoteBlock>) -> Result<AppState, String> {
    let state = db::write_state(
        &db,
        |conn| notes::update(conn, &id, &title, &blocks),
        |state| paint_tray(&app, state),
    )?;
    let _ = app.emit("state-changed", &state);
    if let Some(window) = app.get_webview_window(&note_label(&id)) {
        let conn = db::lock(&db);
        if let Ok(note) = notes::get(&conn, &id) {
            let _ = window.set_title(&note_title(&note.title, &note.project_name));
        }
    }
    Ok(state)
}

#[tauri::command]
pub fn delete_note(app: AppHandle, db: State<Db>, id: String) -> Result<AppState, String> {
    let state = db::write_state(&db, |conn| notes::delete(conn, &id), |state| paint_tray(&app, state))?;
    let _ = app.emit("state-changed", &state);
    close_note_windows(&app, &[id]);
    Ok(state)
}

fn note_label(id: &str) -> String {
    format!("note-{id}")
}

fn note_title(title: &str, project: &str) -> String {
    if project.is_empty() {
        title.to_string()
    } else {
        format!("{title} · {project}")
    }
}

fn open_note_window(app: &AppHandle, id: &str, title: &str) -> Result<(), String> {
    let label = note_label(id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_title(title);
        let _ = window.set_focus();
        tray::keep_on_screen(&window);
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(720.0, 840.0)
        .min_inner_size(420.0, 360.0)
        .resizable(true)
        .focused(true)
        .prevent_overflow()
        .build()
        .map_err(|error| format!("Не удалось открыть заметку: {error}"))?;
    tray::keep_on_screen(&window);
    Ok(())
}

fn close_note_windows(app: &AppHandle, ids: &[String]) {
    for id in ids {
        if let Some(window) = app.get_webview_window(&note_label(id)) {
            let _ = window.close();
        }
    }
}
