mod agents;
mod assistant;
pub mod attachments;
pub mod automation;
mod awake;
pub mod board;
mod bots;
mod chat;
mod control;
mod dictation;
mod favicon;
mod files;
mod git;
mod headroom;
pub mod ipc;
mod launch_migration;
mod launch_settings;
mod legacy_cleanup;
mod logging;
pub mod mcp;
mod net;
mod notify_sounds;
mod packages;
mod platform;
mod project;
mod proposal_history;
mod pty;
pub mod schedule;
mod secrets;
mod session;
mod startup;
pub mod store;
mod telegram;
mod toast;
mod transfer;
mod ttl_cache;
pub mod updater;
pub mod user_skills;
mod validate;
mod voice;
mod wav;
mod workspaces;
mod wsl;

use automation::AutomationState;
use pty::PtyState;
use tauri::Manager;
use workspaces::WorkspaceStore;

/// Etichetta della finestra principale (`tauri.conf.json` non ne dichiara altre).
const MAIN_WINDOW: &str = "main";

/// Esegue lavoro bloccante (processi esterni, rete, filesystem) fuori dal
/// main thread. I comandi Tauri sincroni girano sul main thread: un comando
/// lento li' congela l'intera finestra (era il blocco all'avvio causato dal
/// controllo aggiornamenti via curl).
pub(crate) async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("operazione interrotta: {e}"))?
}

