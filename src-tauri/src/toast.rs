//! Toast Windows cliccabili per gli eventi degli agenti. Il plugin
//! notification non espone il click su desktop: qui si usa direttamente
//! `tauri-winrt-notification` (lo stesso crate sotto notify-rust) con
//! `on_activated`, che porta in primo piano la finestra e avvisa il frontend.

use crate::ipc::is_valid_tab_id;

/// Evento Tauri emesso al click su una toast di un agente: `{ tab_id }`.
#[cfg(windows)]
const ACTIVATED_EVENT: &str = "notification-activated";

/// AUMID della toast. Da installata e' l'identifier dell'app (registrato dal
/// bundler NSIS/MSI); da `target\debug|release` nessuna app e' registrata e si
/// ripiega su quello di PowerShell. Stessa logica di tauri-plugin-notification.
#[cfg(windows)]
fn app_id(identifier: &str) -> String {
    use tauri_winrt_notification::Toast;
    let portable = tauri::utils::platform::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.display().to_string()))
        .is_some_and(|dir| {
            let sep = std::path::MAIN_SEPARATOR;
            dir.ends_with(&format!("{sep}target{sep}debug")) || dir.ends_with(&format!("{sep}target{sep}release"))
        });
    if portable {
        Toast::POWERSHELL_APP_ID.to_string()
    } else {
        identifier.to_string()
    }
}

/// Porta la finestra principale in primo piano.
#[cfg(windows)]
fn bring_to_front(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Mostra una toast cliccabile; al click porta in primo piano la finestra e
/// poi chiama `on_click`. Solo Windows: altrove errore, e il frontend ripiega
/// sul plugin.
#[cfg(windows)]
async fn show_clickable(
    app: tauri::AppHandle,
    title: String,
    body: String,
    on_click: impl Fn(&tauri::AppHandle) + Send + 'static,
) -> Result<(), String> {
    // WinRT fuori dal main thread (async + thread bloccante).
    crate::blocking(move || {
        use tauri_winrt_notification::Toast;
        let id = app_id(&app.config().identifier);
        let handle = app.clone();
        Toast::new(&id)
            .title(&title)
            .text1(&body)
            // Il suono lo riproduce gia' l'app.
            .sound(None)
            .on_activated(move |_| {
                bring_to_front(&handle);
                on_click(&handle);
                Ok(())
            })
            .show()
            .map_err(|e| format!("toast non mostrata: {e}"))
    })
    .await
}

#[cfg(not(windows))]
async fn show_clickable(
    _app: tauri::AppHandle,
    _title: String,
    _body: String,
    _on_click: impl Fn(&tauri::AppHandle) + Send + 'static,
) -> Result<(), String> {
    Err("toast cliccabile solo su Windows".to_string())
}

/// Mostra la toast per il tab `tab_id`; al click focus + `notification-activated`.
/// Solo Windows: altrove errore, e il frontend ripiega sul plugin.
#[tauri::command]
pub async fn show_agent_notification(
    app: tauri::AppHandle,
    tab_id: String,
    title: String,
    body: String,
) -> Result<(), String> {
    if !is_valid_tab_id(&tab_id) {
        return Err("id tab non valido".to_string());
    }
    show_clickable(app, title, body, move |_handle| {
        #[cfg(windows)]
        {
            use tauri::Emitter;
            let _ = _handle.emit(ACTIVATED_EVENT, crate::automation::TabEvent { tab_id: tab_id.clone() });
        }
    })
    .await
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct CompletionTarget {
    workspace_id: String,
    kind: String,
    id: String,
}

/// Al click apre il gruppo, obiettivo o milestone nel workspace.
#[tauri::command]
pub async fn show_completion_notification(
    app: tauri::AppHandle,
    target: CompletionTarget,
    title: String,
    body: String,
) -> Result<(), String> {
    if target.workspace_id.is_empty()
        || target.id.is_empty()
        || !matches!(target.kind.as_str(), "group" | "goal" | "milestone")
    {
        return Err("destinazione della notifica non valida".to_string());
    }
    show_clickable(app, title, body, move |_handle| {
        #[cfg(windows)]
        {
            use tauri::Emitter;
            let _ = _handle.emit("completion-notification-activated", target.clone());
        }
    })
    .await
}
