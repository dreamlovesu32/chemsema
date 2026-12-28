use crate::*;

#[tauri::command]
pub(crate) fn desktop_window_set_title(window: WebviewWindow, title: String) -> Result<(), String> {
    let title = title.trim();
    window
        .set_title(if title.is_empty() { "ChemSema" } else { title })
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn desktop_window_minimize(window: WebviewWindow) -> Result<(), String> {
    window.minimize().map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn desktop_window_toggle_maximize(window: WebviewWindow) -> Result<(), String> {
    if window.is_maximized().map_err(|error| error.to_string())? {
        window.unmaximize().map_err(|error| error.to_string())
    } else {
        window.maximize().map_err(|error| error.to_string())
    }
}

#[tauri::command]
pub(crate) fn desktop_window_close(window: WebviewWindow) -> Result<(), String> {
    window.close().map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn desktop_window_destroy(window: WebviewWindow) -> Result<(), String> {
    window.destroy().map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn desktop_window_start_dragging(window: WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) fn desktop_window_is_maximized(window: WebviewWindow) -> Result<bool, String> {
    window.is_maximized().map_err(|error| error.to_string())
}

// Windows can deadlock if a WebView is created in a synchronous IPC callback.
#[tauri::command]
pub(crate) async fn desktop_window_detach_document(
    app: tauri::AppHandle,
    document: DesktopDetachedDocumentPayload,
    screen_x: Option<f64>,
    screen_y: Option<f64>,
) -> Result<String, String> {
    let url = editor_window_url(&app)?;
    let label = next_document_window_label();
    let title = if document.title.trim().is_empty() {
        String::from("Untitled")
    } else {
        document.title.trim().to_owned()
    };
    let state = app.state::<DesktopState>();
    let (loaded, result) = std::sync::mpsc::channel();
    {
        let mut pending = state
            .pending_detached_documents
            .lock()
            .map_err(|error| error.to_string())?;
        pending.insert(
            label.clone(),
            PendingDetachedDocument {
                document: Some(document),
                loaded,
            },
        );
    }
    let mut builder = WebviewWindowBuilder::new(&app, label.clone(), url)
        .title(title)
        .inner_size(1280.0, 900.0)
        .min_inner_size(960.0, 640.0)
        .resizable(true)
        .decorations(false)
        .shadow(true)
        .drag_and_drop(true)
        .focused(true);
    if let (Some(x), Some(y)) = (screen_x, screen_y) {
        builder = builder.position((x - 240.0).max(0.0), (y - 20.0).max(0.0));
    }
    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            if let Ok(mut pending) = state.pending_detached_documents.lock() {
                pending.remove(&label);
            }
            return Err(error.to_string());
        }
    };
    #[cfg(target_os = "windows")]
    fit_new_editor_window_to_work_area(&window);
    let load_result = tauri::async_runtime::spawn_blocking(move || {
        result.recv_timeout(std::time::Duration::from_secs(30))
    })
    .await;
    if matches!(load_result, Ok(Ok(true))) {
        return Ok(label);
    }
    if let Ok(mut pending) = state.pending_detached_documents.lock() {
        pending.remove(&label);
    }
    let _ = window.destroy();
    Err(
        "The new editor did not load the detached document. The original tab is still open."
            .to_owned(),
    )
}

#[tauri::command]
pub(crate) fn desktop_window_take_detached_document(
    window: WebviewWindow,
    state: tauri::State<'_, DesktopState>,
) -> Result<Option<DesktopDetachedDocumentPayload>, String> {
    let mut pending = state
        .pending_detached_documents
        .lock()
        .map_err(|error| error.to_string())?;
    Ok(pending
        .get_mut(window.label())
        .and_then(|entry| entry.document.take()))
}

#[tauri::command]
pub(crate) fn desktop_window_finish_detached_document(
    window: WebviewWindow,
    state: tauri::State<'_, DesktopState>,
    loaded: bool,
) -> Result<(), String> {
    let mut pending = state
        .pending_detached_documents
        .lock()
        .map_err(|error| error.to_string())?;
    let label = window.label();
    if !pending
        .get(label)
        .is_some_and(|entry| entry.document.is_none())
    {
        return Err("This window has no detached document waiting for acknowledgment.".to_owned());
    }
    let Some(entry) = pending.remove(label) else {
        return Err("This window has no pending detached document.".to_owned());
    };
    let _ = entry.loaded.send(loaded);
    Ok(())
}
