//! Comandi Tauri dell'automazione, invocati dal frontend.

use super::*;

/// Il frontend ha chiuso un tab automatico (utente, app o shell uscita).
#[tauri::command]
pub async fn automation_tab_closed(app: AppHandle, tab_id: String) -> Result<(), String> {
    if !is_valid_tab_id(&tab_id) {
        return Err("id tab non valido".to_string());
    }
    // Il registro puo' essere occupato (callback dell'host): fuori dal main thread.
    crate::blocking(move || {
        let st = app.state::<AutomationState>();
        st.run(&TauriHost(app.clone()), |r| r.tab_closed(&tab_id, now_millis()));
        Ok(())
    })
    .await
}

/// Worker con tab aperto: il frontend ricostruisce lo stato (hot reload).
#[tauri::command]
pub async fn automation_sessions(app: AppHandle) -> Result<Vec<AutomationTabInfo>, String> {
    crate::blocking(move || Ok(app.state::<AutomationState>().open_tabs())).await
}

/// Board del workspace (vuota se non esiste).
#[tauri::command]
pub async fn board_get(app: AppHandle, workspace_id: String) -> Result<BoardView, String> {
    crate::blocking(move || app.state::<AutomationState>().view(&TauriHost(app.clone()), &workspace_id)).await
}

/// Imposta `max_parallel` e/o la pausa della coda.
#[tauri::command]
pub async fn board_set(
    app: AppHandle,
    workspace_id: String,
    max_parallel: Option<u8>,
    paused: Option<bool>,
) -> Result<BoardView, String> {
    crate::blocking(move || {
        boards::board_set(&app.state::<AutomationState>(), &TauriHost(app.clone()), &workspace_id, max_parallel, paused)
    })
    .await
}

/// Nuovo task creato a mano (senza proposta): `NewTaskSpec`.
#[tauri::command]
pub async fn task_create(app: AppHandle, workspace_id: String, spec: Value) -> Result<BoardView, String> {
    crate::blocking(move || {
        boards::task_create(&app.state::<AutomationState>(), &TauriHost(app.clone()), &workspace_id, &spec)
    })
    .await
}

/// Nuovo task di pianificazione creato a mano (`PlanRequest`: titolo, richiesta e,
/// se presenti, modello, repository e ruolo): entra direttamente in coda.
#[tauri::command]
pub async fn plan_task_create(app: AppHandle, workspace_id: String, spec: Value) -> Result<BoardView, String> {
    crate::blocking(move || {
        planner::plan_task_create(&app.state::<AutomationState>(), &TauriHost(app.clone()), &workspace_id, &spec)
    })
    .await
}

/// Modifica di un task `queued` o `failed` (campi di `spec`, gli assenti restano).
#[tauri::command]
pub async fn task_update(
    app: AppHandle,
    workspace_id: String,
    task_id: String,
    patch: Value,
) -> Result<BoardView, String> {
    crate::blocking(move || {
        boards::task_update(&app.state::<AutomationState>(), &TauriHost(app.clone()), &workspace_id, &task_id, &patch)
    })
    .await
}

/// Azione dell'utente su un task (vedi `board::TaskAction`: `retry`, `mark_done`,
/// `stop`, `delete`, `delete_cascade`, `to_top`).
#[tauri::command]
pub async fn task_action(
    app: AppHandle,
    workspace_id: String,
    task_id: String,
    action: board::TaskAction,
) -> Result<BoardView, String> {
    crate::blocking(move || {
        boards::task_action(&app.state::<AutomationState>(), &TauriHost(app.clone()), &workspace_id, &task_id, action)
    })
    .await
}

/// Risponde alla domanda `question_id` di un worker, con un'opzione suggerita o un testo.
/// L'errore e' gia' leggibile; il dettaglio di un terminale che rifiuta va nei log.
#[tauri::command]
pub async fn task_answer(
    app: AppHandle,
    workspace_id: String,
    task_id: String,
    question_id: String,
    text: String,
) -> Result<(), String> {
    let question = QuestionRef { workspace_id, task_id, question_id };
    crate::blocking(move || {
        answer_worker(&app, &question, &text).map_err(|error| {
            if let AnswerError::Terminal(reason) = &error {
                log::warn!("automazione: risposta non scritta nel terminale: {reason}");
            }
            error.message().to_string()
        })
    })
    .await
}

/// Riordina un task `queued`: prima di `before_id`, o in fondo.
#[tauri::command]
pub async fn task_move(
    app: AppHandle,
    workspace_id: String,
    task_id: String,
    before_id: Option<String>,
) -> Result<BoardView, String> {
    crate::blocking(move || {
        boards::task_move(
            &app.state::<AutomationState>(),
            &TauriHost(app.clone()),
            &workspace_id,
            &task_id,
            before_id.as_deref(),
        )
    })
    .await
}

