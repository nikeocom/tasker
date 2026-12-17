use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow};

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

pub fn resize_window(app: &AppHandle, section: &str, view: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let (width, height) = if section == "workouts" {
        (1180.0, 820.0)
    } else if view == "full" {
        (1000.0, 760.0)
    } else {
        (440.0, 640.0)
    };
    let _ = window.set_size(Size::Logical(LogicalSize { width, height }));
    keep_on_screen(&window);
}

fn toggle_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match window.is_visible() {
        Ok(true) => {
            let _ = window.unminimize();
            let _ = window.set_focus();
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
    let (work_x, work_y, work_w, _) = work_bounds(&monitor);
    let margin = margin_px(monitor.scale_factor());
    let x = work_x + work_w as i32 - size.width as i32 - margin;
    let y = work_y + margin;
    let _ = window.set_position(Position::Physical(PhysicalPosition { x, y }));
    keep_on_screen(window);
}

static FITTING: AtomicBool = AtomicBool::new(false);

pub fn keep_on_screen(window: &WebviewWindow) {
    if FITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    fit_window(window);
    FITTING.store(false, Ordering::SeqCst);
}

fn fit_window(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let Ok(outer) = window.outer_size() else {
        return;
    };
    let Ok(inner) = window.inner_size() else {
        return;
    };
    let (work_x, work_y, work_w, work_h) = work_bounds(&monitor);
    let margin = margin_px(monitor.scale_factor());
    let max_outer_w = (work_w as i32 - margin * 2).max(1) as u32;
    let max_outer_h = (work_h as i32 - margin * 2).max(1) as u32;
    let chrome_w = outer.width.saturating_sub(inner.width);
    let chrome_h = outer.height.saturating_sub(inner.height);
    if outer.width > max_outer_w.saturating_add(2) || outer.height > max_outer_h.saturating_add(2) {
        let content_w = max_outer_w.min(outer.width).saturating_sub(chrome_w).max(1);
        let content_h = max_outer_h.min(outer.height).saturating_sub(chrome_h).max(1);
        let _ = window.set_size(Size::Physical(PhysicalSize {
            width: content_w,
            height: content_h,
        }));
    }
    let Ok(outer) = window.outer_size() else {
        return;
    };
    let Ok(position) = window.outer_position() else {
        return;
    };
    let (x, y) = clamp_origin(
        position.x,
        position.y,
        outer.width as i32,
        outer.height as i32,
        work_x,
        work_y,
        work_w as i32,
        work_h as i32,
        margin,
    );
    if x != position.x || y != position.y {
        let _ = window.set_position(Position::Physical(PhysicalPosition { x, y }));
    }
}

fn work_bounds(monitor: &Monitor) -> (i32, i32, u32, u32) {
    let work = monitor.work_area();
    if work.size.width > 0 && work.size.height > 0 {
        (work.position.x, work.position.y, work.size.width, work.size.height)
    } else {
        let origin = monitor.position();
        (origin.x, origin.y, monitor.size().width, monitor.size().height)
    }
}

fn margin_px(scale: f64) -> i32 {
    (12.0 * scale).round() as i32
}

fn clamp_origin(x: i32, y: i32, width: i32, height: i32, work_x: i32, work_y: i32, work_w: i32, work_h: i32, margin: i32) -> (i32, i32) {
    let left = work_x + margin;
    let top = work_y + margin;
    let mut x = x;
    let mut y = y;
    let right_limit = work_x + work_w - margin - width;
    let bottom_limit = work_y + work_h - margin - height;
    if x > right_limit {
        x = right_limit;
    }
    if y > bottom_limit {
        y = bottom_limit;
    }
    if x < left {
        x = left;
    }
    if y < top {
        y = top;
    }
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::clamp_origin;

    #[test]
    fn pulls_a_window_back_from_the_right_and_bottom_edges() {
        assert_eq!(clamp_origin(1000, 12, 800, 640, 0, 0, 1440, 900, 12), (628, 12));
        assert_eq!(clamp_origin(12, 700, 440, 640, 0, 0, 1440, 900, 12), (12, 248));
    }

    #[test]
    fn pins_an_oversized_window_to_the_top_left_of_the_work_area() {
        assert_eq!(clamp_origin(400, 400, 2000, 2000, 0, 0, 1440, 900, 12), (12, 12));
    }

    #[test]
    fn leaves_a_window_that_already_fits() {
        assert_eq!(clamp_origin(100, 80, 440, 640, 0, 0, 1440, 900, 12), (100, 80));
    }
}
