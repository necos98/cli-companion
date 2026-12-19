import { invoke, type Channel } from "@tauri-apps/api/core";
import type { NotifyPayload as AgentEvent } from "../bindings/NotifyPayload.ts";
import type { AgentEnvStatus } from "../bindings/AgentEnvStatus.ts";
import type { AgentProfile } from "../bindings/AgentProfile.ts";
import type { TabEvent as AutomationClose } from "../bindings/TabEvent.ts";
import type { SpawnEvent as AutomationSpawn } from "../bindings/SpawnEvent.ts";
import type { AssistantEvent } from "../bindings/AssistantEvent.ts";
import type { AssistantUiReply } from "../bindings/AssistantUiReply.ts";
import type { AssistantUiRequest } from "../bindings/AssistantUiRequest.ts";
import type { AssistantView } from "../bindings/AssistantView.ts";
import type { AutomationTabInfo } from "../bindings/AutomationTabInfo.ts";
import type { AgentBot } from "../bindings/AgentBot.ts";
import type { AgentBotDraft } from "../bindings/AgentBotDraft.ts";
import type { BotLaunch } from "../bindings/BotLaunch.ts";
import type { BotSettings } from "../bindings/BotSettings.ts";
import type { BotSkillOption } from "../bindings/BotSkillOption.ts";
import type { BotTabLaunch } from "../bindings/BotTabLaunch.ts";
import type { BotTabRestore } from "../bindings/BotTabRestore.ts";
import type { AssistantOrigin } from "../bindings/AssistantOrigin.ts";
import type { InstallProgress } from "../bindings/InstallProgress.ts";
import type { VoiceEvent } from "../bindings/VoiceEvent.ts";
import type { VoiceSettings } from "../bindings/VoiceSettings.ts";
import type { VoiceShortcut } from "../bindings/VoiceShortcut.ts";
import type { VoiceSignal } from "../bindings/VoiceSignal.ts";
import type { VoiceStatus } from "../bindings/VoiceStatus.ts";
import type { DictationModel } from "../bindings/DictationModel.ts";
import type { DictationSettings } from "../bindings/DictationSettings.ts";
import type { DictationStatus } from "../bindings/DictationStatus.ts";
import type { FilesContent } from "../bindings/FilesContent.ts";
import type { FilesGitStatus } from "../bindings/FilesGitStatus.ts";
import type { FilesListing } from "../bindings/FilesListing.ts";
import type { FilesOpenAction } from "../bindings/FilesOpenAction.ts";
import type { FilesRoot } from "../bindings/FilesRoot.ts";
import type { FilesWriteOutcome } from "../bindings/FilesWriteOutcome.ts";
import type { GhAccountList } from "../bindings/GhAccountList.ts";
import type { GitAddressCheck } from "../bindings/GitAddressCheck.ts";
import type { GitBranchList } from "../bindings/GitBranchList.ts";
import type { GitCommit } from "../bindings/GitCommit.ts";
import type { GitCommitDetail } from "../bindings/GitCommitDetail.ts";
import type { GitFileDiff } from "../bindings/GitFileDiff.ts";
import type { GitFolder } from "../bindings/GitFolder.ts";
import type { GitFolderLinks } from "../bindings/GitFolderLinks.ts";
import type { GitHubRepositories } from "../bindings/GitHubRepositories.ts";
import type { GitIdentity } from "../bindings/GitIdentity.ts";
import type { GitLinkOutcome } from "../bindings/GitLinkOutcome.ts";
import type { GitLinkRequest } from "../bindings/GitLinkRequest.ts";
import type { GitLogFilter } from "../bindings/GitLogFilter.ts";
import type { GitPullRequestFilter } from "../bindings/GitPullRequestFilter.ts";
import type { GitPullRequestsResult } from "../bindings/GitPullRequestsResult.ts";
import type { GitStatusSummary } from "../bindings/GitStatusSummary.ts";
import type { HeadroomSettings } from "../bindings/HeadroomSettings.ts";
import type { HeadroomStatus } from "../bindings/HeadroomStatus.ts";
import type { OpenSession } from "../bindings/OpenSession.ts";
import type { TelegramAlerts } from "../bindings/TelegramAlerts.ts";
import type { TelegramStatus } from "../bindings/TelegramStatus.ts";
import type { TransferCloneProgress } from "../bindings/TransferCloneProgress.ts";
import type { TransferExportPreview } from "../bindings/TransferExportPreview.ts";
import type { TransferImportPreview } from "../bindings/TransferImportPreview.ts";
import type { TransferImportRequest } from "../bindings/TransferImportRequest.ts";
import type { TransferImportSummary } from "../bindings/TransferImportSummary.ts";
import type { TransferPending } from "../bindings/TransferPending.ts";
import type { TransferPlace } from "../bindings/TransferPlace.ts";
import type { TransferPlannedWorkspace } from "../bindings/TransferPlannedWorkspace.ts";
import type { ChatEvent } from "../bindings/ChatEvent.ts";
// fase 4a: chat
import type { Attachment } from "../bindings/Attachment.ts";
import type { AttachmentPreview } from "../bindings/AttachmentPreview.ts";
import type { ChatControls } from "../bindings/ChatControls.ts";
import type { Effort } from "../bindings/Effort.ts";
import type { ChatFeatures } from "../bindings/ChatFeatures.ts";
import type { ChatItem } from "../bindings/ChatItem.ts";
import type { ChatOrigin } from "../bindings/ChatOrigin.ts";
import type { ChatStartup } from "../bindings/ChatStartup.ts";
import type { ChatUsage } from "../bindings/ChatUsage.ts";
import type { StartupAnswer } from "../bindings/StartupAnswer.ts";
import type { FileDiff } from "../bindings/FileDiff.ts";
import type { NoticeLevel } from "../bindings/NoticeLevel.ts";
import type { PermissionDecision } from "../bindings/PermissionDecision.ts";
import type { PermissionState } from "../bindings/PermissionState.ts";
import type { QuestionField } from "../bindings/QuestionField.ts";
import type { QuestionReply } from "../bindings/QuestionReply.ts";
import type { QuestionRequest } from "../bindings/QuestionRequest.ts";
import type { TextFormat } from "../bindings/TextFormat.ts";
import type { TodoEntry } from "../bindings/TodoEntry.ts";
import type { TodoStatus } from "../bindings/TodoStatus.ts";
import type { ToolStatus } from "../bindings/ToolStatus.ts";
import type { TurnOutcome } from "../bindings/TurnOutcome.ts";
import type { BuiltinLaunch } from "../bindings/BuiltinLaunch.ts";
import type { Delivery } from "../bindings/Delivery.ts";
import type { E2eEvent as E2eUpdateEvent } from "../bindings/E2eEvent.ts";
import type { FolderScan } from "../bindings/FolderScan.ts";
import type { IntegrationEnv } from "../bindings/IntegrationEnv.ts";
import type { IntegrationInfo } from "../bindings/IntegrationInfo.ts";
import type { IntegrationsState } from "../bindings/IntegrationsState.ts";
import type { IpcStatus } from "../bindings/IpcStatus.ts";
import type { LaunchSettings } from "../bindings/LaunchSettings.ts";
import type { NotifySoundKind } from "../bindings/NotifySoundKind.ts";
import type { NotifySounds } from "../bindings/NotifySounds.ts";
import type { CompletionNotifications } from "../bindings/CompletionNotifications.ts";
import type { OutdatedPlugin } from "../bindings/OutdatedPlugin.ts";
import type { PermissionMode } from "../bindings/PermissionMode.ts";
import type { PluginUpdateResult } from "../bindings/PluginUpdateResult.ts";
import type { BacklogKind } from "../bindings/BacklogKind.ts";
import type { ProjectView } from "../bindings/ProjectView.ts";
import type { PtyEvent } from "../bindings/PtyEvent.ts";
import type { RepoConfig } from "../bindings/RepoConfig.ts";
import type { Schedule } from "../bindings/Schedule.ts";
import type { ScheduleState } from "../bindings/ScheduleState.ts";
import type { SearchFolders } from "../bindings/SearchFolders.ts";
import type { SessionUsage } from "../bindings/SessionUsage.ts";
import type { SettingsDecision } from "../bindings/SettingsDecision.ts";
import type { StoreWarning } from "../bindings/StoreWarning.ts";
import type { TargetKind } from "../bindings/TargetKind.ts";
import type { UsageLimitsReply } from "../bindings/UsageLimitsReply.ts";
import type { Workspace } from "../bindings/Workspace.ts";
import type { WorkspaceDefaults } from "../bindings/WorkspaceDefaults.ts";
import type { WorkspaceFavicon } from "../bindings/WorkspaceFavicon.ts";
import type { BoardView, E2eRun, NewTaskSpec, TaskAction, TaskNotifyEvent, TaskPatch } from "./board.ts";
import type { ChosenLocation } from "./workspaceLocation.ts";
import type { CompletionTarget } from "./completionNotifications.ts";