/// Riordina un task `queued` nella coda globale: prima di `before_task_id` di
/// `before_workspace_id` (un task in coda di qualunque workspace), o in fondo
/// se mancano. Ritorna la board di `workspace_id`.
#[tauri::command]
pub async fn queue_move(
    app: AppHandle,
    workspace_id: String,
    task_id: String,
    before_workspace_id: Option<String>,
    before_task_id: Option<String>,
) -> Result<BoardView, String> {
    let before = match (before_workspace_id, before_task_id) {
        (Some(ws), Some(id)) => Some(crate::board::TaskRef { workspace_id: ws, task_id: id }),
        (None, None) => None,
        _ => return Err("before_workspace_id e before_task_id vanno passati insieme".to_string()),
    };
    crate::blocking(move || {
        boards::queue_move(
            &app.state::<AutomationState>(),
            &TauriHost(app.clone()),
            &workspace_id,
            &task_id,
            before.as_ref(),
        )
    })
    .await
}

/// Accetta o scarta una proposta dell'Intake; `task_ids` (solo accettando)
/// limita i task che entrano in coda e `standby` li fa entrare in stand-by.
#[tauri::command]
pub async fn proposal_decide(
    app: AppHandle,
    workspace_id: String,
    proposal_id: String,
    accept: bool,
    task_ids: Option<Vec<String>>,
    standby: Option<bool>,
) -> Result<BoardView, String> {
    crate::blocking(move || {
        boards::proposal_decide_selected(
            &app.state::<AutomationState>(),
            &TauriHost(app.clone()),
            &workspace_id,
            &proposal_id,
            accept,
            crate::board::Acceptance { task_ids: task_ids.as_deref(), standby: standby.unwrap_or(false) },
        )
    })
    .await
}

/// Approva o scarta una proposta di impostazioni dell'agente.
#[tauri::command]
pub async fn settings_proposal_decide(
    app: AppHandle,
    workspace_id: String,
    proposal_id: String,
    accept: bool,
) -> Result<settings::SettingsDecision, String> {
    crate::blocking(move || {
        settings::settings_proposal_decide(
            &app.state::<AutomationState>(),
            &TauriHost(app.clone()),
            &workspace_id,
            &proposal_id,
            accept,
        )
    })
    .await
}

/// Repository del workspace (root se e' un repo, sottocartelle con `.git`):
/// per la scelta del repository dei task. Git/disco fuori dal thread principale.
#[tauri::command]
pub async fn workspace_detect_repos(app: AppHandle, workspace_id: String) -> Result<Vec<String>, String> {
    crate::blocking(move || {
        let host = TauriHost(app);
        let ws = host.workspace(&workspace_id).ok_or_else(|| "workspace non trovato".to_string())?;
        host.list_repos(&ws)
    })
    .await
}

/// Lancia a mano gli E2E di un repository (`None` = la root del workspace):
/// ritorna subito l'esecuzione `running`; l'esito arriva con l'evento `e2e-update`.
#[tauri::command]
pub async fn e2e_run_repo(app: AppHandle, workspace_id: String, repo: Option<String>) -> Result<board::E2eRun, String> {
    crate::blocking(move || {
        e2e::manual::run_repo(&app.state::<AutomationState>(), &TauriHost(app.clone()), &workspace_id, repo.as_deref())
    })
    .await
}

/// Ultimo esito degli E2E lanciati a mano per il repository (solo in memoria).
#[tauri::command]
pub async fn e2e_last_result(
    app: AppHandle,
    workspace_id: String,
    repo: Option<String>,
) -> Result<Option<board::E2eRun>, String> {
    crate::blocking(move || {
        e2e::manual::last_result(
            &app.state::<AutomationState>(),
            &TauriHost(app.clone()),
            &workspace_id,
            repo.as_deref(),
        )
    })
    .await
}

/// Apre il report JUnit dell'ultima esecuzione E2E del task `task_id` o, senza,
/// del repository `repo`, con l'applicazione predefinita del sistema.
#[tauri::command]
pub async fn e2e_open_report(
    app: AppHandle,
    workspace_id: String,
    task_id: Option<String>,
    repo: Option<String>,
) -> Result<(), String> {
    crate::blocking(move || {
        let file = e2e::report::report_file(
            &app.state::<AutomationState>(),
            &TauriHost(app.clone()),
            &workspace_id,
            task_id.as_deref(),
            repo.as_deref(),
        )?;
        crate::workspaces::open_in_explorer(file.as_os_str())
    })
    .await
}
