mod commands;
mod db;
mod git;
mod model;
mod tray;

use std::sync::Mutex;

use tauri::{Manager, WindowEvent};

use crate::db::Db;
use crate::git::Poller;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let dir = app.path().app_data_dir()?;
            let conn = db::open_at(&dir.join("tasker.db")).map_err(std::io::Error::other)?;
            app.manage(Db {
                conn: Mutex::new(conn),
                revision: std::sync::atomic::AtomicU64::new(0),
            });

            if let Some(window) = app.get_webview_window("main") {
                let hidden = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = hidden.hide();
                    }
                });
            }

            tray::setup(app)?;
            let state = db::read_state(app.state::<Db>().inner(), |_| {}).map_err(std::io::Error::other)?;
            tray::resize_for_view(app.handle(), &state.view);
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tasker");
}