// I tipi dei dati scambiati con il backend sono generati dal Rust (src/bindings):
// qui prendono i nomi usati dall'interfaccia.
export type {
  AgentBot,
  AgentBotDraft,
  AgentEnvStatus,
  AgentEvent,
  AgentProfile,
  AutomationClose,
  AutomationSpawn,
  AutomationTabInfo,
  BotLaunch,
  BotSettings,
  BotSkillOption,
  BotTabLaunch,
  BuiltinLaunch,
  ChatEvent,
  ChatFeatures,
  ChatItem,
  ChatOrigin,
  ChatUsage,
  Delivery,
  FileDiff,
  IntegrationEnv,
  IntegrationInfo,
  IntegrationsState,
  NoticeLevel,
  NotifySoundKind,
  NotifySounds,
  OutdatedPlugin,
  PermissionDecision,
  PermissionState,
  PluginUpdateResult,
  PtyEvent,
  QuestionField,
  QuestionReply,
  QuestionRequest,
  RepoConfig,
  SessionUsage,
  TextFormat,
  TodoEntry,
  TodoStatus,
  ToolStatus,
  TurnOutcome,
  UsageLimitsReply,
  Workspace,
  WorkspaceDefaults,
  WorkspaceFavicon,
};
export type { DeliveryMode } from "../bindings/DeliveryMode.ts";
// fase 4a: chat
export type { Attachment, AttachmentPreview, ChatControls, Effort };
export type { ChatControl } from "../bindings/ChatControl.ts";
export type { E2eConfig } from "../bindings/E2eConfig.ts";
export type { Launch } from "../bindings/Launch.ts";
export type { MergeMethod } from "../bindings/MergeMethod.ts";

/** Argomenti di `add_workspace` (nessun DTO Rust: il comando prende i campi sciolti). */
export interface NewWorkspace {
  name: string;
  kind: TargetKind;
  path: string;
  distro?: string;
  shell?: string;
}

export type ChatLaunchSettings = { model: string | null; effort: string | null };

/** Header con il suono di `notify_sound_set` (`SOUND_KIND_HEADER` in `notify_sounds/commands.rs`). */
const NOTIFY_SOUND_KIND_HEADER = "x-notify-sound-kind";