/// Il processo che ascolta durante una conversazione a voce (`--voice-engine`).
pub fn run_voice_engine(argument: &str) -> Result<(), String> {
    voice::engine::run(argument)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    startup::begin();
    // Linux: l'app lanciata dal menu non vede il PATH dei file della shell (dove stanno gli agenti).
    #[cfg(target_os = "linux")]
    startup::timed("login PATH imported", platform::import_login_path);
    tauri::Builder::default()
        .plugin(logging::plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(WorkspaceStore::default())
        .manage(PtyState::default())
        .manage(chat::ChatHub::default())
        .manage(workspaces::new_defaults_store())
        .manage(workspaces::ProjectDiscovery::default())
        .manage(git::LinkOperations::default())
        .manage(launch_settings::new_store())
        .manage(notify_sounds::new_store())
        .manage(notify_sounds::completions::new_store())
        .manage(dictation::new_store())
        .manage(dictation::DictationState::default())
        .manage(voice::new_store())
        .manage(voice::VoiceState::default())
        .manage(assistant::new_store())
        .manage(assistant::UiCalls::default())
        .manage(bots::new_store())
        .manage(favicon::FaviconState::default())
        .manage(project::ProjectState::default())
        .manage(project::ProjectTasks::default())
        .manage(AutomationState::default())
        .manage(automation::Observers::default())
        .manage(transfer::TransferState::default())
        .setup(|app| {
            startup::mark("setup started");
            store::install_emitter(app.handle());
            startup::timed("legacy data migrated", || store::legacy::migrate_legacy_data(app));
            startup::timed("removed features cleaned up", || legacy_cleanup::run_at_startup(app));
            // Prima di leggere qualunque file: un import interrotto si annulla.
            startup::timed("interrupted import undone", || transfer::recover_at_startup(app));
            startup::timed("integrations loaded", || agents::load_integrations(app));
            startup::timed("headroom settings loaded", || headroom::load_from_disk(app));
            headroom::start_if_auto();
            startup::timed("workspaces loaded", || workspaces::load_from_disk(app));
            startup::timed("workspace defaults loaded", || workspaces::load_defaults_from_disk(app));
            startup::timed("pending workspaces loaded", || transfer::load_pending_from_disk(app));
            startup::timed("search folders loaded", || workspaces::load_search_folders_from_disk(app));
            startup::timed("launch settings loaded", || launch_settings::load_from_disk(app));
            startup::timed("notify sounds loaded", || notify_sounds::load_from_disk(app));
            startup::timed("completion notices loaded", || notify_sounds::completions::load_from_disk(app));
            startup::timed("dictation settings loaded", || dictation::load_from_disk(app));
            dictation::clean_up_in_background(app.handle());
            startup::timed("voice settings loaded", || voice::load_from_disk(app));
            voice::init(app.handle());
            startup::timed("assistant settings loaded", || assistant::load_from_disk(app));
            startup::timed("bots loaded", || bots::load_from_disk(app));
            startup::timed("default launches reconciled", || launch_migration::reconcile_at_startup(app));
            attachments::app::purge_staging_in_background(app.handle());
            startup::timed("boards loaded", || automation::load_boards(app));
            // Con le board caricate e prima che cambino: gli avvisi partono da qui.
            startup::timed("telegram link prepared", || telegram::init(app));
            startup::timed("assistant prepared", || assistant::init(app, mcp::assistant_tool_specs()));
            startup::timed("automation started", || automation::auto::init(app));
            // `project` non dipende da `automation`: i task collegati agli
            // obiettivi arrivano da questa sorgente.
            project::set_task_source(app.handle(), automation::goal_tasks);
            automation::skills::restore_in_background(automation::TauriHost(app.handle().clone()));
            startup::timed("ipc listener started", || {
                ipc::start_listener(app.handle(), std::sync::Arc::new(automation::IpcBridge(app.handle().clone())))
            });
            Ok(())
        })
        .on_page_load(|webview, payload| {
            startup::page_load(payload.event(), payload.url().as_str());
            // Una pagina ricaricata non sa piu' di una conversazione a voce aperta prima.
            if webview.label() == MAIN_WINDOW && matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                voice::close(webview.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            workspaces::list_workspaces,
            workspaces::add_workspace,
            workspaces::get_workspace_defaults,
            workspaces::set_default_worker_permission,
            workspaces::set_default_delivery,
            workspaces::apply_workspace_defaults,
            workspaces::get_search_folders,
            workspaces::add_search_folder,
            workspaces::remove_search_folder,
            workspaces::scan_search_folder,
            workspaces::rename_workspace,
            workspaces::set_workspace_location,
            workspaces::set_worker_permission,
            workspaces::set_workspace_agent,
            workspaces::set_worker_model,
            workspaces::set_worker_permission_rules,
            workspaces::set_worker_rules,
            workspaces::set_repo_config,
            workspaces::set_delivery,
            workspaces::set_use_schedule,
            workspaces::set_project_enabled,
            workspaces::reorder_workspaces,
            workspaces::move_workspace,
            workspaces::set_workspaces_group,
            workspaces::rename_workspace_group,
            workspaces::dissolve_workspace_group,
            workspaces::set_workspace_archived,
            workspaces::remove_workspace,
            workspaces::add_launch,
            workspaces::update_launch,
            workspaces::remove_launch,
            workspaces::set_default_launch,
            launch_settings::get_launch_settings,
            launch_settings::set_global_default_launch,
            launch_settings::set_show_usage,
            notify_sounds::commands::notify_sounds_get,
            notify_sounds::commands::completion_notifications_set,
            notify_sounds::completions::claim_completion_notices,
            notify_sounds::commands::notify_sound_set,
            notify_sounds::commands::notify_sound_reset,
            notify_sounds::commands::notify_sound_read,
            dictation::commands::dictation_status,
            dictation::commands::dictation_settings_set,
            dictation::commands::dictation_install,
            dictation::commands::dictation_install_cancel,
            dictation::commands::dictation_remove,
            dictation::commands::dictation_transcribe,
            dictation::commands::dictation_transcribe_cancel,
            voice::commands::voice_status,
            voice::commands::voice_settings_set,
            voice::commands::voice_install,
            voice::commands::voice_install_cancel,
            voice::commands::voice_remove,
            voice::commands::voice_start,
            voice::commands::voice_stop,
            voice::commands::voice_audio,
            voice::commands::voice_signal,
            voice::commands::voice_speak,
            bots::get_bot_settings,
            bots::commands::list_agent_bots,
            bots::commands::create_agent_bot,
            bots::commands::update_agent_bot,
            bots::commands::delete_agent_bot,
            bots::commands::restore_agent_bot_preset,
            bots::commands::restore_agent_bot_presets,
            bots::commands::list_bot_skills,
            bots::commands::bot_launches,
            bots::commands::bot_interactive_launch,
            bots::commands::bot_restore_env,
            headroom::commands::headroom_settings_get,
            headroom::commands::headroom_settings_set,
            headroom::commands::headroom_status,
            headroom::commands::headroom_open_dashboard,
            headroom::commands::headroom_stage_env,
            headroom::commands::headroom_start_proxy,
            project::commands::project_get,
            project::commands::project_proposal_decide,
            project::commands::project_backlog_add,
            project::commands::project_backlog_close,
            agents::builtin_launches,
            workspaces::open_workspace_folder,
            files::files_list,
            files::files_read,
            files::files_git_status,
            files::files_open,
            favicon::workspace_favicon,
            favicon::refresh_workspace_favicon,
            git::git_status_summary,
            git::git_identities,
            git::git_log,
            git::git_branches,
            git::git_commit_detail,
            git::git_file_diff,
            git::git_pull_requests,
            // fase 5: consegna dal pannello della sessione
            git::git_commit,
            git::git_push,
            git::git_pr_create,
            git::git_folder_links,
            git::git_link_accounts,
            git::git_link_repositories,
            git::git_link_owners,
            git::git_link_check_address,
            git::git_link_connect,
            git::git_link_cancel,
            wsl::list_wsl_distros,
            wsl::check_wsl_path,
            pty::pty_spawn,
            pty::pty_write,
            pty::pty_resize,
            pty::pty_close,
            chat::chat_open,
            chat::chat_send,
            chat::chat_interrupt,
            chat::chat_reply_permission,
            chat::chat_reply_question,
            chat::chat_question_to_terminal,
            chat::chat_set_view,
            chat::chat_close,
            chat::chat_sessions_publish,
            chat::chat_startup,
            chat::chat_startup_answer,
            chat::chat_stage_launch,
            chat::chat_launch_command,
            // fase 4a: chat
            chat::chat_controls,
            chat::chat_interactive_command,
            chat::chat_set_model,
            chat::chat_set_effort,
            chat::chat_set_mode,
            attachments::commands::attachments_stage_file,
            attachments::commands::attachments_stage_bytes,
            attachments::commands::attachments_discard,
            attachments::commands::attachments_list,
            attachments::commands::attachments_preview,
            attachments::commands::attachments_forget_session,
            ipc::test_agent_notify,
            ipc::ipc_status,
            automation::automation_tab_closed,
            automation::automation_sessions,
            automation::board_get,
            automation::board_set,
            automation::task_create,
            automation::plan_task_create,
            automation::task_update,
            automation::task_action,
            automation::task_answer,
            automation::task_move,
            automation::queue_move,
            automation::proposal_decide,
            automation::settings_proposal_decide,
            automation::workspace_detect_repos,
            automation::e2e_run_repo,
            automation::e2e_last_result,
            automation::e2e_open_report,
            automation::auto::schedule_get,
            automation::auto::schedule_set,
            automation::auto::frontend_ready,
            telegram::telegram_status,
            telegram::telegram_connect,
            telegram::telegram_disconnect,
            telegram::telegram_pairing_start,
            telegram::telegram_pairing_cancel,
            telegram::telegram_pairing_confirm,
            telegram::telegram_alerts_set,
            telegram::telegram_remote_permissions_set,
            telegram::telegram_remote_chat_set,
            telegram::telegram_send_test,
            assistant::assistant_view,
            assistant::assistant_warm,
            assistant::assistant_enable,
            assistant::assistant_ask,
            assistant::assistant_retry,
            assistant::assistant_interrupt,
            assistant::assistant_renew,
            assistant::assistant_announce_proposal,
            assistant::assistant_confirm,
            assistant::assistant_cancel,
            assistant::assistant_ui_reply,
            toast::show_agent_notification,
            toast::show_completion_notification,
            agents::agent_env_status,
            agents::agent_profiles,
            agents::agent_usage_limits,
            agents::agent_session_usage,
            agents::install_agent_plugin,
            agents::integrations_list,
            agents::set_integration_enabled,
            agents::set_default_integration,
            agents::agent_plugins_outdated,
            agents::agent_plugins_update,
            agents::remove_agent_plugin,
            store::warnings::store_warnings,
            session::load_session,
            session::save_session,
            session::save_scrollback,
            session::load_scrollback,
            session::delete_scrollback,
            session::prune_scrollback,
            // backend fasi 3, 5, 6: salvataggio dell'editor, "Apri in" VS Code e terminale, shell del workspace
            files::files_write,
            workspaces::open_with::open_in_editor,
            workspaces::open_with::open_in_terminal,
            workspaces::set_workspace_shell,
            transfer::commands::transfer_export_prepare,
            transfer::commands::transfer_export_save,
            transfer::commands::transfer_import_open,
            transfer::commands::transfer_import_plan,
            transfer::commands::transfer_import_apply,
            transfer::commands::transfer_pending_list,
            transfer::commands::transfer_pending_locate,
            transfer::commands::transfer_pending_clone,
            transfer::commands::transfer_pending_clone_cancel,
            transfer::commands::transfer_pending_remove,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Chi torna alla finestra trova nel terminale i permessi tenuti per chi e' lontano.
            if let tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Focused(focused), .. } = &event {
                if label == MAIN_WINDOW {
                    chat::window_focused(app, *focused);
                }
            }
            // La dashboard di Headroom non tiene viva l'app senza la finestra principale.
            if let tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } = &event {
                if label == MAIN_WINDOW {
                    headroom::commands::close_dashboard(app);
                }
            }
            if let tauri::RunEvent::Exit = event {
                // Salvataggi di board ancora in coda (coalescenza).
                automation::flush_on_exit(app);
                // Nessuna shell resta viva dopo la chiusura della finestra.
                pty::close_all_on_exit(app);
                chat::close_all(app);
                // Il proxy di Headroom avviato dall'app non sopravvive all'uscita.
                headroom::stop_owned();
                // Ne' un download ne' una trascrizione della dettatura.
                dictation::stop_on_exit(app);
                // Ne' chi ascolta durante una conversazione a voce.
                voice::stop_on_exit(app);
                // Ne' la sessione dell'assistente.
                assistant::close(app);
                // Ne' l'ascolto di Telegram.
                telegram::close(app);
            }
        });
}
