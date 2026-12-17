mod commands;
mod db;
mod git;
mod model;
mod notes;
mod tray;
mod workout;

use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

use crate::db::Db;
use crate::git::Poller;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(webview) = window.get_webview_window(window.label()) {
                    tray::keep_on_screen(&webview);
                }
            }
            _ => {}
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let dir = app.path().app_data_dir()?;
            let conn = db::open_at(&dir.join("tasker.db")).map_err(std::io::Error::other)?;
            app.manage(Db {
                conn: Mutex::new(conn),
                revision: std::sync::atomic::AtomicU64::new(0),
            });

            tray::setup(app)?;
            let state = db::read_state(app.state::<Db>().inner(), |_| {}).map_err(std::io::Error::other)?;
            tray::resize_window(app.handle(), &state.section, &state.view);
            tray::set_review_count(app.handle(), state.review_count);

            let sender = git::spawn(app.handle().clone());
            app.manage(Poller { tx: Mutex::new(sender) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::create_project,
            commands::delete_project,
            commands::set_project_repo,
            commands::create_task,
            commands::create_column,
            commands::delete_column,
            commands::set_task_column,
            commands::set_task_links,
            commands::open_url,
            commands::delete_task,
            commands::set_view,
            commands::set_section,
            commands::set_muscle_target,
            commands::create_muscle,
            commands::delete_muscle,
            commands::create_template,
            commands::update_template,
            commands::delete_template,
            commands::schedule_template,
            commands::move_exercise,
            commands::set_day_habit,
            commands::set_exercise_done,
            commands::delete_exercise,
            commands::reset_workout_week,
            commands::create_note,
            commands::open_note,
            commands::get_note,
            commands::update_note,
            commands::delete_note,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tasker");
}