export const api = {
  listWorkspaces: () => invoke<Workspace[]>("list_workspaces"),

  addWorkspace: (w: NewWorkspace) =>
    invoke<Workspace>("add_workspace", {
      name: w.name,
      kind: w.kind,
      path: w.path,
      distro: w.distro ?? null,
      shell: w.shell && w.shell.trim() !== "" ? w.shell : null,
    }),

  renameWorkspace: (id: string, name: string) => invoke<Workspace>("rename_workspace", { id, name }),

  /** Collega il workspace a un'altra cartella (anche cambiando ambiente); il resto del workspace non cambia. */
  setWorkspaceLocation: (id: string, location: ChosenLocation) =>
    invoke<Workspace>("set_workspace_location", {
      id,
      kind: location.kind,
      path: location.path,
      distro: location.distro ?? null,
    }),

  /** Agente dei worker del workspace (`null` = il predefinito globale). */
  setWorkspaceAgent: (id: string, agent: string | null) => invoke<Workspace>("set_workspace_agent", { id, agent }),
  setWorkerModel: (id: string, agent: string, model: string | null) =>
    invoke<Workspace>("set_worker_model", { id, agent, model }),
  setWorkerPermissionRules: (id: string, agent: string, allow: string[], deny: string[]) =>
    invoke<Workspace>("set_worker_permission_rules", { id, agent, allow, deny }),
  setWorkerPermission: (id: string, mode: PermissionMode) => invoke<Workspace>("set_worker_permission", { id, mode }),

  setWorkerRules: (workspaceId: string, rules: string) => invoke<Workspace>("set_worker_rules", { workspaceId, rules }),

  /** Modalita' di consegna dei task del workspace. */
  setDelivery: (id: string, delivery: Delivery) => invoke<Workspace>("set_delivery", { id, delivery }),

  /** La coda del workspace rispetta (o no) le fasce orarie globali. */
  setUseSchedule: (id: string, value: boolean) => invoke<Workspace>("set_use_schedule", { id, value }),

  /** Accende o spegne il Progetto del workspace; spento, i dati salvati restano. */
  setProjectEnabled: (id: string, value: boolean) => invoke<Workspace>("set_project_enabled", { id, value }),

  /** Imposta (o con null rimuove) la configurazione di un repository del workspace. */
  setRepoConfig: (workspaceId: string, repo: string, config: RepoConfig | null) =>
    invoke<Workspace>("set_repo_config", { workspaceId, repo, config }),

  removeWorkspace: (id: string) => invoke<void>("remove_workspace", { id }),

  /** Nuovo ordine dei workspace visibili; il backend accoda gli altri. Restituisce l'elenco completo. */
  reorderWorkspaces: (ids: string[]) => invoke<Workspace[]>("reorder_workspaces", { ids }),

  /** Sposta un workspace: gruppo (`null` = nessuno) e ordine con un solo salvataggio. Restituisce l'elenco completo. */
  moveWorkspace: (id: string, group: string | null, ids: string[]) =>
    invoke<Workspace[]>("move_workspace", { id, group, ids }),

  /** Mette più workspace in un gruppo (`null` li toglie dal loro). Restituisce l'elenco completo. */
  setWorkspacesGroup: (ids: string[], group: string | null) =>
    invoke<Workspace[]>("set_workspaces_group", { ids, group }),

  /** Rinomina un gruppo; con il nome di un altro gruppo serve `merge`, che li unisce. */
  renameWorkspaceGroup: (from: string, to: string, merge: boolean) =>
    invoke<Workspace[]>("rename_workspace_group", { from, to, merge }),

  /** Scioglie un gruppo: i workspace restano. */
  dissolveWorkspaceGroup: (name: string) => invoke<Workspace[]>("dissolve_workspace_group", { name }),

  setWorkspaceArchived: (workspaceId: string, archived: boolean) =>
    invoke<Workspace>("set_workspace_archived", { workspaceId, archived }),

  /** Favicon salvata del workspace, senza cercarla. */
  workspaceFavicon: (workspaceId: string) => invoke<WorkspaceFavicon | null>("workspace_favicon", { workspaceId }),

  /** Cerca la favicon nel progetto e restituisce quella che vale da ora (`null` = nessuna). */
  refreshWorkspaceFavicon: (workspaceId: string) =>
    invoke<WorkspaceFavicon | null>("refresh_workspace_favicon", { workspaceId }),

  addLaunch: (workspaceId: string, name: string, command: string, isDefault: boolean) =>
    invoke<Workspace>("add_launch", { workspaceId, name, command, isDefault }),

  updateLaunch: (workspaceId: string, launchId: string, name: string, command: string) =>
    invoke<Workspace>("update_launch", { workspaceId, launchId, name, command }),

  setDefaultLaunch: (workspaceId: string, launchId: string | null) =>
    invoke<Workspace>("set_default_launch", { workspaceId, launchId }),

  /** Avvii integrati; `workspaceAgent` è l'agente proprio del workspace (`null` = nessuno). */
  builtinLaunches: () => invoke<BuiltinLaunch[]>("builtin_launches"),
  /** Voci di avvio dei Bot agente per un workspace con quell'agente (`null` = il predefinito). */
  botLaunches: (workspaceAgent: string | null) => invoke<BotLaunch[]>("bot_launches", { workspaceAgent }),
  /** Costruisce l'avvio di un Bot per il tab `tabId` (il backend ne prepara l'ambiente); rifiuta con il motivo. */
  botInteractiveLaunch: (workspaceId: string, botId: string, tabId: string, settings?: ChatLaunchSettings) =>
    invoke<BotTabLaunch>("bot_interactive_launch", { workspaceId, botId, tabId, settings }),
  /** Rimette l'ambiente di un tab Bot ripristinato (senza ricaricare la skill); l'esito porta l'avviso se riparte senza le scelte del Bot. */
  botRestoreEnv: (workspaceId: string, botId: string, agentId: string, tabId: string, settings?: ChatLaunchSettings) =>
    invoke<BotTabRestore>("bot_restore_env", { workspaceId, botId, agentId, tabId, settings }),

  headroomSettingsGet: () => invoke<HeadroomSettings>("headroom_settings_get"),
  headroomSettingsSet: (settings: HeadroomSettings) => invoke<HeadroomSettings>("headroom_settings_set", { settings }),
  headroomStatus: () => invoke<HeadroomStatus>("headroom_status"),
  headroomStartProxy: () => invoke<HeadroomStatus>("headroom_start_proxy"),
  headroomOpenDashboard: () => invoke<void>("headroom_open_dashboard"),
  /** Prepara l'ambiente Headroom di un tab con avvio integrato (anche al ripristino); restituisce l'avviso, se c'è. */
  headroomStageEnv: (workspaceId: string, agentId: string, tabId: string) =>
    invoke<string | null>("headroom_stage_env", { workspaceId, agentId, tabId }),

  getWorkspaceDefaults: () => invoke<WorkspaceDefaults>("get_workspace_defaults"),
  setDefaultWorkerPermission: (mode: PermissionMode) =>
    invoke<WorkspaceDefaults>("set_default_worker_permission", { mode }),
  setDefaultDelivery: (delivery: Delivery) => invoke<WorkspaceDefaults>("set_default_delivery", { delivery }),
  /** Copia i predefiniti in tutti i workspace, archiviati compresi; torna l'elenco aggiornato. */
  applyWorkspaceDefaults: () => invoke<Workspace[]>("apply_workspace_defaults"),

  getSearchFolders: () => invoke<SearchFolders>("get_search_folders"),
  addSearchFolder: (path: string) => invoke<SearchFolders>("add_search_folder", { path }),
  removeSearchFolder: (path: string) => invoke<SearchFolders>("remove_search_folder", { path }),
  /** I progetti non ancora collegati di una cartella di ricerca; se non risponde lo dice `error` dell'esito. */
  scanSearchFolder: (path: string) => invoke<FolderScan>("scan_search_folder", { path }),

  getLaunchSettings: () => invoke<LaunchSettings>("get_launch_settings"),

  setGlobalDefaultLaunch: (launchId: string | null) =>
    invoke<LaunchSettings>("set_global_default_launch", { launchId }),

  removeLaunch: (workspaceId: string, launchId: string) =>
    invoke<Workspace>("remove_launch", { workspaceId, launchId }),

  openWorkspaceFolder: (id: string) => invoke<void>("open_workspace_folder", { id }),

  // Git in sola lettura (backend: src-tauri/src/git). `repo`: cartella del repository ("." = root).
  gitStatusSummary: (workspaceId: string, repo: string = ".") =>
    invoke<GitStatusSummary>("git_status_summary", { workspaceId, repo }),
  // Utente git: una voce per repository (la root o, se non è un repository, quelli rilevati); vuoto = nessuno.
  gitIdentities: (workspaceId: string) => invoke<GitIdentity[]>("git_identities", { workspaceId }),
  gitLog: (workspaceId: string, repo: string, filter: GitLogFilter, skip: number, limit: number) =>
    invoke<GitCommit[]>("git_log", { workspaceId, repo, filter, skip, limit }),
  gitBranches: (workspaceId: string, repo: string = ".") =>
    invoke<GitBranchList>("git_branches", { workspaceId, repo }),
  gitCommitDetail: (workspaceId: string, repo: string, hash: string) =>
    invoke<GitCommitDetail>("git_commit_detail", { workspaceId, repo, hash }),
  // `oldPath`: percorso di origine di un file rinominato (`GitFileChange.old_path`), altrimenti null.
  gitFileDiff: (workspaceId: string, repo: string, hash: string, path: string, oldPath: string | null) =>
    invoke<GitFileDiff>("git_file_diff", { workspaceId, repo, hash, path, oldPath }),
  // Pull request via GitHub CLI; in cache ~60 s, `refresh` forza la rilettura.
  gitPullRequests: (workspaceId: string, repo: string, state: GitPullRequestFilter, refresh: boolean = false) =>
    invoke<GitPullRequestsResult>("git_pull_requests", { workspaceId, repo, state, refresh }),

  // Collegamento a un repository remoto (backend: src-tauri/src/git/link). Le letture prendono una cartella, anche non
  // ancora aggiunta; il collegamento un workspace.
  gitFolderLinks: (folder: GitFolder) => invoke<GitFolderLinks>("git_folder_links", { folder }),
  gitLinkAccounts: (folder: GitFolder) => invoke<GhAccountList>("git_link_accounts", { folder }),
  gitLinkRepositories: (folder: GitFolder, account: string) =>
    invoke<GitHubRepositories>("git_link_repositories", { folder, account }),
  gitLinkOwners: (folder: GitFolder, account: string) => invoke<string[]>("git_link_owners", { folder, account }),
  gitLinkCheckAddress: (folder: GitFolder, address: string) =>
    invoke<GitAddressCheck>("git_link_check_address", { folder, address }),
  gitLinkConnect: (workspaceId: string, repo: string, request: GitLinkRequest) =>
    invoke<GitLinkOutcome>("git_link_connect", { workspaceId, repo, request }),
  gitLinkCancel: (workspaceId: string, repo: string) => invoke<void>("git_link_cancel", { workspaceId, repo }),

  // Esplora risorse di sola lettura (backend: src-tauri/src/files). `relDir`/`relPath`: relativi alla radice, con "/".
  filesList: (workspaceId: string, root: FilesRoot, relDir: string, showIgnored: boolean) =>
    invoke<FilesListing>("files_list", { workspaceId, root, relDir, showIgnored }),
  filesRead: (workspaceId: string, root: FilesRoot, relPath: string) =>
    invoke<FilesContent>("files_read", { workspaceId, root, relPath }),
  filesGitStatus: (workspaceId: string, root: FilesRoot) =>
    invoke<FilesGitStatus>("files_git_status", { workspaceId, root }),
  filesOpen: (workspaceId: string, root: FilesRoot, relPath: string, action: FilesOpenAction) =>
    invoke<void>("files_open", { workspaceId, root, relPath, action }),

  listWslDistros: () => invoke<string[]>("list_wsl_distros"),

  checkWslPath: (distro: string, path: string) => invoke<boolean>("check_wsl_path", { distro, path }),

  // Nota: Tauri v2 converte i nomi degli argomenti in camelCase
  // (workspace_id -> workspaceId): le chiavi qui devono esserlo già.
  ptySpawn: (
    workspaceId: string,
    tabId: string,
    cols: number,
    rows: number,
    onEvent: Channel<PtyEvent>,
    cwd?: string | null,
  ) => invoke<number>("pty_spawn", { workspaceId, tabId, cols, rows, onEvent, cwd: cwd ?? null }),

  ptyWrite: (sessionId: number, data: string) => invoke<void>("pty_write", { sessionId, data }),

  ptyResize: (sessionId: number, cols: number, rows: number) => invoke<void>("pty_resize", { sessionId, cols, rows }),

  ptyClose: (sessionId: number) => invoke<void>("pty_close", { sessionId }),

  /** Apre (o riaggancia) la chat del tab: il primo evento del canale e' sempre uno `Snapshot`. */
  chatOpen: (tabId: string, agentId: string, onEvent: Channel<ChatEvent>) =>
    invoke<ChatFeatures>("chat_open", { tabId, agentId, onEvent }),

  /** Con `attachments` (id dello staging) gli allegati passano nella cartella della sessione del tab. */
  chatSend: (tabId: string, text: string, attachments: readonly string[] = [], waitForReady = false) =>
    invoke<void>("chat_send", { tabId, text, attachments, waitForReady }),

  chatInterrupt: (tabId: string) => invoke<void>("chat_interrupt", { tabId }),

  chatReplyPermission: (tabId: string, permissionId: string, decision: PermissionDecision) =>
    invoke<void>("chat_reply_permission", { tabId, permissionId, decision }),

  /** Il backend ricontrolla la risposta: un rifiuto è già un testo da mostrare. */
  chatReplyQuestion: (tabId: string, questionId: string, reply: QuestionReply) =>
    invoke<void>("chat_reply_question", { tabId, questionId, reply }),

  /** Lascia la domanda al dialogo dell'agente nel terminale. */
  chatQuestionToTerminal: (tabId: string, questionId: string) =>
    invoke<void>("chat_question_to_terminal", { tabId, questionId }),

  /**
   * Annuncia che il terminale `tabId` si aprirà con l'avvio di `agentId`: alla sua apertura l'agente può prepararsi
   * (es. un server locale da cui la chat legge la sessione). Va chiamata prima dell'apertura del terminale.
   */
  chatStageLaunch: (agentId: string, tabId: string) => invoke<void>("chat_stage_launch", { agentId, tabId }),

  /** La riga di avvio da scrivere nel terminale `tabId`, riscritta dall'agente per la chat (invariata se non serve). */
  chatLaunchCommand: (tabId: string, command: string) => invoke<string>("chat_launch_command", { tabId, command }),

  /** Il tab mostra la chat o il terminale: col terminale i permessi in attesa tornano al dialogo dell'agente. */
  chatSetView: (tabId: string, visible: boolean) => invoke<void>("chat_set_view", { tabId, visible }),

  /** Idempotente. */
  chatClose: (tabId: string) => invoke<void>("chat_close", { tabId }),
  /** Le sessioni aperte con la chat, per chi le guida da fuori (Telegram). */
  chatSessionsPublish: (sessions: OpenSession[]) => invoke<void>("chat_sessions_publish", { sessions }),
  /** A che punto e' l'avvio dell'agente, dalle righe del suo terminale (restano nel backend locale). */
  chatStartup: (tabId: string, agentId: string, screen: string[]) =>
    invoke<ChatStartup>("chat_startup", { tabId, agentId, screen }),
  /** Un passo della risposta `choice` al dialogo di avvio sullo schermo. */
  chatStartupAnswer: (tabId: string, agentId: string, choice: string, screen: string[]) =>
    invoke<StartupAnswer>("chat_startup_answer", { tabId, agentId, choice, screen }),

  // fase 4a: chat
  /**
   * Modello, ragionamento e modalita' del composer: cosa offre l'agente (letto dall'agente
   * nell'ambiente di `tabId`, in memoria per un'ora) e cosa cambia a sessione aperta.
   */
  chatControls: (agentId: string, tabId?: string, workspaceId?: string | null) =>
    invoke<ChatControls>("chat_controls", { agentId, tabId, workspaceId }),
  chatInteractiveCommand: (agentId: string, settings: ChatLaunchSettings, tabId: string) =>
    invoke<{ command: string; restore_command: string }>("chat_interactive_command", { agentId, settings, tabId }),

  chatSetModel: (tabId: string, model: string) => invoke<void>("chat_set_model", { tabId, model }),

  /** Uno dei livelli dell'agente: il backend rifiuta quelli che non sa applicare a sessione aperta. */
  chatSetEffort: (tabId: string, effort: string) => invoke<void>("chat_set_effort", { tabId, effort }),

  chatSetMode: (tabId: string, mode: PermissionMode) => invoke<void>("chat_set_mode", { tabId, mode }),

  /** Copia nello staging un file scelto con il dialog del sistema. */
  attachmentsStageFile: (path: string) => invoke<Attachment>("attachments_stage_file", { path }),

  /** Mette nello staging i byte (base64) di un file incollato o trascinato. */
  attachmentsStageBytes: (name: string, dataBase64: string) =>
    invoke<Attachment>("attachments_stage_bytes", { name, dataBase64 }),

  /** Toglie dallo staging gli allegati rimossi dal composer. */
  attachmentsDiscard: (ids: readonly string[]) => invoke<void>("attachments_discard", { ids }),

  attachmentsList: (session: string) => invoke<Attachment[]>("attachments_list", { session }),

  /** Anteprima di un'immagine: nello staging (`session` null) o gia' inviata nella sessione. */
  attachmentsPreview: (session: string | null, id: string) =>
    invoke<AttachmentPreview>("attachments_preview", { session, id }),

  /** Toglie gli allegati della sessione (tab chiuso dall'utente). */
  attachmentsForgetSession: (session: string) => invoke<void>("attachments_forget_session", { session }),

  testAgentNotify: () => invoke<string>("test_agent_notify"),

  ipcStatus: () => invoke<IpcStatus>("ipc_status"),

  /** Toast cliccabile (solo Windows): al click focus + `notification-activated`. */
  showAgentNotification: (tabId: string, title: string, body: string) =>
    invoke<void>("show_agent_notification", { tabId, title, body }),
  showCompletionNotification: (target: CompletionTarget, title: string, body: string) =>
    invoke<void>("show_completion_notification", { target, title, body }),

  setShowUsage: (enabled: boolean) => invoke<LaunchSettings>("set_show_usage", { enabled }),

  /** Suoni di notifica personalizzati utilizzabili (file presente e valido). */
  notifySoundsGet: () => invoke<NotifySounds>("notify_sounds_get"),
  setCompletionNotifications: (settings: CompletionNotifications) =>
    invoke<CompletionNotifications>("completion_notifications_set", { settings }),
  claimCompletionNotices: (keys: string[]) => invoke<string[]>("claim_completion_notices", { keys }),

  /** Salva un suono personalizzato: WAV PCM di al massimo 8 secondi (il backend lo ricontrolla). */
  notifySoundSet: (kind: NotifySoundKind, wav: Uint8Array) =>
    invoke<NotifySounds>("notify_sound_set", wav, { headers: { [NOTIFY_SOUND_KIND_HEADER]: kind } }),

  /** Torna al suono predefinito e cancella il file personalizzato. */
  notifySoundReset: (kind: NotifySoundKind) => invoke<NotifySounds>("notify_sound_reset", { kind }),

  /** I byte del WAV personalizzato di un suono. */
  notifySoundRead: (kind: NotifySoundKind) => invoke<ArrayBuffer>("notify_sound_read", { kind }),

  /** Dettatura vocale: se funziona qui, cosa è installato, impostazioni e spazio occupato. */
  dictationStatus: () => invoke<DictationStatus>("dictation_status"),
  dictationSettingsSet: (settings: DictationSettings) =>
    invoke<DictationStatus>("dictation_settings_set", { settings }),
  /** Scarica e installa il modello e, se manca, il motore; `null` se annullata. Solo con il consenso dell'utente. */
  dictationInstall: (model: DictationModel, onProgress: Channel<InstallProgress>) =>
    invoke<DictationStatus | null>("dictation_install", { model, onProgress }),
  dictationInstallCancel: () => invoke<void>("dictation_install_cancel"),
  dictationRemove: (model: DictationModel) => invoke<DictationStatus>("dictation_remove", { model }),
  /** Trascrive sul PC una registrazione (WAV a 16 kHz mono); testo vuoto se non ci sono parole. */
  dictationTranscribe: (wav: Uint8Array) => invoke<string>("dictation_transcribe", wav),
  dictationTranscribeCancel: () => invoke<void>("dictation_transcribe_cancel"),
  /** Conversazione a voce con l'assistente: l'audio resta su questo PC. */
  voiceStatus: () => invoke<VoiceStatus>("voice_status"),
  voiceSettingsSet: (settings: VoiceSettings) => invoke<VoiceStatus>("voice_settings_set", { settings }),
  /** Scarica i componenti che mancano; `null` se l'utente ha annullato. */
  voiceInstall: (onProgress: Channel<InstallProgress>) => invoke<VoiceStatus | null>("voice_install", { onProgress }),
  voiceInstallCancel: () => invoke<void>("voice_install_cancel"),
  voiceRemove: () => invoke<VoiceStatus>("voice_remove"),
  /** Accende il motore di ascolto: ciò che sente arriva sul canale, a cominciare da `ready`. */
  voiceStart: (onEvent: Channel<VoiceEvent>) => invoke<void>("voice_start", { onEvent }),
  voiceStop: () => invoke<void>("voice_stop"),
  /** Campioni a 16 bit, 16 kHz, un canale. */
  voiceAudio: (pcm: Uint8Array) => invoke<void>("voice_audio", pcm),
  voiceSignal: (signal: VoiceSignal) => invoke<void>("voice_signal", { signal }),
  /** La frase letta dalla voce scelta, come WAV. */
  voiceSpeak: (text: string) => invoke<ArrayBuffer>("voice_speak", { text }),

  /** Configurazione da portare su un altro PC. I file li scelgono le finestre aperte dal backend; `null` = annullato. */
  transferExportPrepare: () => invoke<TransferExportPreview>("transfer_export_prepare"),
  transferExportSave: (id: string) => invoke<string | null>("transfer_export_save", { id }),
  transferImportOpen: () => invoke<TransferImportPreview | null>("transfer_import_open"),
  /** L'esito di ogni workspace con le scelte fatte finora; non cambia nulla. */
  transferImportPlan: (id: string, request: TransferImportRequest) =>
    invoke<TransferPlannedWorkspace[]>("transfer_import_plan", { id, request }),
  transferImportApply: (id: string, request: TransferImportRequest) =>
    invoke<TransferImportSummary>("transfer_import_apply", { id, request }),
  transferPendingList: () => invoke<TransferPending[]>("transfer_pending_list"),
  /** `false`: la cartella scelta è vuota e sarà la destinazione del clone. */
  transferPendingLocate: (id: string, { kind, path, distro }: TransferPlace) =>
    invoke<boolean>("transfer_pending_locate", { id, kind, path, distro }),
  transferPendingClone: (id: string, onProgress: Channel<TransferCloneProgress>) =>
    invoke<void>("transfer_pending_clone", { id, onProgress }),
  transferPendingCloneCancel: (id: string) => invoke<void>("transfer_pending_clone_cancel", { id }),
  transferPendingRemove: (id: string) => invoke<void>("transfer_pending_remove", { id }),

  /** L'assistente: i cambiamenti arrivano con `assistant-event`. */
  assistantView: () => invoke<AssistantView>("assistant_view"),
  /** Prepara la sessione prima della domanda. */
  assistantWarm: () => invoke<void>("assistant_warm"),
  /** Il consenso dell'utente; spegnendolo sessione e conversazione si cancellano. */
  assistantEnable: (enabled: boolean) => invoke<void>("assistant_enable", { enabled }),
  assistantAsk: (text: string, origin: AssistantOrigin) => invoke<void>("assistant_ask", { text, origin }),
  /** Rifà la domanda rimasta senza risposta per un problema. */
  assistantRetry: () => invoke<void>("assistant_retry"),
  assistantInterrupt: () => invoke<void>("assistant_interrupt"),
  /** "Nuova conversazione". */
  assistantRenew: () => invoke<void>("assistant_renew"),
  /** Apre la richiesta di accettare una proposta, se è ancora da decidere; restituisce la conversazione com'è ora. */
  assistantAnnounceProposal: (workspaceId: string, id: string) =>
    invoke<AssistantView>("assistant_announce_proposal", { workspaceId, id }),
  /** L'utente conferma la richiesta: è l'unica strada per eseguirla. */
  assistantConfirm: (id: string) => invoke<void>("assistant_confirm", { id }),
  assistantCancel: (id: string) => invoke<void>("assistant_cancel", { id }),
  /** L'esito di una richiesta `assistant-ui-request`. */
  assistantUiReply: (id: string, reply: AssistantUiReply) => invoke<void>("assistant_ui_reply", { id, reply }),

  /** Collegamento con Telegram: ogni comando restituisce lo stato aggiornato, mai il token. */
  telegramStatus: () => invoke<TelegramStatus>("telegram_status"),
  /** Prova il token, lo salva nel portachiavi e accende il collegamento. */
  telegramConnect: (token: string) => invoke<TelegramStatus>("telegram_connect", { token }),
  telegramDisconnect: () => invoke<TelegramStatus>("telegram_disconnect"),
  telegramPairingStart: () => invoke<TelegramStatus>("telegram_pairing_start"),
  telegramPairingCancel: () => invoke<TelegramStatus>("telegram_pairing_cancel"),
  telegramPairingConfirm: (userId: number) => invoke<TelegramStatus>("telegram_pairing_confirm", { userId }),
  telegramAlertsSet: (alerts: TelegramAlerts) => invoke<TelegramStatus>("telegram_alerts_set", { alerts }),
  /** Decisioni sui permessi degli agenti anche da Telegram. */
  telegramRemotePermissionsSet: (enabled: boolean) =>
    invoke<TelegramStatus>("telegram_remote_permissions_set", { enabled }),
  /** Chat con le sessioni aperte anche da Telegram. */
  telegramRemoteChatSet: (enabled: boolean) => invoke<TelegramStatus>("telegram_remote_chat_set", { enabled }),
  telegramSendTest: () => invoke<TelegramStatus>("telegram_send_test"),

  getBotSettings: () => invoke<BotSettings>("get_bot_settings"),

  // Bot-agente (backend: src-tauri/src/bots/commands.rs): globali, salvati in bots.json.
  // Le modifiche restituiscono le impostazioni dei bot salvate.
  listAgentBots: () => invoke<AgentBot[]>("list_agent_bots"),

  createAgentBot: (draft: AgentBotDraft) => invoke<BotSettings>("create_agent_bot", { draft }),

  updateAgentBot: (id: string, draft: AgentBotDraft) => invoke<BotSettings>("update_agent_bot", { id, draft }),

  /** Rifiutato per il Bot `general`. */
  deleteAgentBot: (id: string) => invoke<BotSettings>("delete_agent_bot", { id }),

  /** Compito, modello, effort e skill tornano quelli del predefinito; il nome resta. */
  restoreAgentBotPreset: (id: string) => invoke<BotSettings>("restore_agent_bot_preset", { id }),

  /** Ricrea i Bot predefiniti che mancano. */
  restoreAgentBotPresets: () => invoke<BotSettings>("restore_agent_bot_presets"),

  /** Skill selezionabili per un Bot: del plugin, poi dell'utente. */
  listBotSkills: () => invoke<BotSkillOption[]>("list_bot_skills"),

  // Progetto del workspace (backend: src-tauri/src/project/commands.rs). Si legge anche spento;
  // ogni modifica emette `project-update`.
  projectGet: (workspaceId: string) => invoke<ProjectView>("project_get", { workspaceId }),

  /** Approva o scarta una proposta; approvando le operazioni si rivalidano sullo stato attuale. */
  projectProposalDecide: (workspaceId: string, proposalId: string, accept: boolean) =>
    invoke<ProjectView>("project_proposal_decide", { workspaceId, proposalId, accept }),

  /** Nuovo elemento del backlog, in inbox. */
  projectBacklogAdd: (workspaceId: string, kind: BacklogKind, title: string, body: string) =>
    invoke<ProjectView>("project_backlog_add", { workspaceId, kind, title, body }),

  projectBacklogClose: (workspaceId: string, itemId: string) =>
    invoke<ProjectView>("project_backlog_close", { workspaceId, itemId }),

  agentUsageLimits: (agentId: string, env: string) => invoke<UsageLimitsReply>("agent_usage_limits", { agentId, env }),

  agentSessionUsage: (agentId: string, env: string, transcriptPath: string) =>
    invoke<SessionUsage | null>("agent_session_usage", { agentId, env, transcriptPath }),

  agentProfiles: () => invoke<AgentProfile[]>("agent_profiles"),

  agentEnvStatus: () => invoke<AgentEnvStatus[]>("agent_env_status"),

  installAgentPlugin: (agentId: string, envKey: string) => invoke<string>("install_agent_plugin", { agentId, envKey }),

  agentPluginsOutdated: () => invoke<OutdatedPlugin[]>("agent_plugins_outdated"),

  agentPluginsUpdate: () => invoke<PluginUpdateResult[]>("agent_plugins_update"),

  removeAgentPlugin: (agentId: string, envKey: string) => invoke<string>("remove_agent_plugin", { agentId, envKey }),

  /** Tutte le integrazioni con stato e prontezza per target (backend: agents/integrations_commands.rs). */
  integrationsList: () => invoke<IntegrationInfo[]>("integrations_list"),

  setIntegrationEnabled: (id: string, enabled: boolean) =>
    invoke<IntegrationsState>("set_integration_enabled", { id, enabled }),

  setDefaultIntegration: (id: string) => invoke<IntegrationsState>("set_default_integration", { id }),

  // Sessioni automatiche (backend: src-tauri/src/automation/).
  /** Un tab automatico e' stato chiuso (utente, app o shell uscita). */
  automationTabClosed: (tabId: string) => invoke<void>("automation_tab_closed", { tabId }),

  automationSessions: () => invoke<AutomationTabInfo[]>("automation_sessions"),

  /** Listener registrati e sessione ripristinata: il timer dell'automazione puo' partire (idempotente). */
  frontendReady: () => invoke<void>("frontend_ready"),

  // Coda dei task (backend: src-tauri, contratto in docs/BOARD.MD).
  boardGet: (workspaceId: string) => invoke<BoardView>("board_get", { workspaceId }),

  /** Avvia a mano gli E2E di un repository ("." = root); ritorna l'esecuzione in corso. */
  e2eRunRepo: (workspaceId: string, repo: string) => invoke<E2eRun>("e2e_run_repo", { workspaceId, repo }),

  /** Ultimo esito manuale degli E2E di un repository, se c'è. */
  e2eLastResult: (workspaceId: string, repo: string) => invoke<E2eRun | null>("e2e_last_result", { workspaceId, repo }),

  /** Apre il report JUnit dell'ultima esecuzione E2E del task, o senza `taskId` di quella manuale del repository. */
  e2eOpenReport: (workspaceId: string, taskId?: string, repo?: string) =>
    invoke<void>("e2e_open_report", { workspaceId, taskId, repo }),

  /** Repository del workspace: "." se la root è un repo, più le sottocartelle con un .git. */
  workspaceDetectRepos: (workspaceId: string) => invoke<string[]>("workspace_detect_repos", { workspaceId }),

  boardSet: (workspaceId: string, settings: { maxParallel?: number; paused?: boolean }) =>
    invoke<BoardView>("board_set", {
      workspaceId,
      maxParallel: settings.maxParallel ?? null,
      paused: settings.paused ?? null,
    }),

  /** Task manuale (senza proposta); l'id lo genera il backend dal titolo. */
  taskCreate: (workspaceId: string, spec: NewTaskSpec) => invoke<BoardView>("task_create", { workspaceId, spec }),

  /**
   * Task di pianificazione creato a mano: entra in coda (`PlanRequest`). Legge titolo, richiesta (`task`) e, se
   * presenti, `model`, `repo` e `bot`; dipendenze e E2E non servono a un piano.
   */
  planTaskCreate: (workspaceId: string, spec: Pick<NewTaskSpec, "title" | "task" | "model" | "repo" | "bot">) =>
    invoke<BoardView>("plan_task_create", { workspaceId, spec }),

  /** Solo i task Da fare / Falliti; `repo` e `model` a null tornano al valore predefinito. */
  taskUpdate: (workspaceId: string, taskId: string, patch: TaskPatch) =>
    invoke<BoardView>("task_update", { workspaceId, taskId, patch }),

  taskAction: (workspaceId: string, taskId: string, action: TaskAction) =>
    invoke<BoardView>("task_action", { workspaceId, taskId, action }),

  /** Risponde alla domanda di un worker; la board aggiornata arriva con il suo evento. */
  taskAnswer: (workspaceId: string, taskId: string, questionId: string, text: string) =>
    invoke<void>("task_answer", { workspaceId, taskId, questionId, text }),

  /**
   * Riordina un task Da fare nella coda globale: prima di `before` (un task in coda di qualunque workspace),
   * o in fondo se assente. Ritorna la board di `workspaceId`.
   */
  queueMove: (workspaceId: string, taskId: string, before: { workspaceId: string; taskId: string } | null) =>
    invoke<BoardView>("queue_move", {
      workspaceId,
      taskId,
      beforeWorkspaceId: before?.workspaceId ?? null,
      beforeTaskId: before?.taskId ?? null,
    }),

  /** Riordina un task Da fare: prima di `beforeId`, o in fondo se assente. */
  taskMove: (workspaceId: string, taskId: string, beforeId?: string | null) =>
    invoke<BoardView>("task_move", { workspaceId, taskId, beforeId: beforeId ?? null }),

  /**
   * Accetta o scarta una proposta di Task Intake. `taskIds` (solo accettando)
   * porta in coda soltanto quei task; assente = tutti. Con `standby`
   * ("Accetta in stand-by") i task entrano in stand-by e partono solo al rilascio.
   */
  proposalDecide: (workspaceId: string, proposalId: string, accept: boolean, taskIds?: string[], standby = false) =>
    invoke<BoardView>("proposal_decide", { workspaceId, proposalId, accept, taskIds: taskIds ?? null, standby }),

  /** Applica o scarta una proposta di modifica alle impostazioni. */
  settingsProposalDecide: (workspaceId: string, proposalId: string, accept: boolean) =>
    invoke<SettingsDecision>("settings_proposal_decide", { workspaceId, proposalId, accept }),

  // Avvisi di persistenza (backend: src-tauri/src/store/warnings.rs); evento "store-warning".
  storeWarnings: () => invoke<StoreWarning[]>("store_warnings"),

  // Fasce orarie globali (gate dello scheduler) e modalità della coda (docs/BOARD.MD).
  scheduleGet: () => invoke<ScheduleState>("schedule_get"),

  scheduleSet: (schedule: Schedule) => invoke<ScheduleState>("schedule_set", { schedule }),

  // Persistenza della sessione (backend: src-tauri/src/session.rs).
  loadSession: () => invoke<string | null>("load_session"),

  saveSession: (data: string) => invoke<void>("save_session", { data }),

  saveScrollback: (tabId: string, data: string) => invoke<void>("save_scrollback", { tabId, data }),

  loadScrollback: (tabId: string) => invoke<string | null>("load_scrollback", { tabId }),

  deleteScrollback: (tabId: string) => invoke<void>("delete_scrollback", { tabId }),

  pruneScrollback: (keep: string[]) => invoke<void>("prune_scrollback", { keep }),

  // backend fasi 3, 5, 6
  // Salvataggio dell'editor (tab File): `expectedHash` e' `FilesContent.hash` letto all'apertura (null per un file
  // nuovo, con `create`). Un file cambiato nel frattempo risponde `{ result: "conflict", current }`, non un errore.
  filesWrite: (
    workspaceId: string,
    root: FilesRoot,
    relPath: string,
    text: string,
    expectedHash: string | null,
    create: boolean = false,
  ) => invoke<FilesWriteOutcome>("files_write", { workspaceId, root, relPath, text, expectedHash, create }),
  // "Apri in": VS Code sulla cartella del workspace (con `path`, relativo con "/", anche sul file) e il terminale.
  openInEditor: (workspaceId: string, path: string | null = null) =>
    invoke<void>("open_in_editor", { workspaceId, path }),
  openInTerminal: (workspaceId: string) => invoke<void>("open_in_terminal", { workspaceId }),
  // Consegna dal pannello della sessione (backend: src-tauri/src/git/publish.rs), sulla radice dell'editor.
  // `paths`: relativi alla radice, con "/". Risposte: hash corto del commit, nome del branch, indirizzo della pull request.
  gitCommit: (workspaceId: string, root: FilesRoot, paths: string[], message: string) =>
    invoke<string>("git_commit", { workspaceId, root, paths, message }),
  gitPush: (workspaceId: string, root: FilesRoot) => invoke<string>("git_push", { workspaceId, root }),
  gitPrCreate: (workspaceId: string, root: FilesRoot, title: string, body: string) =>
    invoke<string>("git_pr_create", { workspaceId, root, title, body }),
  // Shell del workspace dopo la creazione (null o vuota = predefinita); vale per i terminali aperti da ora.
  setWorkspaceShell: (id: string, shell: string | null) => invoke<Workspace>("set_workspace_shell", { id, shell }),
};

/** Eventi emessi dal backend con il tipo del loro payload (usati da `useTauriEvent`). */
export interface TauriEvents {
  "notification-activated": AutomationClose;
  "completion-notification-activated": CompletionTarget;
  "automation-spawn": AutomationSpawn;
  "automation-close": AutomationClose;
  /** L'utente ha risposto all'agente del tab da fuori (Telegram). */
  "user-replied": AutomationClose;
  "automation-update": AutomationTabInfo;
  "schedule-state": ScheduleState;
  "board-update": BoardView;
  "e2e-update": E2eUpdateEvent;
  "task-notify": TaskNotifyEvent;
  "agent-event": AgentEvent;
  "assistant-event": AssistantEvent;
  /** L'assistente chiede qualcosa che sa fare solo l'interfaccia. */
  "assistant-ui-request": AssistantUiRequest;
  /** La scorciatoia globale della conversazione a voce, premuta o rilasciata. */
  "voice-shortcut": VoiceShortcut;
  "integrations-changed": IntegrationsState;
  "store-warning": StoreWarning;
  "project-update": ProjectView;
  "telegram-status": TelegramStatus;
}
