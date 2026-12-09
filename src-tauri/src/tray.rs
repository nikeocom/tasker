use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, LogicalSize, Manager, Size, WebviewWindow};

const TRAY_ID: &str = "main";

pub fn setup(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let icon = Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .icon_templated(icon)
        .tooltip("Tasker")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn set_review_count(app: &AppHandle, count: i64) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let title = if count > 0 { Some(count.to_string()) } else { None };
    let _ = tray.set_title(title);
}

pub fn resize_for_view(app: &AppHandle, view: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let (width, height) = if view == "full" { (1000.0, 760.0) } else { (440.0, 640.0) };
    let _ = window.set_size(Size::Logical(LogicalSize { width, height }));
}

fn toggle_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match window.is_visible() {
        Ok(true) => {
            let _ = window.hide();
        }
        _ => show_main(&window),
    }
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        show_main(&window);
    }
}

fn show_main(window: &WebviewWindow) {
    let _ = window.show();
    place(window);
    let _ = window.unminimize();
    let _ = window.set_focus();
}

fn place(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let scale = monitor.scale_factor();
    let screen = monitor.size();
    let origin = monitor.position();
    let margin = (12.0 * scale) as i32;
    let top = (8.0 * scale) as i32;
    let x = origin.x + screen.width as i32 - size.width as i32 - margin;
    let y = origin.y + top;
    let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }));
}
