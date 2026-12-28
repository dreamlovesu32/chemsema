use crate::*;

pub(crate) fn emit_open_paths(app: &tauri::AppHandle, paths: Vec<String>) {
    emit_open_paths_at(app, paths, None);
}

pub(crate) fn emit_open_paths_at(
    app: &tauri::AppHandle,
    paths: Vec<String>,
    drop_position_physical: Option<[f64; 2]>,
) {
    if paths.is_empty() {
        return;
    }
    trace_desktop_event(format!("emit_open_paths paths={paths:?}"));
    let target = app
        .webview_windows()
        .into_values()
        .find(|window| window.is_focused().unwrap_or(false))
        .or_else(|| app.get_webview_window("main"))
        .or_else(|| app.webview_windows().into_values().next());
    if let Some(window) = target {
        trace_desktop_event(format!("emit_open_paths target={}", window.label()));
        focus_webview_window(&window);
        let _ = window.emit(
            EVENT_DESKTOP_OPEN_PATHS,
            DesktopOpenPathsPayload {
                paths,
                drop_position_physical,
            },
        );
        return;
    }
    trace_desktop_event("emit_open_paths queued=no_window");
    if let Some(state) = app.try_state::<DesktopState>() {
        if let Ok(mut pending) = state.pending_open_paths.lock() {
            pending.extend(paths);
        }
    }
}

pub(crate) fn editor_window_url(app: &tauri::AppHandle) -> Result<WebviewUrl, String> {
    let query = "chemsemaWindow=1";
    if tauri::is_dev() {
        let mut url = app
            .config()
            .build
            .dev_url
            .clone()
            .ok_or_else(|| "Desktop dev URL is unavailable.".to_string())?;
        url.set_query(Some(query));
        return Ok(WebviewUrl::External(url));
    }
    Ok(WebviewUrl::App(PathBuf::from(format!(
        "index.html?{query}"
    ))))
}

pub(crate) fn next_document_window_label() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_WINDOW: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT_WINDOW.fetch_add(1, Ordering::Relaxed);
    format!("document-{sequence}")
}

pub(crate) fn focus_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        focus_webview_window(&window);
    }
}

pub(crate) fn focus_webview_window(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

#[cfg(target_os = "windows")]
pub(crate) fn fit_new_editor_window_to_work_area(window: &WebviewWindow) {
    if let Err(error) = fit_new_editor_window(window) {
        trace_desktop_event(format!("fit_new_editor_window_to_work_area: {error}"));
    }
}

#[cfg(target_os = "windows")]
fn fit_new_editor_window(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_maximized()? || window.is_fullscreen()? {
        return Ok(());
    }
    let Some(monitor) = window.current_monitor()? else {
        return Ok(());
    };
    let area = monitor.work_area();
    if area.size.width == 0 || area.size.height == 0 {
        return Ok(());
    }
    let inner_size = window.inner_size()?;
    let inner = window.inner_position()?;
    let (x, width) = fit_window_axis(inner.x, inner_size.width, area.position.x, area.size.width);
    let (y, height) = fit_window_axis(
        inner.y,
        inner_size.height,
        area.position.y,
        area.size.height,
    );
    if width != inner_size.width || height != inner_size.height {
        let minimum =
            tauri::LogicalSize::new(960.0, 640.0).to_physical::<u32>(window.scale_factor()?);
        if minimum.width > area.size.width || minimum.height > area.size.height {
            window.set_min_size(Some(tauri::PhysicalSize::new(
                minimum.width.min(area.size.width),
                minimum.height.min(area.size.height),
            )))?;
        }
        window.set_size(tauri::PhysicalSize::new(width, height))?;
    }
    let actual_inner = window.inner_position()?;
    if x != actual_inner.x || y != actual_inner.y {
        let outer = window.outer_position()?;
        // set_position takes the outer origin even though the work-area fit uses the client.
        window.set_position(tauri::PhysicalPosition::new(
            outer.x + x - actual_inner.x,
            outer.y + y - actual_inner.y,
        ))?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn fit_window_axis(start: i32, length: u32, work_start: i32, work_length: u32) -> (i32, u32) {
    let length = length.min(work_length);
    let work_end = i64::from(work_start) + i64::from(work_length - length);
    let start = i64::from(start).clamp(i64::from(work_start), work_end);
    (start as i32, length)
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::fit_window_axis;

    #[test]
    fn editor_window_preserves_fit_and_respects_taskbar_and_monitor_origin() {
        assert_eq!(fit_window_axis(50, 600, 0, 720), (50, 600));
        assert_eq!(fit_window_axis(1, 780, 0, 720), (0, 720));
        assert_eq!(fit_window_axis(40, 640, 48, 752), (48, 640));
        assert_eq!(fit_window_axis(-120, 900, -1280, 1280), (-900, 900));
    }
}
