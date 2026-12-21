# cli-companion — Design

A desktop app (Windows) for managing local and WSL2 work folders ("workspaces"), opening integrated
tabbed terminals inside them, and running coding agents on a task queue.

Related documents: [BOARD.MD](BOARD.MD) (the Tasks Manager contract: board, delivery, MCP tools,
E2E), [RELEASE.MD](RELEASE.MD), [UPDATER.MD](UPDATER.MD), the guide
[wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md), and, for those developing
on the project, [CONTRIBUTING.md](../CONTRIBUTING.md).

## Stack

- **Tauri v2** + **Rust** (backend), **React 18 + TypeScript + Vite** (frontend)
- UI: **shadcn/ui** (components in `src/components/ui/`, new-york style) + **Tailwind CSS v4** (dark
  theme in `src/index.css`, alias `@/` -> `src/`). Historical note: the first version used
  gluestack-ui v1 + react-native-web, removed because incompatible with the Vite 8 dev server (raw
  non-pre-bundled .jsx/.tsx sources -> white screen). The `no-restricted-imports` ESLint rule
  (`eslint.config.js`) forbids it.
- Terminals: **xterm.js** (`@xterm/xterm` + `@xterm/addon-fit`) in the frontend, **portable-pty**
  (ConPTY on Windows) in the backend. The ConPTY is the one shipped with the app (`conpty.dll` +
  `OpenConsole.exe` next to the executable, see `src-tauri/windows/conpty/README.md`), not the system
  one: on Windows 10 the latter redraws the coding agents' full-screen interfaces badly.
- Persistence: **JSON** in the Tauri app-data dir. All structured files (`workspaces.json`,
  `workspace_defaults.json`, `search_folders.json`, `launch_settings.json`, `notify_sounds.json`, `dictation.json`, `voice.json`, `telegram.json`, `telegram-actions.json`, `assistant.json`, `bots.json`, `schedule.json`, `boards/<workspace_id>.json`) go through
  `store/` (envelope `{schema_version, data}`, migrations, dated backups, warnings). Exceptions:
  `session.json` and `scrollback/<tab_id>.txt` (frontend blobs, `session.rs`) and the archive of
  concluded tasks (`boards/archive/<workspace_id>.jsonl`, one line per task), written with
  `write_atomic` / appended to the file.
- Log: **tauri-plugin-log** (files in the app's log folder, see `store/` below)
- Task board: **React Flow** (`@xyflow/react`) + **dagre** (`@dagrejs/dagre`) for the graph layout
- Rust ↔ TypeScript contract: **ts-rs** (see "Generated TypeScript types")

## Architecture

```text
+----------------------+  invoke (commands)    +---------------------------+
|  React (WebView)     | -------------------> |  Rust (Tauri)             |
|  - stores (state)    | <-- Channel<PtyEvent>|  - workspaces/  board/    |
|  - app/ (actions)    |     one per session  |  - automation/  agents/   |
|  - hooks/ components |     pty              |  - pty/  ipc/  store/     |
|  - xterm.js          | <-- events (emit) ---|  - platform/  validate    |
+----------------------+                      +-------------+-------------+
                                                            |
                                          +-----------------+-----------------+
                                          |                                   |
                                  ConPTY: powershell/cmd              wsl.exe -d <distro>
                                  cwd = folder                       --cd <linux-path>
```

Frontend and backend communicate only via Tauri commands (`invoke`) for actions, one `Channel` for
each terminal's output stream, and Tauri events (`emit`/`listen`) for the rest (`board-update`,
`agent-event`, `automation-*`, `store-warning`, …; the typed list is `TauriEvents` in
`src/lib/tauri.ts`). The same executable also acts as the coding-agent hook client
(`cli-companion --notify`), as the chat bridge process (`cli-companion --chat-bridge`), and as the
MCP server (`cli-companion --mcp`): see `ipc/` and `mcp`.

### Generated TypeScript types (ts-rs)

The DTO types that cross `invoke`/`emit` are generated from Rust with the `ts-rs` crate and
committed in `src/bindings/` (one file per type, flat folder). They're never modified by hand.

- Regenerate: `npm run bindings` (`scripts/generate-bindings.mjs`): empties `src/bindings/` and runs
  `cargo test export_bindings`; ts-rs writes a file per exported type. The folder and the 64-bit
  integer type (`number`) are in `src-tauri/.cargo/config.toml`.
- Adding a DTO: `use ts_rs::TS;` and on the type `#[derive(TS)]` + `#[ts(export)]` (next to
  `Serialize`/`Deserialize`, with the same `serde` attributes), then `npm run bindings` and commit
  the generated files.
- CI (the "TypeScript bindings up to date" step) regenerates and fails if `git diff src/bindings`
  is non-empty: the Rust DTO and its bindings must be in the same commit.
- The generated files are excluded from Prettier (`.prettierignore`) and ESLint, and have `eol=lf`
  (`.gitattributes`).
- `src/lib` modules import the bindings **only** with `import type`: the import disappears at
  compile time and the modules stay importable from `node --test` without a bundler (verified by
  `tests/bindings.test.mjs`, together with the ban on hand-written copies of a DTO).
- `src/lib/tauri.ts` re-exports the bindings with the names used by the UI and holds the `api`
  object, a typed wrapper per command (`invoke<T>("command_name", { camelCaseKeys })`).
  `tests/tauri-args.test.mjs` compares the arguments of every command registered in `lib.rs` with
  the keys sent by `api`.

## Backend module map (`src-tauri/src/`)

The crate is a library (`cli_companion_lib`, `lib.rs`) plus a thin binary (`main.rs`) that, before
starting the GUI, dispatches the command-line branches: `--help`, `--version`, `--notify <event>
[agent]` (the hook client, `ipc::run_notify`), `--chat-bridge <agent>` (the chat bridge process,
`ipc::run_chat_relay`), `--mcp` (the stdio MCP server, `mcp::run_stdio`), `--voice-engine` (the process
that listens during a voice conversation, `voice::engine::run`), and `--check-update` (`updater`). Each branch exits without opening windows.

### Layers and dependencies

```text
 7  lib.rs · main.rs      composition: plugins, managed state, `setup`, commands, CLI branches
 6  telegram  assistant  voice  transfer   personal Telegram bot / the assistant / talking to it / export and import
 5  control               what can be done on the app from outside its pages: queues and open sessions
 4  automation   mcp      worker orchestration (registry, scheduler, git, E2E) / MCP shim to the app
 3  pty          ipc      channels with terminals and agents
 2  board  workspaces  project   domain: task queue (pure) / work folders / Project roadmap
 1  agents                coding-agent integrations: contracts + registry + `claude_code/`
 0  platform  validate  store  secrets  wsl  net  ttl_cache  schedule  logging  ...   foundations
```

The numbers don't describe every `use`, but the order in which it's worth thinking about the
modules: an upward arrow is the exception and must be justified. The real dependencies (imports
`crate::…` of production code, tests excluded) are:

| Module | Depends on | Does not depend on |
|---|---|---|
| `platform`, `validate`, `store`, `secrets` | no other app module (`store` only on Tauri for `AppHandle` and on events; `secrets` only on the `keyring` crate) | everything else |
| `agents` | `platform`, `validate`, `wsl`, `net`, `ttl_cache`, `chat` (only the model types exchanged by the `ChatBridge` contract) (+ `launch_settings` in the Tauri commands only) | `workspaces`, `board`, `automation`, `ipc` |
| `workspaces` | `agents` (contract types), `validate`, `platform`, `store`, `wsl` (+ `automation` in the commands only, to realign the scheduler) | `board`, `ipc`, `pty` |
| `board` | `workspaces` (`Delivery`, `Workspace`, `SettingsPatch`), `agents` (the default agent), `validate`, `store` | `automation`, `ipc`, `pty`, `mcp`, `tauri` |
| `chat` | `agents` (the `ChatBridge` contract and `registry::find`), `pty` (`workspace_of_tab`, `place_of_tab`), `workspaces` (`WorkspaceStore`, for the tab's `Target`), `ipc` (`is_valid_tab_id`, the hook payload and event names) | `automation`, `board` |
| `ipc` | `agents` (the `HookEvents` contract, the `HookEventKind` type, and lookup in the registry with `registry::find`), `chat` (only the neutral question types of `chat/question.rs`), `platform` | `automation`, `board`, `workspaces` |
| `pty` | `ipc` (variable names and `is_valid_tab_id`), `agents` (validity of environment variables, the `LaunchContext` type), `platform`, `wsl`, `workspaces`, `automation` (session credential and `user_input`), `chat` (only `prepare_launch` at open and `release_launch`/`close_tab` at the end of the shell flow) | `board` |
| `automation` | `board`, `workspaces`, `agents`, `ipc` (types and trait), `platform`, `validate`, `wsl`, `schedule`, `user_skills`, `store`, `awake`, `project` (the Project's MCP tools, the tasks' goal and the outcomes of concluded tasks; `TauriHost` reads it and records proposals and outcomes there; `lib.rs` registers `goal_tasks` as the source of linked tasks), `pty` (only `workspace_of_tab`, in `TauriHost`) | — |
| `control` | `automation` (`AutomationState::view`, `TauriHost` and the decisions of `automation/remote.rs`), `chat` (`ChatHub`, `OpenSession`), `agents` (`registry::find`, for the agent's name), `pty` (`workspace_of_tab`), all in `app.rs` only; `board` (the views), `workspaces` | `ipc`, `mcp`, `telegram`, `assistant` |
| `assistant` | `control`, `automation` (`AssistantDesk`, `AssistantTool`, the session credential; `ActivityObserver` in `app.rs` only), `agents` (the `AssistantRuntime` contract), `chat` (`Reading`), `board` (the views), `store`, `platform`, `validate` | `ipc`, `pty`, `mcp`, `telegram`; only `lib.rs` depends on `assistant` |
| `telegram` | `control`, `automation` (`AutomationState::view`, `ActivityObserver`, `TauriHost` and the decisions of `automation/remote.rs`, in `app.rs` only; `QuestionRef` and `AnswerError`), `chat` (`ChatHub` in `app.rs` only; the `RemoteApprover` contract, `OpenSession` and the `TurnWatch` of a reply), `agents` (`registry::find`, for the agent's name) and `pty` (`workspace_of_tab`), both in `app.rs` only, `board` (the views), `workspaces` (`WorkspaceStore`), `project` (the number of pending proposals), `secrets`, `store`, `net`, `validate` | `ipc`, `mcp`; only `lib.rs` and `transfer` depend on `telegram` |
| `transfer` | every module that owns a configuration file (`workspaces`, `bots`, `agents`, `schedule`, `launch_settings`, `notify_sounds`, `dictation`, `voice`, `headroom`, `user_skills`, `telegram`), `git` (addresses and clones), `automation` (`change_configuration`, `reconcile`, `TauriHost`), `store`, `platform`, `wsl`, `validate` | `ipc`, `pty`, `mcp`, `chat`; only `lib.rs` depends on `transfer` |
| `packages` | `platform` (nothing else of the app: who downloads is passed by the caller) | everything else; only `dictation` and `voice` depend on it |
| `voice` | `packages`, `platform`, `net`, `store` | `assistant`, `dictation`, `automation`, `ipc`, `pty`: the frontend connects listening, assistant and voice; only `lib.rs` and `transfer` depend on `voice` |
| `mcp` | `automation` (`Role`, `Gates`, `lock`, method names), `agents`, `workspaces`, `project` (operation names and limits, in the `propose_project_changes` schema), `ipc` (RPC client) | `tauri` |
| `project` | `store`, `validate` (typed errors, `valid_workspace_id`), `board` (`valid_id`, `ID_MAX`, and `id_from_title`: the task id rule; the `TaskStatus` of linked tasks), `workspaces` (`Workspace` for the switch, `WorkspaceStore` in the commands to know whether the workspace exists, `now_millis`, `de_double_option`); the tasks linked to the goals come from a `TaskSource` registered by `lib.rs` (`automation::goal_tasks`) | `automation`, `agents`, `ipc`, `pty`, `mcp`; only `lib.rs`, `workspaces/commands.rs` (`project::forget_workspace` on workspace removal), `automation` (MCP tools and tasks' goal, `automation/project.rs`), and `mcp` (tool schema) depend on `project` |

The rules this table encodes, and how they're guaranteed:

1. **The core never names a coding agent.** Outside `agents/<integration>/`, an agent is reached
   only through the contracts (`agents/contracts/`) and the registry (`agents/registry.rs`, the only
   point that names it). Enforced by `agents/architecture.rs` (Rust) and `tests/architecture.test.mjs`
   (`src/`): see [wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md).
2. **`board` does not depend on `automation`.** `board/` is pure: no file imports `tauri`,
   `AppHandle`, `automation`, or `ipc`; types, validation, queue operations, scheduler, and view, with
   time passed by the caller. It's `automation` that owns it, saves it to disk
   (`automation/board_files.rs`), and executes its effects. No test enforces this today: it's a
   property of the code to maintain.
3. **`ipc` delegates through a trait.** The channel doesn't know what the core does with events: it
   receives an `IpcHandler` (`authenticate`, `probe_credential`, `rpc`, `hook_event`) and
   `automation::IpcBridge` implements it (`ipc::start_listener(app, Arc::new(IpcBridge(..)))` in
   `lib.rs`). The hooks' stdin format is the integration's `HookEvents` contract. Likewise
   `automation` talks to the outside only through the `Host` trait (`TauriHost` in production, a fake
   host in tests) and `mcp` through the `Backend` trait.
4. **Pure parts.** They have time and I/O injected and are tested without a window: `board/`,
   `automation::Registry` (`registry.rs`, `boards.rs`, `worker.rs`), `schedule.rs` (logic),
   `ipc/gate.rs`, `ipc/wire.rs`, `pty/env.rs` (`env_vars`, `merge_wslenv`), `user_skills`, `validate/`,
   `workspaces/settings_patch` and `workspaces/validate`, `project/` (all except `files`, `state`,
   and `commands`).
5. **Input validated at the boundary.** Every value that ends up in a command line (branch, model,
   repository, rules, names) passes through `validate/` or the owning module; the messages are typed
   errors (`ValidationError`), in Italian for the UI and in English for the tools the model reads.

Cycles that really exist (and why): `workspaces/commands.rs` and `pty/mod.rs` call `AutomationState`
because changing a workspace's delivery, schedule, or archiving, or opening a shell, also concerns
the scheduler and the session secrets; `automation::TauriHost` asks `pty` for a tab's workspace.
They stay confined to the Tauri commands and the real host; the pure logic doesn't cross them.

### Where things are

| Module | Responsibility |
|---|---|
| `platform/` | `Target` (Windows or WSL distro) and `TargetKind`; command construction per target (`cmd /c`, `wsl.exe`, hidden window); `output_with_timeout` (output limited to 8 MiB per stream); Windows/WSL path conversions |
| `wsl.rs`, `wsl/home.rs` | what is genuinely WSL: installed distros, existence of a folder, the distro's `$HOME` |
| `validate/` | predicates on values that end up in external commands (`valid_branch`, `valid_model`, `normalize_repo`), service folders (`folders.rs`), `ValidationError` with stable codes and bilingual messages |
| `store/` | common JSON persistence: versioned envelope, migrations, backups, warnings (`StoreWarning`), `write_atomic` |
| `workspaces/` | the `Workspace` (target, launches, worker settings, delivery, repositories, archiving), its in-memory store and `workspaces.json`, the Tauri commands, the agent-proposed settings patches |
| `files/` | explores resources (File tab) with the editor save on a repository's checkout or a task's worktree: a repository is the root (`.`) or a configured/detected one of the workspace, never `.git`/`.worktrees`, and its real folder must be inside the workspace's (`root.rs`); `files_list`, `files_read`, `files_git_status`, `files_open` (Explorer, without widening capabilities). Paths validated (`path.rs`: no `..`, absolute, backslash, control characters; `.git` and `.worktrees` unreachable) then resolved with symlinks and verified inside the root (`root.rs`). Disk goes through the `FileSystem` trait (`fs.rs`): `std::fs` on Windows, constant `sh` scripts with paths as arguments in a WSL distro (`wsl.rs`); listing sorted and capped at 10,000 entries, ignored according to `git ls-files` or, outside a repository, hidden folders and `node_modules` (`list.rs`, `ignored.rs`), read up to 1 MiB classified text/binary (`content.rs`), `git status --porcelain=v1 -z` (`status.rs`), only the viewable types of an allowlist are opened with the default app (text, images, PDF, documents without macros, audio and video: `viewable.rs`), any other file can only be shown in its folder (`open.rs`). `files_write` (`write.rs`, `text.rs`) is the only one that writes: path resolved inside the root like reading (escaping or broken links refused), replacement only if the file still has the SHA-256 fingerprint read at open (`FilesContent.hash`; otherwise it answers `conflict` with the current state, and the check is repeated right before writing), line endings and BOM preserved, 1 MiB cap, new file only with `create`; atomic write (`store::write_atomic_bytes` locally, an `sh` script with the content on `wsl.exe`'s stdin in WSL) |
| `git/` | the Git commands of the UI behind the `GitRunner` and `GhRunner` traits (real process, WSL included, or a fake in tests): status, history, branches, and commits, pull requests through GitHub CLI, delivery from the session panel (`publish.rs`), linking a folder to a remote repository (`link/`; see "Linking a folder to a remote repository"), and the git user of each repository (`identity.rs`, `gh_accounts.rs`, `workspace_identities.rs`; see "Git user of a workspace") |
| `agents/` | contracts (`contracts/`), registry, detection, packages/plugins, presets, worker rules; `claude_code/` is one integration |
| `headroom/` | the Headroom context-compression proxy: global settings (`headroom.json`), `/health` check with a short cache, `process` (the app-started proxy with `auto_start`: a single shared child (lock never held while waiting for `/health`, up to 120 s for workers; interactive terminals don't wait), log in `logs/headroom-proxy.log`, stopped on exit or deactivation, never someone else's proxy), `launch_env` (the decision that, on Windows, adds to the launches the variables of the agent's `ProxyRouting` contract without knowing any of them; the `openai_upstream` setting becomes the proxy's `--openai-api-url`) and the Tauri commands |
| `board/` | a workspace's task queue: model, lifecycle, scheduler, view, on-disk format, recovery, archive (pure) |
| `automation/` | registry of workers and boards, timer scheduler, worktree start and cleanup, E2E, the MCP tools' RPC, per-session authentication, board saving |
| `pty/` | one shell per tab in a PTY, with output on a `Channel` |
| `chat/` | unified chat: the message model (`ChatItem`, `ChatEvent`), the per-tab normalised state (`ChatState`, pure), the `ChatHub` that connects it to the agent's session through the `ChatBridge` contract, the `chat_*` commands |
| `ipc/` | local TCP listener, the `--notify` client, the JSON-lines protocol, the event gate |
| `mcp.rs`, `mcp/` | the stdio MCP server (`--mcp`): forwards `tools/call` as RPC to the app |
| `session.rs` | `session.json` and `scrollback/` |
| `schedule.rs`, `awake.rs` | time windows (pure logic + `schedule.json`) and standby blocking |
| `launch_settings.rs`, `bots.rs` | global launch and Bot settings (on `store/`) |
| `launch_migration/` | migration of the old `builtin:preset:*` ids to the Bots: a frozen table (`ids.rs`), pure reconciliation (`reconcile.rs`), a startup step (`mod.rs`) |
| `project.rs`, `project/` | Project (off by default, `project_enabled` per workspace): a roadmap of milestones, goals, backlog, decisions, and history above the task queue, without touching its execution; user-approved change proposals, a single pure function that applies the operations (`apply_ops`), `projects/<workspace_id>.json` on `store/`, the `project_*` commands and the `project-update` event; model and rules in [PROJECT.MD](PROJECT.MD) |
| `attachments/` | the files attached to a session: save, list, and cleanup, in an app data folder and never in the user's repository. Extracted in 0.32 from the Agents HUB attachments, which no longer exist |
| `secrets.rs` | secrets in the OS keychain (the `keyring` crate) behind the `SecretStore` trait; an in-memory fake for tests. It holds the Telegram bot's token (`telegram/`) and deletes at startup the Agents HUB key and the old connectors' secrets (`legacy_cleanup`) |
| `dictation/` | local voice dictation for the chat composer (Windows): consented download of whisper.cpp and its models, verification, transcription in a separate process, settings in `dictation.json` |
| `packages/` | large components downloaded with the user's consent, shared by `dictation/` and `voice/`: download with progress, size and SHA-256 fixed in the code, extraction of the listed files only, staging folder, cancellation |
| `voice/` | talking to the assistant (Windows): the process that listens (`--voice-engine`), the Windows voice that speaks, the optional global shortcut, settings in `voice.json` |
| `telegram/` | the link with a personal Telegram bot: pairing with one account, alerts about the queues, commands, decisions taken from the phone and the chat with an open session (`actions/`), settings in `telegram.json`, log of the decisions in `telegram-actions.json`, token in the keychain |
| `control/` | commanding the app from outside its pages, shared by `telegram/` and `assistant/`: the port (`AppControl`), the real app behind it (`TauriControl`), finding a session, question or proposal as it is now, sending a message only when the session can receive it |
| `assistant/` | the assistant of the panel: a dedicated session of an agent with only the app's tools, name matching, requests that the user confirms, conversation in memory, consent in `assistant.json` |
| `transfer/` | the configuration in one file, to find it again on another PC: export with a preview, import with a plan and all-or-nothing writing, workspaces waiting for their folder (`pending_workspaces.json`), backups in `config-backups/` |
| `wav.rs` | the PCM WAV parser shared by `notify_sounds/` and `dictation/`; each module applies its own limits |
| `user_skills.rs`, `user_skills/` | the user's global skills: store and synchronisation into the agents' folders |
| `toast.rs`, `updater.rs`, `net.rs`, `ttl_cache.rs`, `logging.rs` | clickable toast (Windows), CLI update check, HTTP client via `curl` (`net/private_call.rs` for calls whose URL is secret), expiring cache, file logging |

## Main flows

### Startup

1. `main.rs` exits immediately for the CLI branches; otherwise `run()` (`lib.rs`) builds the app:
   first the log plugin (`logging::plugin()`), then opener, dialog, clipboard, notification, updater,
   process, and the managed states (`WorkspaceStore`, `PtyState`, the launch and bot settings stores,
   `AutomationState`).
2. `setup`, in this order: `store::install_emitter` (from here a store warning becomes a
   `store-warning` event), `store::legacy::migrate_legacy_data` (copy of the old identifiers),
   `transfer::recover_at_startup` (undoes an import interrupted halfway, before any file is read),
   loading of `workspaces.json`, `pending_workspaces.json`, `workspace_defaults.json`, `search_folders.json`, `launch_settings.json`, `notify_sounds.json`, `dictation.json`, `voice.json`
   (with the background cleanup of interrupted installs of both), `bots.json`, the cleanup of the Agents HUB
   and connector data left by 0.31 (see "Agents HUB and connector data" in `store/`),
   `launch_migration::reconcile_at_startup` (after workspaces, launch settings, and bots: creates
   once, idempotently, the "derived Bot" `<bot>-<agent>` that a migrated default launch points at, a
   copy of the preset's Bot with the agent fixed and a name like "Intake (OpenCode)", adapted to 24
   characters and made unique, `preset` = the base preset's id, built by `bots/derived.rs::derived_bot`;
   with an unknown agent it falls back on the preset's Bot, and rewrites any remaining legacy id),
   of the boards (`automation::load_boards`: migrates old files and fails the `running` tasks as
   interrupted), `telegram::init` (takes the boards as the baseline of the alerts and, with a bot
   configured, starts the link in the background), `assistant::init` (registers who answers the assistant's tools; no process
   starts), `automation::auto::init` (loads `schedule.json` and starts the timer thread, which
   waits for `frontend_ready`), the background restore of the user skills, and finally
   `ipc::start_listener` (opens the socket synchronously: the port is known before the first
   terminal).
3. The frontend (`App.tsx`) starts the background hooks: `useInitialData` reads workspaces, agent
   profiles, built-in launches, and settings; `useBoardsSync` loads the boards and listens for
   `board-update`; `useGitSync` keeps the Git state of visible workspaces in `gitStore` (every 15 s,
   on focus, and after a `board-update`; open PRs every 2 minutes); `useGitIdentitySync` keeps their git
   user in `gitIdentitiesStore` (see "Git user of a workspace"); `useSessionPersistence` restores
   the tabs when workspaces and profiles are ready; `useAppEvents` registers the event listeners.
4. When the session is restored and the listeners are ready, `useFrontendReady` calls
   `frontend_ready`. Only then does the `automation::auto` timer do its first round (with a 30 s cap
   if the frontend doesn't answer): it re-evaluates all the boards (queued tasks restart) and
   realigns the worktrees with the boards; from there every 30 s. That way the first
   `automation-spawn` events find the listeners already registered.
5. On exit (`RunEvent::Exit`) the E2E runs are cancelled, the boards are saved with a still-queued
   save (`automation::flush_on_exit`), the dictation engine and downloads are stopped
   (`dictation::stop_on_exit`), a voice conversation is closed (`voice::stop_on_exit`), the assistant's session is ended (`assistant::close`), the Telegram link is stopped (`telegram::close`), and all the terminals are closed (`pty::close_all_on_exit`).

### Terminal session

1. The UI creates the tab (`app/actions/tabs.ts`: UUID key = `tab_id`, bot, layout group) and mounts
   a `TerminalView`, which calls `pty_spawn(workspace_id, tab_id, cols, rows, cwd?, channel)`.
2. `pty_spawn` (async, work on `crate::blocking`) validates the `tab_id` (`ipc::is_valid_tab_id`),
   resolves the workspace and its `Target`, **reserves** the slot in the `Registry` (at most 32
   sessions, one PTY per tab, under the same lock), checks the starting folder, asks
   `AutomationState` for the **session secret**, builds the command (`session_command`:
   PowerShell/custom shell on Windows, `wsl.exe -d <distro> --cd <path>` on WSL, with
   `CLI_COMPANION_SESSION`, `CLI_COMPANION_TOKEN`, `CLI_COMPANION_PORT`, `TERM`, `COLORTERM` and, on
   WSL, `WSLENV`), and opens the PTY. If a step fails, the reservation and the credential free
   themselves (drop).
3. One thread reads the PTY and forwards the chunks (incremental UTF-8 decoding) on the `Channel`;
   another writes the bytes queued by `pty_write`. An Enter written into a waiting worker's terminal
   alerts automation (`automation::user_input`).
4. At the end of the flow (shell exited or `pty_close`) the session leaves the table, the child is
   awaited, the credential is revoked, and the channel receives `exit`; the frontend closes the tab.

### A tab's chat

New interactive chats start as drafts. The composer loads controls for the workspace target and
holds the prompt, attachments, model and reasoning choice in memory. The first send prepares
the launch, starts the terminal and waits for the bridge to accept input before claiming files.
Restoring a pending tab keeps it pending. The app persists launch settings for started tabs.
Manual Codex launches include `--dangerously-bypass-approvals-and-sandbox`. Automated workers
use the workspace policy independently.

The context ring reads `usage-updated` events. Codex reports current usage from
`last.totalTokens`, capacity from `modelContextWindow` and cumulative input/output from `total`.
The hub replays the latest figures after the snapshot. Other integrations can supply transcript
or turn totals. The UI leaves unknown figures blank and never derives context from cumulative input.

The "Terminal | Chat" selector is in the panel header (`PaneHeader`) and appears only if the tab's
agent declares the `chat-bridge` contract (`capabilities` of `agent_profiles`); the chosen view is
remembered per tab (`stores/paneView.ts`). Once started, the terminal stays mounted under the chat.
`chat/useChatInView.ts` tells the backend (`chat_set_view`) what the pane really shows, whatever the reason: the
selector, or the terminals dashboard, which shows the terminal. So a permission becomes a card only where the chat
is on screen, and entering the dashboard releases the held ones to the agent's terminal.

**The terminal pane in the chat.** Everything that can be answered in the terminal can be answered
without leaving the Chat view. When the agent waits for something that has no card in the chat, the lower
part of the view shows the tab's own terminal (`stores/terminalPeek.ts`, `chat/useTerminalPeek.ts`,
`TerminalPeekBar.tsx`). It is the same xterm element, made shorter with CSS: never a second terminal,
never moved in the DOM. The `ResizeObserver` realigns rows and columns. The view is still "Chat" for the
backend, so held permission and question cards stay held.
- It opens by itself 400 ms after the wait begins (a permission card can arrive just after its hook) and
  never takes the focus. It closes when the wait ends. The ⋯ menu and F6 open it by hand, and a pane closed
  by hand stays closed until the next wait.
- The first key typed in the terminal clears `needs-input` (the dot of the tab), but it doesn't prove that the
  dialog is over. For an agent whose chat types into the terminal (`ChatFeatures::types_in_terminal`) the backend
  says whether a dialog is open (`ChatEvent::DialogChanged`, see "Never into a dialog"): the pane stays open and
  the composer doesn't send until then, whatever else changes in the conversation or on the screen, and also when
  the chat is shown after a key typed elsewhere. `lib/chatDialog.ts` (pure) holds the rule.
- For the other agents the pane follows the state of the tab: after a key it stays open until the agent resumes
  (a hook, a change in the conversation, or 3 s of continuous output).
- The composer always accepts text, keeps it with its attachments, and says why it doesn't send. The ways out
  are the card, the pane, and Stop, which is there while a dialog is open even with a message already written.
- F6 moves the keyboard from the chat to the pane and back. Esc always goes to the CLI.

**Questions in the chat.** What the agent asks the user (questions with options, a plan to approve, a form of
an MCP server) is a `question` item of the conversation, answered on its card. The model is neutral
(`chat/question.rs`): a `QuestionRequest` has an `ask` (`questions`, `plan`, `form`) and fields (single or
multiple choice with descriptions, text, number), a `QuestionReply` is `answer`, `decline` (with a note for a
plan), or `cancel`. The states are `open`, `answered` (with the reply), `in-terminal`, `expired`.
- *Road.* Hook `question` → `IpcHandler::question_request` → `ChatHub::ask_question`
  (`chat/hub/asking.rs`), which holds the hook on the same desk as the permissions (`chat/held.rs`) and
  publishes the card → `chat_reply_question` → the hook prints `HookEvents::question_output`. No key is ever
  simulated in the terminal. The question is held only with the tab's Chat in view; otherwise, after 30 minutes
  less a margin (`QUESTION_WAIT`), on switching to the terminal, or with the app closed, the hook decides
  nothing and the agent shows its own dialog.
- *Validation* (`chat/question_rules.rs`). The request is checked on arrival: an unmanageable one (too many or
  too long fields, duplicate keys) has no card and stays in the terminal. Every reply is checked again by the
  backend: the question still open, every required field answered, options among those offered, texts within
  the limits of the field and of `chat/limits.rs`. The first valid reply closes the question, so a double click
  answers once.
- *Secrets.* A form field that looks like a secret (`looks_secret`) is typed hidden. Its value goes to the agent
  and is removed from the card, so it's neither in the history nor in the logs.
- *Interface.* `ChatQuestionCard.tsx` with the parts in `components/questions/`, logic in
  `lib/chatQuestions.ts`. The answer in preparation lives in `stores/questionDrafts.ts`, because the list
  unmounts the cards that scroll out of view. Radio buttons and checkboxes are the browser's, each field is a
  `fieldset` with its `legend`. The card never takes the focus: `ChatNotices` announces it in one sentence.
- While a question is open the composer accepts text but doesn't send it, and says why. The backend refuses too,
  with the rule of "Never into a dialog", the same for the chat and for Telegram.
- The pending question of the tab's worker (`ask_user`) is a card above the composer, see
  [BOARD.MD](BOARD.MD), "Answering a question".
- The chat that proposed some tasks also shows the pending questions of their workers above its composer
  (`ProposedQuestions.tsx`), oldest first, each with the task's title and a button to open the worker's session.
  They don't block the composer, because that chat's own agent isn't waiting. The group collapses to one line with
  the count, and a new question reopens it. It takes at most 40% of the height of the pane and scrolls inside.
  `ChatNotices` announces the latest one, after the tab's own questions.

**A session that stops before it starts.** An agent can stop on a dialog before any hook fires.
- `app/startupMonitor.ts` (`lib/chatStartup.ts`, pure) watches every session with a chat from the moment
  the launch command is written, in any view, restored tabs and workers included. Every 400 ms (2 s once
  the start is no longer recent) it sends the rows written since the launch to `chat_startup`, which
  answers `ready`, `starting`, `waiting` (with the dialog, if the agent's `StartupDialogs` contract
  recognises it), or `ended`. It stops at `ready`.
- An unrecognised wait is inferred from time, only with the chat open: 8 s without being ready and a
  screen still for 1.5 s, or 20 s in any case. A regular start, however slow to print, shows nothing, and
  a notice disappears as soon as the session is ready.
- `waiting` puts the tab in "needs attention". With a dialog the chat shows `StartupDialogCard`, whose
  buttons call `chat_startup_answer`: the backend recognises the dialog on a fresh screen before every key
  and presses Enter only on the requested entry. Without one it shows the terminal pane.
- A message sent meanwhile stays in the composer (`stores/chatSends.ts`, `held`). It goes out once, when
  the session is ready, and the user can cancel it. If the agent exits, the text stays.
- The screen goes only to the local backend, which keeps a hash of it to tell whether it changes.

```text
agent adapter ──ChatSink::emit──▶ ChatHub / ChatState ──Channel<ChatEvent> per tab──▶ chatKeeper ──▶ ChatView
                                            ▲                                                                │
ChatSession::send  ◀──── ChatHub ◀──── chat_send / chat_interrupt / chat_reply_permission ◀──────────────────┘
```

1. `ChatView` asks `chatKeeper` (`app/chatKeeper.ts`) for the tab's chat, which calls
   `chat_open(tab_id, agent_id, channel)`. The command requires a live terminal, finds the `Target`
   from the workspace, and calls `ChatBridge::open` off the main thread, without the hub's lock. The
   first event on the channel is always a `Snapshot`.
2. The adapter emits `ChatEvent` from its own thread into the `ChatSink`; `ChatState::apply`
   normalises them (the limits of `chat/limits.rs`, unique ids, idempotent `Upsert`s) and the hub
   forwards only what changes to the tab's `Channel`. Forwarding happens with the tab state's lock
   held, so the order isn't inverted between threads.
3. The frontend's commands return to the hub, which validates them (non-empty message of at most
   16 KiB, a capability declared by `ChatFeatures`, a still-open permission and a decision among its
   options) and passes them to the `ChatSession`.
4. The chat closes with `chat_close` (the frontend closes the tab), at the end of the tab's shell
   flow (`pty/mod.rs`), and on app exit.
5. If the chat's source is a process the agent must have before the terminal (the local server of an
   agent its TUI also connects to), the launch has three extra steps, neutral for the core
   (`chat/launch.rs`): the frontend announces the launch (`chat_stage_launch`, the Bots announce it
   from the backend); `pty_spawn` asks the agent to prepare (`ChatBridge::prepare_launch`, with the
   environment the shell will have: the support process inherits it) and puts the returned variables
   into the shell (if one isn't allowed — reserved name or invalid value — the core logs it with
   `log::warn!`, stops the process, and starts the tab without the chat with the original line;
   `chat_open` reports the reason); `TerminalView` has the agent rewrite the launch line
   (`chat_launch_command`) before writing it into the shell. At terminal end, or on exit,
   `release_launch` stops the process. For OpenCode: a private per-tab server and the TUI with
   `--server` (wiki, OpenCode section 16). For Codex: a private per-tab `app-server` (WebSocket on
   `127.0.0.1`, token in the shell's environment) and the TUI with `--remote`; the profile's MCP
   server and hooks are given to the server with `-c` (wiki, Codex section 16).
6. If the source is a process the agent keeps alive inside the terminal (Pi's extension, which
   launches `cli-companion --chat-bridge`), the launch doesn't change: the bridge opens a port on
   `127.0.0.1` and announces itself to the tab's chat with a `chat` frame
   (`ChatSession::on_frame`); the chat connects to it and events and commands travel on that
   connection. No socket starts from the agent, so it also works with the agent in WSL (wiki, Pi
   section 15).
7. A chat can also be driven from outside the window (today, from Telegram): see "Driving a chat from
   afar" under `chat/`.

### Hook → event

1. A coding agent runs its hook, which launches `cli-companion --notify <event> <agent>` (in the
   plugin generated by `agents/<integration>/package`). The process inherits from that shell
   `CLI_COMPANION_SESSION`, `CLI_COMPANION_TOKEN`, and `CLI_COMPANION_PORT`.
2. `ipc::run_notify` (`ipc/client.rs`): if the event is unknown, or the `tab_id` is missing, it
   exits with 0 doing nothing; otherwise it reads the hook's stdin (1 MB cap), has it normalised by
   the agent's `HookEvents` contract, and sends a JSON line to `127.0.0.1:<port>` with the tab's
   secret.
3. The listener (`ipc/server.rs`, at most 32 connections) passes the line to the **gate**
   (`ipc/gate.rs`, pure): without a valid `tab_id` and without that tab's secret
   (`IpcHandler::authenticate`) the event is dropped; a `permission-request` becomes `needs-input`
   and duplicates are removed.
4. The admitted event goes to the core (`IpcHandler::hook_event` → `automation::on_hook_event` →
   `Registry::on_hook`), which updates the tab's worker (activity, blocked Stop, session end) and can
   answer with a block reason. The answer is a line `{}` or `{"block":"…"}`: only
   `--notify finished` reads it and, if there's a `block`, prints on stdout the line the agent
   expects (`HookEvents::stop_block_output`) so the turn continues.
5. After the core has processed the hook, the server emits the Tauri `agent-event` to the frontend,
   if it can reach it (`forwards_to_frontend`: not a blocked `finished` or one with background work);
   the secret has already been removed by the gate. There `app/events.ts` (`onAgentEvent`) updates
   the tab's state in `tabRuntime`, sounds, and, when the window lacks focus, shows the system
   notification.

### Task: from proposal to delivery

1. **Proposal.** In a normal tab, Intake (a plugin preset) calls the MCP tool `propose_tasks`. The
   MCP server (`--mcp`) forwards the call as RPC (`ipc::rpc_call`) with the tab's secret;
   `ipc/server.rs` authenticates it, `automation::rpc::dispatch` resolves the caller's role
   (`automation/roles.rs`) and checks that the method is allowed; `automation/boards/session.rs`
   validates the specs with `board::parse_proposal` and adds a `Proposal` to the board. Every board
   change produces `Effect::Publish`: the `board-update` event and a coalesced save.
2. **Acceptance.** The user chooses in the UI (`proposal_decide`): the specs are revalidated and
   enter the queue as `queued`. Every proposed spec names a Bot (`bot`, required in
   `propose_tasks`): at acceptance `Board::check_specs` resolves it and copies agent, model, effort,
   and skill into the task (snapshot; changing the Bot afterwards doesn't touch the queued tasks).
   Tasks without `bot` behave as before.
3. **Scheduler.** The registry assigns global ranks in both queue modes. After every change and
   timer tick, `board::schedule` (per project) or `board::schedule_global` (all projects) chooses the
   startable tasks: queue not paused, window open, dependencies `done`, the task's agent ready
   (`AgentGate`), a free slot. Each chosen one moves to `running` and the registry emits
   `Effect::StartTask`.
4. **Start.** Outside the lock (`automation/worktrees/start.rs`, a host thread): the branch base,
   `git fetch`, the `task/<id>` worktree in `<repo>/.worktrees/<id>` (only with worktree delivery),
   the files to copy and the repository's `setup` commands, then `emit_spawn` (`automation-spawn`)
   with the launch command built by the **task's** agent's `WorkerAutomation` contract (model and
   permission rules per agent: see "Integrations: state, resolver, and readiness"). A watchdog fails
   blocked starts after 5 minutes.
5. **Work.** The frontend opens the worker's tab in the background (`app/events.ts`,
   `onAutomationSpawn`) and that tab does `pty_spawn` like any other. The worker calls `get_task`
   (instructions, environment, and delivery steps generated by `board/texts.rs`), works, delivers
   according to the workspace's mode, and calls `complete_task`. The hooks keep its state updated
   (`running`, `needs_input`, `idle`, …). With the Project on, to a task with `goal` `get_task` adds
   the `goal` block (goal, milestone, decisions in force), composed in `automation/project.rs`
   outside the registry lock: `board` doesn't know the project.
6. **Outcome.** `complete_task` builds the `TaskReport` (with the diffstat computed by the app and,
   for E2E-flagged tasks, the block on the last run) and takes the task to `done` or `failed`. After
   1.5 s the registry emits `automation-close`; once the tab is closed, after 2 s the cleanup starts
   (the repository's `cleanup`, `git worktree remove`, branch deletion). A `failed` keeps worktree
   and branch for "Retry". With the Project on, the outcome also reaches the project, without the
   agent having to remember it: every conclusion (`complete_task`, any other `failed`, like "Stop" or
   a failed start, and "Mark as done" on a failed task) enqueues `Effect::ProjectOutcome`, applied on
   a host thread. A `done` with `goal` records a completion in the goal, a `failed` or a review with
   verdict `issues` only an event, the report's `follow_ups` become ideas in the inbox. A project
   error goes to the log: it doesn't touch the task, the delivery, or the cleanup (see
   [PROJECT.MD](PROJECT.MD), "The task flow").
7. **After.** The concluded tasks beyond the 200 most recent leave the board into the `.jsonl`
   archive; at every startup and every 5 minutes the worktree realignment cleans up what the normal
   cleanup lost. The states and transitions are in [BOARD.MD](BOARD.MD), "Lifecycle".

### Persistence and migrations

1. Every structured file is described by a static `JsonFile<T>` (name, migration chain, optional
   `validated` semantic check, optional `decoded_with` per-entry reading); `JsonFile::named` creates
   one whose name is known only at runtime (a workspace's board or project). The in-memory state
   lives in a `JsonStore<T>` managed by Tauri (`workspaces/store.rs`, `launch_settings.rs`,
   `bots.rs`) or, for the boards, in `automation`'s `Registry` and, for the projects, in
   `ProjectState` (`project/state.rs`), which loads a file the first time it's needed and creates it
   only on the first save.
2. On load: missing file → default; file without envelope → version 0; the steps
   `steps[version..]` are applied (pure `Value -> Value` functions), then deserialization,
   `decoded_with` (unreadable entries are excluded and the original file goes to a backup), and
   `validated`. After reading, the boards also apply `Board::sanitize` and `recover_after_restart`
   (which is not a migration: it runs on every load).
3. A corrupt, non-migratable, or newer-version file is never deleted nor overwritten: it goes to
   `<name>.bak-<YYYYMMDD-HHMMSSmmm>` (last 5 kept) and produces a `StoreWarning` (log, the
   `store_warnings` command, the `store-warning` event, a frontend notice). An unreadable file stays
   where it is and its saves are refused.
4. On save: `write_atomic` (temp file, `sync_all`, rename with retries on Windows). The boards save
   at most once per second per workspace; the archive of exited tasks is written **before** the board
   that no longer contains them.
5. Adding a migration = appending a step to the file's chain (the version is the number of steps) and
   a test on the step. No step is modified after release. Format details in "`store/`".

## Backend: the modules

The following sections describe each module. The contracts with the frontend (commands, events, DTOs)
are detailed here or, for the task queue, in [BOARD.MD](BOARD.MD).

### `platform/`, `wsl.rs`, `validate/` — foundations

- `platform/` is the only place that knows `cmd /c`, `wsl.exe`, and the hidden-window flag
  (`CREATE_NO_WINDOW`). `Target { Windows, Wsl { distro } }` builds the commands (`command`,
  `git_command`) and runs them (`run`, `run_timeout`, with `output_with_timeout`: the streams are
  read by dedicated threads and limited to 8 MiB each). `TargetKind` (`"windows"` / `"wsl"`) is the
  family, persisted in the workspaces and seen by the frontend. The path conversions
  (`windows_to_wsl_path`: `C:\a\b` → `/mnt/c/a/b`, `\\wsl$\Distro\home\u` → `/home/u`;
  `wsl_to_windows_path`) are in `paths.rs`.
- `wsl.rs`: `installed_distros()` runs `wsl.exe -l -q` (the output is **UTF-16LE with BOM**: the
  decode handles UTF-16BE and UTF-8 too, with a defensive filter on spurious lines),
  `wsl_dir_exists` / `ensure_wsl_dir` check a folder in the distro, `wsl/home.rs` resolves `$HOME`
  (once per process). Tauri commands: `list_wsl_distros`, `check_wsl_path` (live check of the add
  form).
- `validate/`: pure predicates and `ValidationError` (see map rule 5). An `ErrorCode` carries on the
  same table row the Italian and English models: a code without the two messages doesn't compile.
- `net.rs` (HTTP via a `curl` subprocess, without an extra network crate) and `ttl_cache.rs`
  (expiring cache for slow process results, like agent detection) are shared helpers.
  `net::download` streams a large file to disk with a size limit, progress and cancellation, and
  removes the partial file when it fails.

### Project icons

`useFaviconSync` and `app/favicons.ts` load the cached icon with `workspace_favicon` and call
`refresh_workspace_favicon` in the background. Archived projects are skipped. Missing icons
are checked every five minutes and recent searches are reused for 15 seconds.
`favicon/` searches the project root and configured repositories using fixed candidates and
relative icon links from `index.html` and `public/index.html`; without a favicon it falls back to the
project icon (Tauri app icons, then `apple-touch-icon.png`, `icon.*` and `logo.*` in the same folders
and in `public/images`, `public/img`, `assets/images`, `assets/img`). It never requests remote resources.
Local reads use the Files tab's path checks and `Root::locate`. WSL uses a single process.
The backend validates PNG, ICO, JPEG, GIF, WebP or SVG signatures and limits images to 256 KB.

`favicons/<workspace_id>.json` stores the origin, type, SHA-256 fingerprint and base64 data.
Removing or relocating the workspace invalidates this cache. `stores/favicons.ts` provides a
data URL to `WorkspaceFavicon.tsx`, which renders a 16 px image in the sidebar, the workspace
header and the Home cards. SVG markup never enters the DOM. A project without an icon shows the
initials of its name (`lib/initials.ts`), or the folder icon if the name has no letters or digits.
A workspace group (`GroupFavicon.tsx`, sidebar and Home) takes the icon of its first member that has
one, in the user's order (`firstFaviconSrcOf`), otherwise the initials of the group's name. Members
hidden by search and filters count too, so the icon doesn't change while searching; nothing is saved.
Both components draw the same box, `NameIcon.tsx`.

### `git/link/` — linking a folder to a remote repository

Used by "Nuovo workspace" and by Workspace › Repository: a folder is linked to an existing repository or to a
new one on GitHub. `git/` writes only here and in `publish.rs` (commit, push, pull request from the session panel).
`sources.rs` and `clone.rs`, which serve only the transfer to another PC, are described in "`transfer/`".

- **Allowed writes**, all inside the repository of the folder: `.git` where there is none, `origin`, the local
  settings of the account, and the `origin/*` refs (`git fetch`). On GitHub: creating an empty repository. Never a
  checkout, reset, commit, or push; never the user's files, the global Git configuration, or the active `gh`
  account.
- **State** (`inspect.rs`, `state.rs`, command `git_folder_links`): the root or, if it has no Git, the repositories
  it contains (the first 30), each with `origin` and Git user. `locked` says why one can't be linked from here (an
  unreadable `.git`, a folder inside another repository). A root that contains repositories is never initialised.
- **Order** (`connect.rs`): validate, inspect the folder, check the confirmation, create the repository if asked,
  verify the access with `git ls-remote`, and only then write. `replace` carries the `origin` the user confirmed
  replacing: if the current one is different, nothing changes.
- **Folder without Git** (`staging.rs`): the repository is prepared in `.cli-companion-git-link/` inside the folder
  and becomes `.git` with a single move, so an error or a cancellation leaves the folder as it was. With a remote
  history, the default branch is selected with `read-tree` (index only): the files stay as they are and the
  differences show up as changes. In a folder that already has commits the two histories are not joined.
- **Account** (`credentials.rs`, `git/gh_login.rs`): chosen among those of `gh` and saved only in the repository, as
  `cli-companion.account=<login>` plus, for HTTPS on github.com, a credential helper that asks
  `gh auth token --user <login>` at every use. `gh auth git-credential` would answer only for the active account. No
  token is ever written, logged, or passed as an argument. The app's pushes and pull requests run `gh` with the same
  account; on WSL the token is read inside the distro. With SSH, Git uses the user's key.
- **Creation** (`github.rs`): `gh repo create` without `--source` or `--push`, so nothing is published. The
  repository is looked up first, and again after an error or a timeout: one that already exists is used only if it
  is empty and has the requested visibility. One operation at a time per repository (`operations.rs`), cancellable
  with `git_link_cancel`.
- **Addresses** (`address.rs`): HTTPS and SSH only; credentials in the address, options, and other transports are
  refused, and an `origin` that contains credentials is shown without them.
- **Tests** (`link/tests/`): real Git on temporary repositories, with `https://github.com/` redirected to a folder
  and a fake `gh`.

### `workspaces/` — the workspaces

`defaults.rs` stores delivery and worker permission defaults in `workspace_defaults.json`.
`settings/NewWorkspaceDefaults.tsx` uses the same controls as the workspace settings pages.
Adding a workspace copies these values once; the default launch is independent. Existing workspaces
change only through `apply_workspace_defaults` ("Applica a tutti i workspace",
`settings/ApplyDefaultsRow.tsx`): after a confirmation it copies both values into every workspace,
archived ones included, in a single save, and then reconciles the scheduler.

`discovery/` finds the project folders that are not a workspace yet, for "Nuovo workspace":

- **Search folders** (`folders.rs`, `search_folders.json`): the folders whose direct subfolders are
  proposed. Until the user changes them the list is automatic: the folder that directly contains most
  local workspaces, archived ones included (none if it can't be derived). Adding one keeps the automatic
  folder in the list; removing the last one goes back to automatic. WSL shares are refused.
- **Reading** (`disk.rs`): read-only, one level, no Git command. Left out: hidden and system folders,
  links, Git worktrees (`.git` is a file pointing into `worktrees/<name>` of another repository) and
  folders whose subfolders are all worktrees (loose files next to them don't count). A folder without Git
  is proposed with `git: false`.
- **Time limit** (`shared_read.rs`): each folder is read on its own thread, for at most 5 seconds. A read
  that is still stuck is joined, not started again, by the next request for the same folder.
- **Result** (`new_projects.rs`): folders already linked to a workspace are removed (a WSL workspace on
  `/mnt/c/...` counts as `C:\...`); one that contains a workspace further down has `contains_workspace`.
  Errors are data (`FolderScan.error`, `NewProject.error`), next to what could be read.
- **Commands** (`commands.rs`): `get_search_folders`, `add_search_folder`, `remove_search_folder` and
  `scan_search_folder`, which reads one search folder per call so a slow one doesn't hold the others.

Paths are compared with `platform::folder_key` (separators, trailing slash and, for Windows paths, case
don't count). The duplicate check of `add_workspace` and `set_workspace_location` uses the same rule;
saved paths are never rewritten.

A workspace is a work folder (Windows or WSL distro) with its settings. File:
`<app_data>/workspaces.json` (on `store/`, schema version 1; the list is read entry by entry, so an
unreadable workspace is excluded and reported without losing the others).

- `model.rs`: `Workspace { id, name, kind, path, distro?, shell?, created_at, launches,
  default_launch?, agent?, delivery, use_schedule, repos, archived, project_enabled, +
  WorkerSettings }`. The JSON is flat: `WorkerSettings` enters with `#[serde(flatten)]` and keeps the
  names `worker_permission`, `worker_rules`, `worker_agents` (`worker_settings.rs`).
  - `agent`: the workspace's worker and reviewer agent; absent = the global default
    (`registry::resolve_agent`).
  - `kind`: `"windows"` or `"wsl"`; `path`: a Windows path (`C:\...`) or an absolute Linux path;
    `distro` only for WSL; `shell`: optional override. `target()` (in `target.rs`) translates it into
    a `platform::Target`.
  - `launches`: `Launch { id, name, command }` (id `ln-<millis>-<n>`), removed together with the
    workspace.
  - `default_launch`: absent = inherits the global default (`launch_settings.json`, same values);
    `"shell"` = empty shell; otherwise the id of a workspace launch, of a built-in
    (`builtin:<agent_id>` for each enabled integration, from `agents::builtin_launch_list()`) or of
    an enabled Bot (`bot:<id>`, from `bots::enabled_launch_ids`). Validation is
    `check_default_launch(launches, id, shared)`, with `shared =
    workspaces::shared_launch_ids(bots::enabled_launch_ids(app))` (built-in ids + enabled Bot launch
    ids); `get_workspace_settings.allowed.default_launch` lists shell, workspace launches, built-ins,
    and enabled Bots. A saved id pointing at a disabled integration isn't deleted: the launch falls
    back to the shell with a warning.
  - `worker_permission`: the workers' permission ceiling, `"plan" | "default" | "accept-edits" |
    "bypass"` (the vocabulary of `agents::PermissionMode`); absent or unknown → `"accept-edits"`, so
    old files don't become more permissive.
  - `worker_agents[<agent>].allow` / `.deny`: pre-approved / denied permission rules, in the agent's
    syntax (`Bash(git:*)`, `Edit`, ...), validated by the `WorkerPermissions` contract
    (`agents/worker_rules.rs`). At worker start the resource
    `<app_data>/worker-settings/<workspace_id>.json` is written (only if changed) and the command
    receives it with `--settings` (it also contains the read-only access to the workspace's
    attachments folder, see point 4 of the worker start below). The agent's deny prevails even in
    `bypass`; the `deny` rules aren't a security boundary (other invocation forms can bypass them):
    the UI warns about it.
  - `worker_agents[<agent>].model`: that agent's workers' default model, used when the task doesn't
    indicate `model` (then the agent's catalogue default applies).
  - `worker_rules`: text appended by `get_task` to every worker's instructions.
  - `delivery`: `Delivery { mode: pr|local_merge|push|commit (default commit), parallel (default
    false, only pr/local_merge), merge_method: squash|merge|rebase (default squash) }`.
  - `use_schedule`: tasks only start within the time windows.
  - `repos`: `RepoConfig` per repository (base branch, files to copy, worktree setup and cleanup,
    optional `e2e`: `E2eConfig { command, junit, timeout_min }` in `workspaces/e2e.rs`; see BOARD.MD,
    "E2E tests").
  - `archived`: frozen workspace; the board starts no tasks and the running ones return to the queue.
    Archiving doesn't touch `group`, so a restored workspace goes back to its group, under the new name if it was
    renamed meanwhile, or to none if it was dissolved; a group with only archived members reappears with the first
    one restored.
  - `project_enabled`: Project layer on (default off, written only if true); turning it off doesn't
    delete `projects/<workspace_id>.json` (see [PROJECT.MD](PROJECT.MD)).
- `migrations.rs`: step 0 → 1 (`migrate_v0`) on the JSON: brings the historical format into the
  envelope and converts `auto_orchestrate.enabled` → `use_schedule`, `worktree_setup` →
  `repos["."].setup` (if empty), the old `is_default` of the launches → `default_launch`, and
  `builtin:orchestrator` → `bot:intake`; the old fields disappear. Step 2 → 3 (`migrate_v2`) rewrites
  the remaining `default_launch` on the preset ids: `builtin:preset:task-intake` → `bot:intake`,
  `builtin:preset:project-setup` → `bot:setup`, `builtin:preset:skill-wizard` → `bot:skill-wizard`,
  `builtin:preset:<preset>@<agent>` → `bot:<bot>-<agent>`. An earlier app version sees a
  `workspaces.json` v3 as newer and sets it aside (see "Files on disk").
- `store.rs`: `WorkspaceStore` (a `JsonStore<Vec<Workspace>>`). Every change goes through
  `update` / `modify`: applied to a copy, saved, and only then published.
- `validate.rs`, `delivery.rs`, `repo_config.rs`, `e2e.rs`: validation and normalisation of the
  values (typed errors). `settings_patch.rs` (+ `settings_patch/`) applies all-or-nothing the changes
  proposed by the agents (`propose_settings`), with the same validation functions as the UI commands
  (`SettingsPatch::normalized(ws, shared)` / `apply(ws, shared, new_id)`; the automation `Host` trait
  exposes `shared_launch_ids()`). A pending proposal saved before the update with a `default_launch`
  `builtin:preset:*` is remapped on the fly (`launch_migration::current_launch_id`: onto the derived
  Bot if it exists, otherwise the preset's Bot).
- Commands (`commands.rs`, `groups.rs`, `launches.rs`, `explorer.rs`, `location.rs`): `list_workspaces`,
  `add_workspace`, `rename_workspace`, `set_workspace_location`, `reorder_workspaces`, `move_workspace`,
  `set_workspaces_group`, `rename_workspace_group`, `dissolve_workspace_group`,
  `set_workspace_archived`, `remove_workspace`, `set_worker_permission`, `set_workspace_agent`,
  `set_worker_permission_rules`, `set_worker_model`, `set_worker_rules`, `set_delivery`,
  `set_use_schedule`, `set_project_enabled`, `set_repo_config`, `add_launch`, `update_launch`,
  `remove_launch`, `set_default_launch`, `open_workspace_folder` (`explorer.exe`; for WSL the UNC
  path `\\wsl.localhost\<distro>\...`). The commands return the updated `Workspace`; those touching
  delivery, schedule, location, archiving, or removal then alert `AutomationState`, outside the
  workspace lock (the scheduler re-reads them). Those on order and groups return the whole list.
- **Groups** (`groups.rs`): a group is only a name in the optional `group` field of its workspaces
  (`#[serde(default)]`, no migration), for the sidebar and the Home: queue, delivery, settings, and workers
  never read it. It exists while it has members, and there are no subgroups. Names are cleaned (spaces at the
  ends and repeated ones), at most 40 characters, and equal ignoring case; joining an existing group adopts the
  name it already has. Assigning (`set_workspaces_group`), renaming, and dissolving change all the workspaces
  involved, archived ones too, with one `WorkspaceStore::update`; `move_workspace` changes a workspace's group
  and the order together, so a failed save leaves neither half done. Renaming onto another group is refused
  (`GroupExists`) unless `merge` says the user confirmed. Dissolving never removes a workspace.
- `set_workspace_shell(id, shell)` changes the shell after creation, with the `add_workspace` rules
  (`validate::normalize_shell`; empty = default): it applies to terminals opened from now on.
  `open_in_editor(workspace_id, path?)` and `open_in_terminal(workspace_id)` (`open_with.rs`) open
  the folder in VS Code (`code`, in WSL `code --remote wsl+<distro>`) and in the terminal (Windows
  Terminal or the shell in a new console; in WSL `wsl.exe -d <distro> --cd`; on Linux `$TERMINAL`,
  `x-terminal-emulator`, or a known terminal); the command choice is pure and tested for the three
  platforms.
- `add_workspace` validates everything before saving: Windows, the path must exist and be a folder;
  WSL, non-empty distro, absolute path (it also accepts `C:\...` or `\\wsl$\...` converting them),
  and existing folder in the distro; no duplicates for the same `kind + path + distro`; empty name →
  last path segment. The check and the duplicate check are in `location.rs` (`Location::resolve`,
  `ensure_free`).
- `set_workspace_location(id, kind, path, distro)` ("Change folder…" in the ⋯ menu) changes only the
  workspace's `kind`, `path`, and `distro`, with the same verification as `add_workspace`; another
  workspace's location is refused, one's own is accepted without change. Changing `kind` resets the
  `shell` to `None`. It's refused if a task is `running` or still has a worktree
  (`board::relocation_blockers`, whose absolute path points at the old folder): the check and the
  save happen under the registry lock (`AutomationState::with_board_tasks`), so the scheduler doesn't
  start a task meanwhile; then the scheduler realigns. No file is moved; already-open tabs stay where
  they are.

### `pty/` — terminal sessions

- Modules: `mod.rs` (Tauri commands), `registry.rs` (session table and slot reservation), `spawn.rs`
  (folder, per-target command, PTY open), `env.rs` (session variables and `WSLENV`, pure), `io.rs`
  (read and write threads), `exit.rs` (close on exit), `tests.rs`.
- Each frontend tab corresponds to a numbered PTY session (`u32`) held in the `Registry` (limit: 32
  sessions, one PTY per `tab_id`). Limit, tab uniqueness, and insertion happen under the same lock:
  `Reservation` reserves the slot before the spawn and frees itself (drop) if the spawn fails; the
  tab → session index makes `workspace_of_tab` deterministic.
- On exit (`RunEvent::Exit`) `close_all_on_exit` blocks new sessions and terminates the live ones in
  parallel, waiting at most 3 s.
- `pty_spawn(workspace_id, tab_id, cols, rows, cwd?, on_event)` (`tab_id` = the tab's UUID key,
  validated: ASCII alphanumeric/`-`/`_`, max 64):
  - Windows: `powershell.exe` (or the workspace's custom shell; for PowerShell/pwsh with
    `-NoLogo -NoExit -Command` and a small hook that updates the terminal title) with cwd = folder;
    WSL: `wsl.exe -d <distro> --cd <path> [-e <shell>]`;
  - `env_vars` (pure) sets for both `TERM=xterm-256color` + `COLORTERM=truecolor` (without these
    hints many CLIs disable colours; no `FORCE_COLOR`, to respect `NO_COLOR`),
    `CLI_COMPANION_SESSION=<tab_id>` (the agent hooks inherit the variable and so the event binds to
    the tab), `CLI_COMPANION_TOKEN` (the session secret, issued by `AutomationState::issue_credential`
    and revoked when the shell ends), and `CLI_COMPANION_PORT` (the listener's port, if listening;
    without a listener the inherited variable is removed);
  - on WSL the same variables are added to `WSLENV` with the `/u` suffix (`merge_wslenv`: the parent
    process's value is preserved, without duplicates) so they cross the boundary into the distro and,
    via interop, return to the hook's Windows exe. `env_vars` receives the inherited `WSLENV` as an
    argument: the tests don't depend on the shell they run from;
  - optional `cwd` (used by automatic sessions) instead of the workspace folder, validated like it
    (Windows `is_dir`, WSL `wsl_dir_exists`); the folder is rechecked at spawn.
- `pty_write` is async (doesn't run on the main thread): it queues the bytes and, when the input
  contains Enter, alerts `automation::user_input` on a blocking thread (the worker that was waiting
  for the user returns to `running`).
- One read thread per session forwards the chunks to the `Channel<PtyEvent>` passed to `pty_spawn`
  (`{kind:"output", data}`; at close `{kind:"exit"}`): each tab receives only its own output, even
  that before the spawn returns. The UTF-8 decoding is **incremental**: the incomplete bytes of a
  multibyte character stay queued until the next chunk (no `�` on accents/box-drawing).
- Commands: `pty_spawn`, `pty_write`, `pty_resize`, `pty_close`. `pty_close` kills the child process;
  the read thread still sends `exit`, so frontend and backend don't diverge.

### `chat/` — unified chat

- Modules: `model.rs` (DTOs exported with ts-rs: `ChatItem`, `ChatEvent`, `ChatFeatures`,
  `PermissionDecision`…; `ChatCommand` is Rust-only), `limits.rs` (the limits), `normalize.rs`
  (trimming on a character boundary), `state.rs` (`ChatState`: the ordered per-tab list,
  `apply(event) -> events to forward`, pure), `hub.rs` (`ChatHub`: one chat per tab, no `AppHandle`,
  tested with the `FakeIntegration`; `hub/live.rs` is the live conversation of a tab, `hub/afar.rs` who
  drives it from outside the window), `opening.rs` (from a tab to its `ChatContext`), `turns.rs`,
  `terminal_gate.rs`, `dialogs.rs`, `dialog_watch.rs`, `hub/dialogs.rs` (the open dialogs), `sessions.rs` (see
  "Driving a chat from afar"), `startup.rs`, `hub/startup.rs`, and
  `startup_commands.rs` (a start that stops: `chat_startup`, `chat_startup_answer`), `commands.rs` (`chat_open`, `chat_send`, `chat_interrupt`,
  `chat_reply_permission`, `chat_close`), `launch.rs` and `launch_book.rs` (the launch with a support
  process: `chat_stage_launch`, `chat_launch_command`, `prepare_launch`, `release_launch`;
  `LaunchBook` remembers which tabs announced it and which agent prepared them), `tests/`.
- The core doesn't know which agent is behind: it talks to `Capabilities::chat_bridge`
  (`agents/contracts/chat_bridge.rs`). It's declared by Claude Code (hooks and transcript), OpenCode
  (private per-tab server), Codex (private per-tab `app-server`), and Pi (mirror from the extension,
  through the `--chat-bridge` bridge process); see
  [wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md), contract 16 and OpenCode
  section 16. A hook's permission request is held as a card only if the agent's hook can receive the
  decision (`HookEvents::permission_output`): otherwise the card comes from the chat's source.
- The hub never holds the tab-map lock while calling the adapter (`open`, `snapshot`, `send`, `close`
  can block). Reopening the same tab with the same agent reattaches the channel (new `Snapshot`);
  with another agent, or if the source already sent `Closed`, it closes the previous session and
  opens a new one. Closing a chat, the hub sends `Closed` to the frontend (if the source hadn't
  already), so the view knows it's over.

**Driving a chat from afar** (`hub/afar.rs`). The frontend keeps the only event channel of a tab; whoever
writes from outside never takes it.
- *Open sessions* (`sessions.rs`). Titles and states are computed by the frontend, so it publishes the list
  (`stores/openSessions.ts`, `app/openSessions.ts` → `chat_sessions_publish`) whenever it changes. It stays
  in memory, and holds only tabs whose agent has the chat and has been started.
- *Opening.* `open_unattended` opens the chat of a tab that nobody has opened yet and leaves an attached
  channel alone. A frontend that arrives later gets the whole conversation in its `Snapshot`.
- *Waiting for the reply* (`turns.rs`). `send_from_afar` registers a watcher, at most one per tab, and
  returns a `TurnWatch`. The hub updates it before forwarding the same events to the frontend, without I/O
  and without waiting for its reader: a slow or stuck one delays nothing. It finds the sent message by its
  text and not by its id, because ids can change in the `Snapshot` after a reconnection, then gives the
  last text of the turn exactly once. If the chat closes it waits 30 s for it to reopen. Dropping or
  cancelling the watch removes the watcher.
- *Never into a dialog* (`hub/dialogs.rs`, `terminal_gate.rs`, `dialogs.rs`). For some agents
  (`ChatFeatures::types_in_terminal`) a message is keystrokes in the terminal, and its Enter could answer a dialog.
  One check, `ChatHub::enter_terminal`, guards everything the app types: the messages of the chat, those from afar,
  and the changes of model, effort, and mode. It refuses when a dialog is open in the terminal, a request is held,
  or a permission or question card is open. An agent that receives messages another way isn't stopped.
  - *A dialog belongs to a tool call* (`OpenDialogs`). The hooks say which call starts, asks, and ends
    (`HookEvents::call_mark`, `HookEvent::call`: an id and a fingerprint, never the content). The dialog ends only
    with a proof about that call: its end, an answer the app delivered, or its outcome in the history
    (`ChatSession::has_outcome`). The end of the turn, the wait for a message, and the end of the session close
    the rest; the dialogs of a background sub-agent outlive the turn. A key, another tool that ends, text, or time
    prove nothing.
  - *A refusal in the terminal* may fire no hook. After a key with a dialog open, `dialog_watch.rs` looks for the
    outcome in the history a few times, 700 ms apart; so do the opening of the chat and a send about to be refused.
  - *Limits.* A tool approved in the terminal keeps the block until it ends, because its end is the proof. A dialog
    without a call (a form of an MCP server) ends with the turn. The chat says so, and the pane and Stop stay available.
  - `on_permission_request` does the opposite check: it lets a write already started finish (at most 5 s) before the
    agent shows its dialog.
  - A start that waits (`hub/startup.rs`) refuses in the same place, for every agent, and `wait_to_send` refuses at
    once instead of waiting its 20 s. Until the session is ready the hub also refuses an interruption.

### `ipc/` — the agent notification channel

Generic module: it knows nothing about Claude Code. The hooks' stdin format and the block decision
are the integration's `HookEvents` contract (`agents/contracts/hook_events.rs`, implemented in
`agents/claude_code/hook_events.rs`); what to do with them is decided by the core through the
`IpcHandler` trait (implemented by `automation::IpcBridge`), so `ipc` doesn't import `automation`.

- Files: `wire.rs` (protocol types, constants, parsing a line), `client.rs` (`--notify` and
  `rpc_call`), `gate.rs` (pure gate: which events to admit), `server.rs` (listener, connection limit,
  state, Tauri commands). The long tests are in `client/tests.rs` and `server/tests.rs`.
- The coding agents' hooks call this same exe: `cli-companion --notify <event> [<agent>]` (an
  early-return branch in `main.rs`, like `--check-update`).
- `cli-companion --chat-bridge <agent>` (`run_chat_relay`) is the chat bridge process for agents whose
  session comes out of one of their processes that stays alive (an agent's extension launches it as a
  child with stdin/stdout piped). It authenticates like `--notify` (`CLI_COMPANION_SESSION`,
  `CLI_COMPANION_TOKEN`, `CLI_COMPANION_PORT`; outside a tab it exits immediately with 0) and gives
  the `ChatBridge::relay` contract a `ChatUplink`: every frame is a `chat` notification of the tab,
  on its own connection, with the expected answer (4 s). What's said on the channel is decided by the
  agent (wiki, Pi section 15).
- Events (`KNOWN_EVENTS`): `test` (self-test), `session-start`, `session-end`, `finished`,
  `needs-input`, `permission-request`, `question`. Unknown ones (e.g. the old Muse plugins' `stop`) are silently
  ignored with exit 0. The events other than `test` correspond to a `HookEventKind` (`hook_kind`).
- The owning tab comes from the `CLI_COMPANION_SESSION` variable: an event other than `test` without
  it (or with an invalid value) is ignored with exit 0, because the agent's session runs outside
  cli-companion (`should_send(event, tab_id)`, pure). Only a failed send of an event that had to be
  sent gives exit 1.
- `run_notify` is only the wrapper that reads the real environment (`CLI_COMPANION_SESSION`,
  `CLI_COMPANION_TOKEN`, `CLI_COMPANION_PORT`) and looks up the agent's contract in the registry
  (`agents::registry::find(agent)` -> `capabilities().hook_events`); the logic is in `notify_target`,
  which receives tab, token, port, stdin reading, contract, and stdout explicitly. Unknown agent or
  no contract: the event leaves without details and there's never a block output. The tests use only
  `notify_target` with ephemeral ports and a fake contract: the suite also runs from a worker's
  terminal, where those variables are real, and an event started from a test would reach the app on
  the worker's behalf (a `session-end` made its task fail). Protection: notifications and RPC connect
  only from `connect_local`, which in test builds (`cfg(test)`) panics if the port is `DEFAULT_PORT`
  or the one declared in `CLI_COMPANION_PORT`, before connecting; two `should_panic` tests verify it.
- If stdin isn't a terminal (`IsTerminal`) it's read (1 MB cap, only after the decision to send) and
  passed to `HookEvents::normalize(kind, raw)`, which parses it tolerantly to failures and returns a
  neutral `HookEvent` (the agent's session id, `wait` (a neutral wait type `WaitKind`: `Permission`,
  `Idle`, `Question`, `Other`), truncated `message`, `start_source`, `end_reason`,
  `already_continuing`, `background_work`, `transcript_path`, `tool_name`, `tool_summary`). For
  Claude Code the stdin field names (`session_id`, `background_tasks`, `session_crons`,
  `tool_input`…) live only in `agents/claude_code/hook_events.rs`, as does the translation of its
  `notification_type` (`permission_prompt`, `idle_prompt`, `elicitation_dialog`, other) into
  `WaitKind`. The self-test runs the exe with null stdin.
- Payload (one JSON line on TCP `127.0.0.1:<port>`, then the same in the Tauri `agent-event`):
  `{event, agent, tab_id?, agent_session_id?, notification_type?, message?, token?,
  stop_hook_active?, background_work?, source?, reason?, transcript_path?, tool_name?, tool_summary?,
  tool_summary_complete?, question?}`
  (optional fields: old clients stay valid; the names are the protocol's and aren't renamed). `token`
  comes from `CLI_COMPANION_TOKEN` and is the secret of the tab `tab_id`. For `permission-request`
  the message is "Permission requested: <tool> - <summary>", built by the client, and `tool_summary`
  carries only the summary (for the chat card); `tool_summary_complete` is true only when that summary
  is the whole request, and absent means incomplete. `question` (only for the event of the same name) is the
  neutral `QuestionRequest`; it's absent when the request can't be shown in the chat, and it never reaches the
  frontend with the event. `notification_type` carries the `WaitKind` with a
  protocol-chosen name (`permission`, `idle`, `question`, `other`; `NotifyPayload::wait_kind` rereads
  it, an unknown name is no kind): the core never sees an agent's raw values.
- Port: the listener (opened synchronously in `setup`, before any pty) tries `DEFAULT_PORT` (17421);
  if it's taken (another instance) it falls back to a free port and logs it. The listening port
  reaches the terminals in `CLI_COMPANION_PORT` (also in `WSLENV`, only if set); `--notify` and
  `--mcp` read it with `app_port()` (absent or invalid = `DEFAULT_PORT`). The `ipc_status` command
  returns `{port, preferred_port, error}`.
- Gate (`gate.rs`, pure, time injected): an event without a valid `tab_id` and without that tab's
  secret (`IpcHandler::authenticate`) is dropped (it reaches neither the handler nor the frontend);
  the others lose the token; `permission-request` becomes `needs-input` with wait `Permission` and
  `question` becomes `needs-input` with wait `Question`; a
  `needs-input` of wait `Permission` for a tab with a `permission-request` in the last 60 s is a
  duplicate and is dropped (memory limited to 256 tabs). The window restarts when the core releases
  the request (`permission_released`): a chat card can hold it for minutes and the agent's dialog
  appears only after. A blocked or background-work `finished` doesn't reach the frontend
  (`forwards_to_frontend`).
- Connections: one thread per connection, at most `MAX_CONNECTIONS` (32) together; beyond that, the
  connection is dropped with a warning.
- On the same socket two kinds of line travel, distinguished by the `rpc` key:
  - **notify**: the payload above, limit 64 KB. The listener answers with a JSON line, `{}`,
    `{"block":"<reason>"}` or `{"permission":{"behavior":"allow"}}` /
    `{"permission":{"behavior":"deny","message":".."}}` (`PermissionVerdict`, neutral) or
    `{"question":{"kind":"answer","answers":[..]}}` (`QuestionReply`, neutral), written after
    the core (`IpcHandler::hook_event` and, for the two requests, `IpcHandler::permission_request` and
    `IpcHandler::question_request`)
    has processed the hook (best-effort write: a client that already closed isn't an error). Only
    these read the line, with a token (timeout, close, or unreadable answer = exit 0 without output):
    - `--notify finished` (timeout 4 s): if it contains `block` it prints on stdout exactly
      `HookEvents::stop_block_output(reason)` (for Claude Code
      `{"decision":"block","reason":"<reason>"}`, which makes the turn continue);
    - `--notify permission-request` (timeout 290 s, `PERMISSION_REPLY_TIMEOUT`): if it contains
      `permission` it prints `HookEvents::permission_output(decision)` (for Claude Code
      `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":..}}}`, never
      `updatedPermissions`). The core decides only from the chat card (see the Chat) or, when the user
      turned it on and the window isn't in the foreground, from Telegram (see `telegram/`). In every
      other case, at expiry (280 s) or if the client closes the connection it answers without a
      decision and the agent shows its dialog;
    - `--notify question` (timeout 30 min, `QUESTION_REPLY_TIMEOUT`): if it contains `question` it prints
      `HookEvents::question_output(raw, reply)`, bound to the request read from its own stdin. Without a
      reply it prints nothing and the agent shows its dialog.
    Nothing else is ever written on stdout by `--notify`;
  - **RPC**: `{"rpc":1,"token","session","method","params"}`, limit 1 MB, a one-line answer
    `{"ok":true,"result":..}` or `{"ok":false,"error":".."}`. Wrong secret, unknown or invalid
    session (`is_valid_tab_id`) -> `ok:false` with a single message (`invalid session credentials`).
    `IpcHandler::rpc` (-> `automation::handle_rpc` -> `automation::rpc::dispatch`) runs it. The
    `rpc_call(port, line, timeout)` client is used by `mcp.rs`; the request read timeout is 2 s. No
    RPC stays pending: they all answer immediately.
- From WSL the exe runs on the host via interop: the TCP stays local, no cross-VM networking.
- Commands: `test_agent_notify` (self-test via --notify, with a throwaway probe credential and the
  app's port) and `ipc_status`.

### `toast.rs` — clickable notification (Windows)

- `show_agent_notification(tab_id, title, body)`: a toast with `tauri-winrt-notification` (the
  notification plugin doesn't expose the click on desktop). `tab_id` validated with
  `is_valid_tab_id`; the toast's audio is off (the app already sounds).
- AUMID: the `identifier` when installed; from `target\debug|release` it falls back to
  `Toast::POWERSHELL_APP_ID` (like tauri-plugin-notification), so in dev the toast looks like
  PowerShell's but the click works.
- `on_activated`: `unminimize` + `show` + `set_focus` on the `main` window, then the
  `notification-activated` `{tab_id}` event. The frontend applies `focusTab` (layout.ts): workspace,
  active pane, de-maximise. Outside Windows the command errors and `systemNotify.ts` uses the plugin.

### `agents/` — coding-agent plugins

The core doesn't know how an agent works: it offers **contracts** (one per capability) and each
integration implements the ones it needs.

- `mod.rs`: declarations and re-exports (and the documentation on how to add an agent).
  `contracts/` has one file per contract: `integration` (`AgentIntegration`: id, name, detection,
  interactive command, `capabilities()`), `capabilities` (`Capabilities`: one `Option<&dyn …>` field
  per contract, no `Default`, so a new contract forces every integration to decide), `package`
  (`IntegrationPackage`), `hook_events` (`HookEvents`), `session_resume` (`SessionResume`),
  `automation` (`WorkerAutomation`), `worker_permissions` (`WorkerPermissions`), `plugin_skills`
  (`PluginSkills`), `user_skills` (`UserSkills`), `usage_limits` (`UsageLimits`), `session_usage`
  (`SessionUsageReader`), `input_profile` (`InputProfileSource`), `models` (`ModelCatalog`:
  recommended models per tier and a name-validity rule; the core chooses by tier, it names no
  model).
- `registry.rs`: the `INTEGRATIONS` registry, the only point where the core names individual agents;
  the registry only says which agents exist: which are enabled and which is the default (worker and
  preset) is chosen by the user (`integrations.json`: `enablement.rs` pure rules,
  `integrations_store.rs` persistence, `resolve.rs` + `registry::resolve_agent` the only point where
  an agent is chosen for a use, `readiness.rs` how ready an agent × target pair is); until the user
  chooses, only the first entry applies. `detection.rs` detects the targets (Windows + every distro,
  excluding `docker-desktop*`); `package.rs` is the packages' lifecycle (a lock per agent × target);
  `launches.rs` produces the built-in launches of only the enabled integrations
  (`builtin:<agent_id>`); `presets.rs` + `presets/*.md` are the plugin skills used by the Bots;
  `worker_rules.rs` is the validation of the workers' permission rules through the contract.
- `commands.rs`: generic Tauri commands that name no agent: `agent_env_status` (probes every
  agent × target pair in parallel), `agent_profiles`, `agent_usage_limits`, `agent_session_usage`,
  `install_agent_plugin(agent_id, env_key)`, `remove_agent_plugin(agent_id, env_key)`,
  `agent_plugins_outdated`, `agent_plugins_update`, `builtin_launches`.
- Tests: `architecture.rs` (the core names no agent: see the module map), `conformance.rs` (verifies
  on its own every registered integration and every declared contract), `testing.rs` (supports).
- Full guide, with OpenCode as the second reference integration:
  [wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md).
- Adding an agent: a folder `agents/<name>/` implementing `AgentIntegration` + the contracts declared
  in `capabilities()` + a line in `registry.rs` (and one in the two architectural tests). The UI
  (Settings → General → Integrations) groups by agent on its own.
- Plugin skills (presets): `Preset { id, name, skill }` in `presets.rs`, with the SKILL.md in English
  included with `include_str!`. The interactive ones are `task-intake`, `skill-wizard`,
  `project-setup`, and `project-manager` (described below, in [BOARD.MD](BOARD.MD) and, for the
  last, in [PROJECT.MD](PROJECT.MD)); the others are the Bots' worker skills; adding a skill = an
  entry in `PRESETS` + an md file. The package of every integration that declares `plugin-skills`
  (the `PluginSkills` contract, only `skill_path`) ships the skills. There are no more preset quick
  launches: a session guided by a plugin skill only starts as a Bot (`bot:<id>`, see `bots/`).
- Automation (optional): `WorkerAutomation::command(env_kind, &AutomationRequest) ->
  Option<AutomationLaunch>` (`{ command, env }`) builds the command to type into the tab, and the
  environment variables to set on the tab, to start an automatic session; it returns `None` if the
  request isn't safely representable (everything that ends up in a command line is untrusted).
  `AutomationRequest { bootstrap_prompt, permission_mode: PermissionMode (Default | AcceptEdits |
  Plan | Bypass), model, permissions_file }`. Public helper `automation_command(agent_id, env_kind,
  req)`. Claude Code: `claude "<bootstrap>" --permission-mode <m> [--settings "<file>"] --allowedTools
  mcp__plugin_cli-companion-notify_cli-companion [--model <m>]` (the prompt before the flags:
  `--allowedTools` is variadic, so `--settings` precedes it; the file is the workspace's allow/deny
  rules, accepted only if the path is shell-safe; the rule without a tool name enables all the
  server's tools, needed because `acceptEdits` doesn't approve MCP tools). `bypassPermissions` on the
  first interactive start shows a confirmation dialog (skipped with
  `skipDangerousModePermissionPrompt: true` in `~/.claude/settings.json`).
- Input profiles: `InputProfileSource::input_profile() -> InputProfile` (empty if not declared) with
  declarative rules `InputRule { event: InputEvent, env_kind: Option<"windows"|"wsl">, send }`.
  `InputEvent` (kebab-case) is the extension point; today only `ImagePaste`. Claude Code: `ESC v`
  (Alt+V) for wsl and for the local target only if the host is Windows (on Linux Ctrl+V, the default,
  applies). The `agent_profiles` command exposes them (no process); the app loads them at startup and
  `resolveInputOverride(profiles, agentId, envKind, event)` (`lib/agents.ts`) chooses the sequence.
  The tab's agent is `tabAgentId`: the plugin state (`session-start`..`session-end`), otherwise the
  first token of the launch/restore command (`claude`/`claude.exe`). `TerminalView` receives the
  already-resolved sequence (`imagePasteSeq`, via ref) and sends it instead of `Ctrl+V` when the
  clipboard has no text; without a rule the behaviour stays unchanged.
- `claude_code/` (one file per contract):
  - detection: Windows `cmd /c claude --version`; WSL: absolute path via `bash -lc 'command -v claude'`
    (fallback `bash -ic`, last line starting with `/`), then `<abs> --version`; the absolute path
    serves all subsequent commands in the distro. Parsing in tested pure functions.
  - installation: a local marketplace generated in `<app_data>/agent-plugins/claude-code/<env>/`
    (`cli-companion-local`, the `cli-companion-notify` plugin), hooks in exec form (`command` = the
    current exe with straight slashes, or `/mnt/c/...` on WSL; `args` = `["--notify", event,
    "claude-code"]`, `timeout` 10): `SessionStart` -> `session-start`, `Stop` -> `finished`,
    `SessionEnd` -> `session-end`, `Notification` (matcher
    `permission_prompt|idle_prompt|elicitation_dialog`) -> `needs-input`. `PermissionRequest` (no
    matcher, `timeout` 300: with the tab's Chat in view the app may hold it as an Allow / Deny card
    and the hook prints the decision; otherwise no output, exit 0, and the normal dialog shows) ->
    `permission-request`: stdin `tool_name` + `tool_input` are summarised (Bash command / file path /
    URL, max 200 chars) into `Permission requested: Bash — <command>`; the backend turns it into a
    `needs-input` (wait kind `Permission`) carrying that text, and drops the generic permission
    Notification that follows for the same tab within 60 s (no duplicate event/sound). The hook fires
    only when a prompt is actually shown (not in bypass, not when a rule already allows). The questions
    to the user have their own hook (`timeout` 1810) -> `question`: a second `PreToolUse` group with the
    matcher `AskUserQuestion|ExitPlanMode`, so no other tool ever waits for it, and `Elicitation` for the
    forms of the MCP servers. `claude_code/questions.rs` translates them: an answered question returns
    `permissionDecision: allow` with the answers in `updatedInput`, an approved plan `allow`, a plan to
    revise `deny` with the note as the reason, a form its `action` and `content`. The user's "deny" and
    "ask" rules still apply after the hook, and the output refers only to the call that asked. A form with
    a schema that isn't flat or a request that opens a URL stays in the terminal. The plugin
    also contains a `.mcp.json` with the `cli-companion` server (`command` = exe as above, `args` =
    `["--mcp"]`) and one skill per preset of `agents/presets.rs` (`Preset { id, name, skill }`):
    `skills/<id>/SKILL.md`, source `agents/presets/<id>.md` included with `include_str!` and
    normalised to LF, in English, invocable as `/cli-companion-notify:<id>`. Among the presets:
    `task-intake` (the Intake agent's method: see [BOARD.MD](BOARD.MD)), `skill-wizard` (interviews
    the user and creates a global skill with the MCP tools `save_skill`, `list_skills`,
    `delete_skill`; user skills are stored in `<app data>/user-skills` and synchronised as a
    destination in `~/.claude/skills`, where managed folders carry the `.cli-companion-managed`
    marker) and `project-setup` (explores the repository, reads the configuration with
    `get_workspace_settings` and proposes it with `propose_settings`: see [BOARD.MD](BOARD.MD)) and
    `project-manager` (manages the Project with `get_project` and `propose_project_changes` and turns
    its goals into tasks: see [PROJECT.MD](PROJECT.MD), "Project Manager Bot");
    the plugin also ships the sub-agent `agents/explorer.md` (source `agents/claude_code/explorer.md`,
    LF): a read-only explorer on Haiku (`tools: Read, Grep, Glob`, no Bash on purpose), which the
    workers start with the Agent tool through the `ExplorationDelegation` contract (see
    [BOARD.MD](BOARD.MD)); adding a preset = an entry in `PRESETS` + an md file. The `orchestrate`
    and `workflow` skills no longer exist: at every installation `remove_obsolete_skills` removes
    from `skills/` the folders that aren't presets. Steps: `plugin validate`, best-effort cleanup,
    `plugin marketplace add`, `plugin install --scope user`. The plugin version
    (`<release>-h<hash>`) derives from the hooks + `.mcp.json` + the preset skills + the explorer
    text (Claude cache per version: moved exe or changed skill = new version; plugins with a version
    different from the expected one are reported by `agent_plugins_outdated` and reinstalled by
    `agent_plugins_update`). The folder is loaded in place and must stay on disk.
  - installed state: `claude plugin list --json` contains `id` ==
    `cli-companion-notify@cli-companion-local` (array or object with `plugins`).
  - removal: `plugin uninstall` + `marketplace remove` + the generated folder.
- `opencode/` (OpenCode 2.x, one file per contract plus `plugin.ts`, `plugin.rs`, `config_dir.rs`,
  `mode_rules.rs`, `version.rs`): the second real integration, written without `if` in the core.
  Details and proofs in [wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md).
  - detection: `opencode --version` (`opencode v2.0.30`); on WSL the absolute path with
    `resolve_wsl_command_cached` (the Windows shim in WSL's `PATH` is discarded). Only 2.x: `detect`
    shows any version, `install` refuses the others (v2 has another plugin API and config format).
  - `--standalone` everywhere: normally the TUI talks to a shared per-user service, whose environment
    is that of whoever started it, so the plugins and the MCP server don't see the tab's
    `CLI_COMPANION_*`. With `--standalone` the server is private, a child of the TUI, and inherits
    them. Interactive `opencode --standalone`; resume `{command} --standalone --session {id}` (it also
    removes `--standalone`, `--session/-s`, `--continue/-c`, `--fork`). The plugin is inert without
    `CLI_COMPANION_SESSION` or with `--service` in argv. A hand-typed `opencode` works without
    notifications or MCP.
  - package: our folder, `<config>/plugins/cli-companion-notify/` (`<config>` from
    `opencode debug paths`, `XDG_CONFIG_HOME` respected), with `index.ts` and
    `skills/<preset>/SKILL.md`; no user file touched and no merge into `opencode.json`. The plugin
    registers at runtime the MCP server `cli-companion` (`ctx.mcp.transform`) and the skills
    (`ctx.skill.transform`). A fixed header line in `index.ts` as a marker; a same-named folder
    without the marker is refused; `uninstall` removes only ours. Copy in `plugin_root` with
    `destination.txt`. `version` = `<release>-h<fnv32>` (helper shared with Claude Code).
  - events: the plugin listens to `ctx.event.subscribe` (it filters on its own: the `types` filter
    doesn't work in 2.0.30) and runs `<exe> --notify <event> opencode` with our own JSON stdin
    (`session_id`, `source`, `continuing`, `wait`, `message`, `tool`, `summary`, `reason`).
    `session.created` (or the first event of a never-seen session, `resume`) → `session-start`;
    `session.execution.succeeded` → `finished`; `permission.asked` → `permission-request` +
    `needs-input` (permission); `form.created` → `needs-input` (question); `session.execution.failed`
    → `needs-input` (other); `session.deleted` → `session-end`. Subagents (with `parentID`) ignored.
    End-of-turn block: `{"continue":"<reason>"}` on stdout, read by the plugin which calls
    `ctx.session.prompt`.
  - automation: `opencode run` exits at the first end of turn, so the workers use the TUI:
    `opencode --standalone --prompt "<bootstrap>" [--auto]` (`--auto` only for `Bypass`). The TUI has
    no `--model` nor `--agent`: model, `default_agent` (`plan`/`build`), and the mode rules
    (`mode_rules.rs`) go into `OPENCODE_CONFIG_CONTENT`, the workspace rules in the `OPENCODE_CONFIG`
    file (`agents.build/plan.permissions`, after the top-level rules: the last matching one wins, so
    they beat the mode ones; with `--auto` the `deny` still apply). The MCP server is usable without
    prompts with `cli-companion_*` and `execute` in `allow` (the model calls it from "Code Mode").
  - permissions: syntax `action(resource)` or `action`; `prepare` writes
    `<app data>/worker-permissions/opencode/<ws>.json`.
  - presets: skills registered by the plugin, started with `--prompt "Use the skill tool to load the
    skill <id>, ..."`.
  - user skills in `<config>/skills`; models `provider/model` (`is_valid` = `valid_model_shape` +
    valid provider), recommended `opencode/gpt-5.4-mini`, `opencode/gpt-5.5`, `opencode/big-pickle`,
    no default.
  - not declared: `usage_limits`, `session_usage` (sessions in SQLite, no transcript),
    `input_profile`.
  - known limits: closing the TUI doesn't emit `session-end` (it stays `running` until the tab is
    closed); only 2.x; WSL covered only by unit tests.
- `pi_agent/` (Pi, pi coding agent 1.x, id `pi-agent`: an id `pi` would appear inside `api`, `pipe`…
  and would fail the core's architectural test). One file per contract plus `extension.ts`,
  `extension.rs`, `agent_dir.rs`, `version.rs`. Details in
  [wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md).
  - detection: `pi --version` (`1.6.0`); `install` accepts only 1.x.
  - agent folder: `PI_CODING_AGENT_DIR` (with `~` expanded) or `~/.pi/agent`; on WSL read from
    `bash -lc` and translated with `wsl_to_windows_path`.
  - package: `<agent>/extensions/cli-companion-notify/` with `index.ts` and
    `skills/<preset>/SKILL.md`, discovered by Pi without touching `settings.json`. A header line as a
    marker, someone else's folder refused, copy in `plugin_root` with `destination.txt`, `version` =
    fnv32 of the files. The extension is inert without `CLI_COMPANION_SESSION`; otherwise it
    registers the MCP server (`pi.registerMcpServer`, `exposure: "direct"`) and the skills
    (`resources_discover`).
  - Headroom (`proxy_routing.rs`): Pi reads no variable for the endpoint; the contract passes the
    extension `COMPANION_PROXY_URL` and `COMPANION_PROXY_OPENAI_UPSTREAM`, and at `session_start` the
    extension redirects with `pi.registerProvider(name, { baseUrl })` the Anthropic providers
    (`https://api.anthropic.com`) and the OpenAI ones whose `baseUrl` matches the upstream (also from
    `models.json`; the `baseUrl` becomes proxy `+ /v1`).
  - events: `session_start` → `session-start`; `agent_before_settle` with `outcome: "completed"` →
    `finished`, another outcome → `needs-input` (other); `ui_prompt_start` → `needs-input` (question);
    `session_shutdown` → `session-end`. Pi's `source`/`reason` normalised for the core: `new` →
    `clear`; `resume`, `fork`, `reload` → `resume`. End-of-turn block: `{"continue":"<reason>"}`, the
    extension sends it with `pi.sendUserMessage(..., {deliverAs: "followUp"})` and returns
    `{continue: true}`.
  - automation and launch: `pi [--model m] [--thinking x] [--tools read,grep,find,ls] "<bootstrap>"`
    (`--tools` only in Plan: it's an allowlist that keeps the MCP tools); Bot
    `pi [...] [--append-system-prompt "<instructions>"] ["/skill:<name>"]`. Resume `{command}
    --session {id}` (removes `-c`, `-r`, `--session`, `--session-id`, `--fork`, `--no-session`).
  - usage: JSONL v3 transcript, sum of the `usage` of `assistant` messages (incremental reading with
    an offset cache).
  - models `provider/model` without `:` (the thinking level is the effort), none suggested; effort
    Low…Max → `--thinking low…max`; user skills in `<agent>/skills`.
  - not declared: `worker_permissions` (Pi has no permissions: outside Plan the workers have no
    limits), `usage_limits`, `input_profile`. The core's only change: conformance checks the
    permissions file only for those declaring `worker_permissions`.
- `codex/` (Codex CLI 0.x, id `codex`): one file per contract plus `package.rs` (the
  `cli-companion.config.toml` profile with the MCP server and four hooks, skills). Chat (`chat/`,
  Codex 0.178 or later, wiki: integration n. 4): one `codex app-server` per tab
  (`--listen ws://127.0.0.1:<port> --ws-auth capability-token --ws-token-sha256 <digest>`, started by
  a separate thread), the TUI with `--remote ... --remote-auth-token-env`, the chat as a second
  JSON-RPC client over a hand-written WebSocket client (`ws.rs`, `rpc.rs`). The token is only in
  memory and in the tab shell's environment; the server receives MCP and hooks with `-c` and the
  hooks start thanks to `hooks.state` (fingerprint read by a probe, `trust.rs`). Model, reasoning,
  and mode are changed with an open session via `thread/settings/update`; the models come from
  `model/list`.
- Core extensions born from OpenCode: (1) **`AutomationLaunch { command, env }`**:
  `WorkerAutomation::command` also returns environment variables, validated by `is_valid_env_name` /
  `is_valid_env_value` / `first_invalid_env_name` (name `[A-Z_][A-Z0-9_]{0,63}`, reserved
  `CLI_COMPANION_*`, `WSLENV`, `PATH`, `TERM`, `COLORTERM`; value ≤ 32 KiB without control
  characters; no duplicates; `automation_command` refuses invalid ones). The backend prepares them
  for the worker's tab (`pty/staged_env.rs`, inside `PtyState`, consumed once by `pty_spawn`,
  discarded on worker close) and `pty/env.rs` adds them to `WSLENV` with `/u`: on the tab the shell
  starts with the right environment, in PowerShell, cmd, and bash, without shell syntax. (2)
  **`validate::valid_model_shape`** (and `MODEL_SHAPE_PATTERN`): the generic shape of a model admits
  `/` and `:`; the real rule is the agent's `ModelCatalog::is_valid`.

### Integrations: state, resolver, and readiness

The registry says which agents **exist**; which are **in use** and which agent serves a use are
decided by three separate pieces, all in `agents/`. The user vocabulary is in the
[README](../README.md), "Coding-agent integrations".

- **State** (`enablement.rs` pure, `integrations_store.rs` persistence). `IntegrationsState {
  enabled, default_agent }` lives in `integrations.json` (`JsonFile` with `adopt_envelope`, see
  `store/`) and is a process state, not a Tauri `State`: points without `AppHandle` also read it
  (board sanitisation, worker rules, launches). `view` always brings it back to the invariants: only
  registered ids, in registry order and without duplicates, at least one enabled integration
  (otherwise the registry's first), the default among the enabled (otherwise the first enabled).
  `normalize_loaded` runs once at startup (`load_integrations`, before workspaces and boards):
  discards unknown ids with a log warning and, if nothing remains (missing or corrupt file), enables
  the integrations with a package already installed somewhere (`package::installed_somewhere`),
  otherwise the first; then saves. `set_enabled` refuses to turn off the last enabled and the
  default; `set_default` requires an enabled integration. The Tauri commands are `integrations_list`
  (each integration with declared contracts, models, default model, and, per environment, the
  detected state and `Readiness`), `set_integration_enabled`, `set_default_integration`; each change
  emits `integrations-changed` with the new state.
- **Resolver** (`resolve.rs` pure + `registry::resolve_agent`). The only point where an agent is
  chosen for a use: `resolve_agent(explicit, workspace_agent, AgentUse)` takes the first `Some`
  among `explicit` (the task's or the Bot's agent), `workspace_agent` (`Workspace.agent`), and the
  global default. `AgentUse::Worker` (the only use) requires the `automation` contract; the global
  default must declare it like the others. A present but unusable choice is an `AgentUnavailable`
  (`Unknown`, `Disabled`, `MissingContract`), never a fallback to another agent; the text is in
  English because it reaches the model via RPC ("<name> is disabled: enable it in the integrations
  settings", "<name> does not support automated sessions", "unknown agent: <id>"). `registry::find`
  instead searches **all** integrations, even disabled: it serves the hooks, rules, and commands of
  an agent whose package is still installed, and doesn't replace `resolve_agent` for choosing. Who
  resolves: the board (`board/agent.rs`, `resolve_spec_agent`, at proposal, acceptance, creation, and
  update of a task), `workspaces/validate.rs` (`normalize_workspace_agent`, for `Workspace.agent`),
  `registry::automation_command` (the worker launch command, `AgentUse::Worker`).
- **Models** (`models.rs`). The core reasons by tier: `model_is_valid(integration, name)` uses
  `ModelCatalog::is_valid` if the integration declares `models`, otherwise the safe shape of
  `validate::valid_model`; `tier_models` gives the first recommended of `Standard` and `Strong` and
  is what ends up in the MCP tools' `model` field descriptions. No model name outside the
  integration's folder.
- **Readiness** (`readiness.rs`). `Readiness` = `Ready | NotFound | NotInstalled | Outdated |
  Disabled`, decided by `classify` with this precedence: not enabled, agent not found in the target,
  package missing, package of a version different from the expected one (only if the integration
  declares `package`), ready. A disabled integration answers `Disabled` without detecting anything.
  The probe (`probe`: detection + package version) launches processes, so it stays off the main
  thread and goes through a 30 s cache per agent × target pair, cleared before and after every
  package operation (install, update, remove). `agent_readiness(app, id, target)` is the version for
  those who only have the id (automation).

**Built-in launches** (`agents/launches.rs`). `builtin_launch_list()` (the `builtin_launches` Tauri
command, no arguments) produces a single interactive `builtin:<agent_id>` entry per enabled
integration (`BuiltinLaunch` no longer has the `preset` and `follows_workspace_agent` fields). The
sessions guided by a plugin skill (Task Intake, Skill Wizard, Project Setup, Project Manager) only
start as a Bot (`bot:<id>`, `bots/launches.rs`), which carries agent, model, effort, and skill in the
configuration (`bots.json`); a Bot with a plugin skill requires an agent that declares
`plugin-skills` (`bots/resolve.rs` warns "does not ship the plugin skills"). All the built-in entries
carry `restore_command` (the tab resumes the conversation, it doesn't relaunch the skill). A saved id
(default launch, tab) pointing at a disabled integration isn't deleted: the launch starts as a shell
with a warning.

**Starting a task with the agent.**

1. The task's agent is always set: `resolve_spec_agent` resolves it at creation (task → workspace →
   global) and also checks the model with `model_is_valid`; it doesn't change if the defaults change
   later.
2. The scheduler (pure) doesn't consider a queued task whose agent is in the workspace's *gate*
   (`board/agent_gate.rs`, `AgentGate`) a candidate: agents not `Ready` or still being checked. The
   task doesn't fail and doesn't take a slot; the view exposes `agent_unavailable { agent, reason }`.
3. The gate's readiness never blocks under the registry lock: `automation/agent_probe.rs` remembers
   the last known value per target × agent, renews it on a blocking thread after 15 s and, if it
   changes, re-evaluates the boards (`recheck_agents`), as at every timer round.
4. At start (`automation/worktrees/start.rs`) `AutomationRequest.effort` is `task.effort` (an
   unsupported level is discarded with a note on the task) and, if the task has a skill, `get_task`
   has the worker load it first (a missing user skill blocks the start with a note). The model is
   `task.model`, then `Workspace.worker_agents[<agent>].model`, then the agent's catalogue default
   (`None` = no model passed); the allow/deny rules are those of `worker_agents[<agent>]`, prepared by
   the *same agent's* `WorkerPermissions` contract (`worker_permissions_file`), and the command comes
   from `automation_command(the task's agent, …)`. The same contract also receives the folders the
   worker reads without prompts (`readable`). Today it's empty (`TauriHost` passes `&[]`): until 0.31
   there was the Agents HUB attachments folder; reading the session's attachments arrives with the
   chat (phase 4 of [design/piano-ui-essenziale.html](design/piano-ui-essenziale.html)). For each
   folder the contract grants read-only: Claude Code `Read(//<folder>/**)` among the allowed and
   `Edit(//<folder>/**)` among the denied of the `--settings` file (POSIX form `/c/...` on Windows,
   `/mnt/c/...` in WSL; not `--add-dir`, which would also allow modifying and loads the folder's
   config); OpenCode `external_directory(<folder>/*)` allowed before and `edit(<folder>/*)` denied
   after all the rules. A folder not safely expressible (wildcards, path not on a drive) is skipped
   with a log warning.
5. The worker is born with the task's `agent_id`; the rest (hooks, `get_task`, `complete_task`)
   doesn't depend on the agent.

### `board/` — the queue's model, lifecycle, and scheduler

Schema 6 stores standby and global rank. See [Global queue](BOARD.MD#global-queue) for ordering,
migration and scheduling details. Settings → App → Hours selects per-project or global scheduling.
Home exposes the global queue. Standby tasks wait for explicit release in either mode.

**Pure** part: no I/O, no `AppHandle`, time injected. Every workspace has a `Board` (a queue of
`Task`s with dependencies, pending task and settings proposals); the integration with workers, git,
and disk is in `automation/`. The contract with the frontend and the MCP tools is
[BOARD.MD](BOARD.MD). Files:

| File | Contents |
|---|---|
| `model.rs` | `Board`, `Task`, `Proposal`, `TaskStatus` (`queued|standby|running|done|failed`), `WorktreeInfo`, constants (limits, standard notes) |
| `state.rs` | `TaskState`: `Queued`, `Running(Run)` with phase `Preparing` (the app prepares worktree and setup, no worker) or `Live` (the worker's tab and its activity), `Done(Finished)`, `Failed { finished, cause }` |
| `lifecycle.rs`, `lifecycle/` | **the only place that writes the task state**: `TaskEvent` applied with `Task::apply`; `actions.rs` has the `permits(state, operation)` table and `TaskAction`; `ops.rs` the `Board` methods (stop, retry, mark as done, workspace archiving) |
| `queue.rs`, `cascade.rs` | specs, proposals (accept/discard), edit, reorder, deletion also cascading (reverse-dependency index) |
| `spec.rs` | `TaskSpec`/`TaskPatch`, ids (also generated from the title), repository, dependency graph, proposal parsing and limits |
| `scheduler.rs`, `scheduler/tests.rs` | `schedule(board, ctx)`: which tasks to start now (pure function) |
| `agent.rs`, `agent_gate.rs` | `resolve_spec_agent` (a spec's agent and model, via `registry::resolve_agent`) and `AgentGate`/`AgentUnavailableView` (the queued tasks with a not-ready agent, which the scheduler skips and the view explains) |
| `view.rs` | `BoardView` / `TaskView` for the frontend (`waiting_on`, `attention`, `allowed_actions`, `can_edit`, `can_reorder`, `cascade`, `limits`) and the compact `list_tasks` rows |
| `worker.rs` | `WorkerStatus`/`WorkerActivity`/`WorkerEnd` and the pure transition table applied to hooks and delivery signals |
| `phase.rs` | `TaskPhase` (Prepare, Work, Verify, Deliver): the phase of a `running` task derived for the view (`TaskView.phase`) |
| `report.rs`, `review.rs`, `e2e.rs` | `TaskReport`, review tasks (verdict, reviewed tasks), E2E types, and `check_gate` (the delivery block) |
| `plan.rs` | planning-task rules (`kind: "plan"`): a kind reserved to the app, no `e2e`, a report without delivery, `TaskKind::isolated` |
| `settings.rs` | settings proposals (`SettingsProposal`) |
| `texts.rs`, `texts/`, `prompts/*.md` | instructions, environment, and delivery steps given to the worker; engineering standard and the reviewer's and planner's instructions (English, `include_str!`). `texts/pr.rs`: PR steps common to worktree and in place |
| `persist.rs`, `legacy.rs`, `legacy_settings.rs`, `legacy_goals.rs` (steps 2→3 and 3→4), `recovery.rs`, `archive.rs` | on-disk format (envelope, migrations, archive lines), file migrations (v0.11, per-agent settings), recovery after a restart, selection of the tasks to archive |

- **Scheduler.** `schedule` does nothing with the queue paused or the gate closed (workspace
  archived, or with active windows and outside the window); it chooses the `queued` with all
  dependencies `done`, in array order. In parallel mode (`pr`/`local_merge` with `parallel`) up to
  `max_parallel` running, otherwise one per repository, in any case within `max_parallel` (a `plan`
  task, in its worktree, doesn't occupy the repository). It also skips the tasks whose agent is in
  the context's `AgentGate` (not ready in the workspace's target): they stay `queued` and take no
  slot (see "Integrations: state, resolver, and readiness").
- **Actions.** `permits` is the only table of what can be done to a task per state; the operation
  guards, the error messages, and the view's `allowed_actions` use it (BOARD.MD, "Allowed actions").
- **Persistence.** `<app_data>/boards/<workspace_id>.json` on `store/` (`board_store`, one `JsonFile`
  per workspace; `BOARD_MIGRATIONS`, today four steps: `v0_to_v1`, `v1_to_v2`, `v2_to_v3`,
  `v3_to_v4`, which removes goals, `deliver` tasks, and their fields). On load `Board::from_json`
  migrates, applies `sanitize` (`max_parallel` limits, one agent per task) and `recover_after_restart`
  (the `running` become `failed`). Archive of the concluded: `MAX_FINISHED_KEPT` = 200, the older go
  to `boards/archive/<workspace_id>.jsonl`. All described in BOARD.MD ("Files on disk" and "Archive
  of concluded tasks").

### `automation/` — Tasks Manager: queue, scheduler, and workers

Every workspace has a task queue; the app runs it with a deterministic scheduler and one worker
(an automatic-marked PTY tab) per task. The worker delivers on its own and reports with
`complete_task`; Intake (a normal session) proposes tasks. Full contract (data model, delivery,
scheduler, tools, UI): [BOARD.MD](BOARD.MD). Layered structure, in `automation/`:

- `mod.rs`: the module's API and the Tauri commands' re-export (`commands.rs`); `bridge.rs`: entry
  points from the real app (authenticated RPC, hook events, start and close).
- `registry.rs`: `Registry`, the **pure** core (no `AppHandle`, time injected): workers (`get_task`,
  `complete_task`), boards, and the `Effect`s to run. Cap of 256 tracked workers.
- `worker.rs`: worker types and the hook state machine (activity, blocked Stop, session end, tab
  close).
- `auth.rs`: a per-session secret (CSPRNG) issued at every terminal open, bound to the tab id and
  revoked at shell end; every RPC and hook event verifies the pair.
- `roles.rs`: the single role → RPC methods table, used by the dispatch (`rpc.rs`) and the MCP tool
  list (a test verifies they match).
- `state.rs`: `AutomationState { Mutex<Registry> }` (managed state). `run` mutates under lock,
  schedules the touched boards (`flush_boards`), and applies the effects **outside** the lock;
  publication ordered by `rev` (the `board-update` event + a coalesced save, max 1/s).
- `host.rs`: the `Host` trait (Tauri events, git, files, timers, workspace) and `TauriHost`; tests use
  a fake host with inline timers.
- `boards.rs`: the part of `Registry` that holds the boards (proposals, task changes, scheduler).
  `boards/lifecycle.rs`: task start, start watchdog, workspace archiving, and cleanup in the
  `Registry`. `boards/commands.rs`: the UI's Tauri command logic. `boards/session.rs`: the sessions'
  MCP tools (Intake, reviewer, and planner).
- `worktrees.rs`: shared git types and helpers (paths, `git`, repository check) and board files.
  `worktrees/start.rs`: starting a task (base, `git fetch`, worktree, setup, spawn);
  `start/setup.rs`: the just-created worktree's hook. `worktrees/cleanup.rs`: cleanup on delivery.
  `worktrees/real.rs`: git's real side (120 s timeout, WSL via `wsl.exe -e`, always through
  `process.rs`), repository detection, exclusion files. `worktrees/reconcile.rs`: worktree
  realignment with the boards (leftover `done` tasks, orphan `task/*` worktrees) at startup and every
  5 minutes, from the scheduler tick. `hooks.rs`: setup and cleanup per repository (`RepoConfig`),
  plus reading and deleting text files in the workspace's environment (`Host::read_text_file`/
  `remove_file`). `check_e2e_configured` (in `worktrees.rs`) refuses an `e2e` task without the
  repository's E2E configuration.
- `process.rs`: the automation's process runner (git, the `setup`/`cleanup` hooks, E2E): limited
  output (last 64 KiB per stream, read by threads), timeout, and cancellation (`CancelFlag`) killing
  the **whole process tree**: `taskkill /T /F` on Windows, in WSL also the Linux processes marked with
  `CLI_COMPANION_RUN` in the environment (`wsl.exe` doesn't carry them with it).
- `e2e.rs` + `e2e/`: the E2E tests run by the app, contract in BOARD.MD, "E2E tests". `job`
  (background execution via `Host::defer`, never under the registry lock), `verdict` + `junit`
  (outcome and parser, pure), `runs` (`E2eRuns`: one run per folder, reserved ports, latest manual
  outcomes), `tools` (`run_e2e`, `get_e2e_result`), `manual` (Tauri commands). `complete_task`'s
  block is pure (`board/e2e.rs`, `check_gate`); the code fingerprint (git) is computed before taking
  the lock and `Effect::CancelE2e` cancels the runs outside the lock. **Lock order**: the `E2eRuns`
  mutex is a **leaf**: it's never taken with `AutomationState::inner` in hand and under it no other
  lock is taken; the `get_e2e_result` wait happens outside the mutex, on a per-run `Condvar`.
- `rpc.rs`: `dispatch` authenticates the request (tab id + secret), resolves the caller's role, and
  dispatches the methods the `roles.rs` table allows (`Method::roles`, an exhaustive `match`: adding
  a method forces you to decide who may call it):

  | Method | Worker | Reviewer | Planner | Session |
  |---|:-:|:-:|:-:|:-:|
  | `whoami` (handshake, not a tool) | yes | yes | yes | yes |
  | `get_task`, `complete_task` | yes | yes | yes | no |
  | `ask_user` | yes | no | yes | no |
  | `run_e2e`, `get_e2e_result` | yes | yes | no | no |
  | `propose_tasks` | no | yes | yes | yes |
  | `get_task_details` | no | yes | yes | yes |
  | `list_tasks` | no | yes | yes | yes |
  | `get_workspace_settings` | no | yes | yes | yes |
  | `update_task`, `delete_task`, `get_proposal`, `update_proposal`, `discard_proposal`, `propose_settings` | no | no | no | yes |
  | `save_skill`, `list_skills`, `delete_skill` | no | no | no | yes |
  | `get_project`, `propose_project_changes` (only with the Project on) | no | no | no | yes |

  The role comes from the tab: the worker of a `work` task is `worker`, of a `review` task
  `reviewer`, of a `plan` task `planner`, every other cli-companion tab (Intake included, workspace =
  the tab's) is `session`. An archived workspace's tab is frozen. A method can sit behind a switch
  (`Method::gate`, `Gate::Project`): `get_project` and `propose_project_changes` require the Project
  enabled in the tab's workspace. `whoami` reports `project` only when on; the MCP server turns it
  into the `Gates` and without the switch the tool isn't even listed (contracts in BOARD.MD, "Ask the
  user", and in PROJECT.MD, "MCP tools"). `project.rs`: the Project's tools, the tasks with a `goal`
  seen by the project (`task_links`), the check of the tasks' goal (`check_task_goals`, at proposal,
  acceptance, creation, and edit), the outcome of concluded or marked-done tasks toward the project
  (`Registry::record_outcome`, `Registry::record_marked_done`, `record_outcome`), and the `goal` block
  of `get_task` (`add_goal_brief`). `settings.rs`: the patch validated in
  `workspaces/settings_patch.rs`, proposals in `board/settings.rs`. `review.rs` has what the reviewer
  reads in `get_task`; `planner.rs` the planning task (creation from the app with `create_plan_task`,
  `get_task` and the planner's tools, single proposal); `skills.rs` the user-skill tools (the
  file logic is in `user_skills`).
- `board_files.rs`: the boards on disk (`<app data>/boards/<workspace>.json`) and their `.jsonl`
  archive; one `JsonFile` per workspace that lives for the whole execution, so the protection against
  rewriting an unreadable file also applies to later saves.
- `auto.rs`: time windows and standby (below).
- `agent_session.rs`: the worker ↔ agent-session binding and reopening after a `session-end` (below).

Worker states: `starting` -> `running` (`get_task`) -> `completed` | `failed` (`complete_task`) ->
`closed` (tab closed). In between, from the `--notify` hooks (only with a valid secret):
`needs_input` (the needs-input hook, except the `Idle` wait), `background`, `idle`, and
`awaiting_answer`. `Registry::on_hook` on `finished`: with `background_work > 0` -> `background`;
with a pending question (`ask_user`) -> `awaiting_answer`, without blocking the Stop; otherwise, with
`stop_hook_active != true`, a `block` answer with `STOP_BLOCK_REASON` (the English reminder); with
`stop_hook_active == true` -> `idle`. `needs_input` and `idle` = "needs attention" and send the
notification. `awaiting_answer` (worker stopped after `ask_user`) does **not** require attention like
a permission: the notification is "<title> has a question" (kind `question`) and the user answers in
the worker's session. No hook signals the user's answer: `pty_write` alerts the backend when Enter is
pressed in a waiting worker's terminal (`Registry::user_input`) and the worker returns to `running`;
in `awaiting_answer` Enter also closes the question, without text. A permission requested during the
question leads to `needs_input`: there Enter approves the permission and the question stays open.

The question closes by itself when the user answers in the worker's terminal
(`close_question_answered_in_terminal` in `automation/questions.rs`). The user can also answer from the
worker's chat, from the chat that proposed the task, from "Waiting for you", and from Telegram: all of them use
`automation/answer.rs`, which writes the answer in the worker's terminal (see [BOARD.MD](BOARD.MD), "Answering a
question"). `ask_user` doesn't depend on any switch.

Agent session (`agent_session.rs`). A secondary process started by the worker (a child `claude`, a
subagent) inherits `CLI_COMPANION_SESSION` and the plugin hooks: its events arrive with the worker's
tab but with another `session_id`. The worker binds to itself (`AgentSession`) the first
`agent_session_id` it sees (normally from its `session-start`). Events with a different id
(`session-end`, `finished`, `needs-input`, …) are ignored: no failure, no Stop reminder, no
attention. A `session-start` with another id rebinds the worker only if `source` is `clear`,
`resume`, or `compact` (the same user session continuing); `startup` or `fork` of another id are
secondary processes. A `session-end` of the bound session with `reason` `clear` or `resume` doesn't
close the worker: the agent continues in the same process with a new session (which then rebinds with
its `session-start`). Events without id: admitted until the worker is bound (old plugins, unchanged
behaviour), foreign after the binding, for all events. Every Claude Code hook (`SessionStart`,
`Stop`, `SessionEnd`, `Notification`, `PermissionRequest`) carries `session_id` in stdin, so an event
without id next to a bound id doesn't come from the worker (e.g. a `--notify` run by hand or by a
test in its terminal); extending the rule to `finished` and `needs-input` avoids Stop reminders and
false attention states. An ignored `session-end` leaves a trace in the task's note (`ignored a
session-end: ...`, with the foreign id, `it carried no agent session id`, or the `reason`).

Reopening. If a `session-end` still closed the worker (state `closed`, task `failed` with the note
`the session ended without a complete_task report`) but its tab is still open, that worker's
`complete_task` reopens the task (`Board::reopen_failed`: only if it's still `failed` with that note
and the worker's same `attempts`, i.e. no retry took it over), then concludes it as always with the
report (`done`/`failed`, cleanup, tab close). The note becomes `reopened: ...`. Tab really closed
(`tab_closed`) or task taken over by a retry: `the session is closed`. The already-fired `failed`
notification isn't withdrawn; after reopening the normal rule applies (notification only if the
report is `failed`, none for `done`).

System notifications: the `task-notify` event `{workspace_id, task_id, tab_id?, kind:
"attention"|"failed"|"question", title, body}` (text in Italian); the frontend shows the
notification.

Everything the model reads is in English (`BOOTSTRAP_PROMPT`, `STOP_BLOCK_REASON`, the instructions,
environment, and delivery steps in `board/texts.rs`, `board/prompts/worker_standard_preamble.md`,
`board/prompts/engineering_standard.md`, the MCP tool descriptions, the RPC errors). UI and comments
remain in Italian.

```text
Intake: propose_tasks --RPC--> board.proposals --board-update--> UI: Accept --> queue (queued)
scheduler (after every change) --> running --> thread: base, worktree, setup --> emit automation-spawn
W: claude "<bootstrap>" --> get_task --> work, deliver (commit/push/PR/merge) --> complete_task
                                                          after 1.5 s: automation-close; tab closed: cleanup
```

Cleanup: at `complete_task completed` the tab closes after 1.5 s; when `automation_tab_closed`
confirms it (and after 2 s, so Windows releases the folder) the app runs the repository's `cleanup`,
`git worktree remove`, and `git branch -D` (`pr`) / `-d` (`local_merge`). Errors become a note on the
task. `failed` keeps worktree and branch for the retry. If the cleanup is lost (crash, app close) the
worktree realignment redoes it (BOARD.MD, "Cleanup").

Tauri events to the frontend: `automation-spawn`, `automation-close`, `automation-update`,
`board-update`, `task-notify`, `schedule-state`. Commands: `automation_tab_closed`,
`automation_sessions`, `board_get`, `board_set`, `task_create`, `task_update`, `task_action`,
`task_move`, `proposal_decide`, `settings_proposal_decide`, `workspace_detect_repos`, `e2e_run_repo`,
`e2e_last_result`, `e2e_open_report`, `schedule_get`, `schedule_set`, `frontend_ready`. Worker launch
command: `agents::automation_command`; permissions = `Workspace.worker_permission`, model =
`task.model` then `worker_agents[<the task's agent>].model`, then the agent's default.

### Time windows and standby (`schedule.rs`, `automation/auto.rs`)

`<app_data>/schedule.json` (`{enabled, windows:[{start,end}], keep_awake}`, local time `HH:MM`,
window `[start, end)` that can cross midnight, max 12). Tested pure logic (`window_open`,
`next_change`). They're only a **scheduler gate**: with schedule enabled, a workspace with
`use_schedule` doesn't start tasks outside the window (the running ones finish);
`BoardView.schedule_blocked` exposes it. An app thread does a round every 30 s (start watchdog,
`schedule-state` if it changes, the boards whose gate changed restart). `keep_awake`: with the flag
active the app blocks standby (Windows `SetThreadExecutionState`, a dedicated thread) while there's a
`running` task in a non-archived workspace. Commands: `schedule_get`, `schedule_set`.

### `mcp.rs`, `mcp/` — the stdio MCP server (`cli-companion --mcp`)

- An early-return branch in `main.rs` like `--notify`. JSON-RPC 2.0 newline-delimited on
  stdin/stdout: `initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`;
  unknown method with id → error -32601. Only MCP messages pass on stdout (one JSON line each).
- It's a **shim**: every `tools/call` opens a TCP connection to `127.0.0.1:<port>`
  (`CLI_COMPANION_PORT`, default 17421; `ipc::rpc_call`), sends the RPC line with
  `CLI_COMPANION_TOKEN` and `CLI_COMPANION_SESSION` from the environment, and returns the result as
  JSON text (RPC error → `isError: true`). Read timeout 30 s (`RPC_TIMEOUT`).
- The role resolves with the `whoami` RPC and decides the exposed tools (`worker`, `reviewer`,
  `planner`, `session`: the single table in `automation/roles.rs`, which a test compares with the
  definitions of `mcp/tools.rs` and `mcp/tools/planner.rs`). Without the environment variables the
  list is empty, so the plugin makes no noise outside cli-companion.
- **Non-blocking handshake.** `initialize` and `tools/list` don't wait for `whoami` beyond
  `ROLE_TIMEOUT` (3 s): Claude Code gives little time to a server's startup. If the role doesn't
  arrive, the server answers with the empty list and a thread (`mcp/retry.rs`) retries `whoami` with
  an increasing interval (from 1 s up to 10 s, for 5 minutes at most); as soon as it succeeds it sends
  `notifications/tools/list_changed` and the tools appear. The state shared between the stdin loop and
  the thread is in `mcp/state.rs`, the lifecycle in `mcp/session.rs`.
- Pure logic (`handle_line` with the `Backend` trait), with injectable clock and wait (`Clock`): the
  tests neither sleep nor open sockets.

### `store/` — common JSON persistence

A single component for all the app's structured files: `workspaces.json`, `workspace_defaults.json`, `search_folders.json`, `notify_sounds.json`, `dictation.json`, `voice.json`, `telegram.json`, `launch_settings.json`,
`bots.json`, `schedule.json`, one board per workspace (`boards/<workspace_id>.json`), and a
workspace's Project (`projects/<workspace_id>.json`, only if the Project was enabled and modified). A
file is described by a static `JsonFile<T>` (name + migration chain, and optionally
`.validated(check)` for the semantic check and `.decoded_with(f)` to read a list entry by entry);
`JsonFile::named` creates one whose name is known only at runtime (one instance per file, with its own
write lock) and `JsonFile::parse` applies envelope, migrations, and validation to an in-memory text,
without I/O. `JsonStore<T>` holds the data in memory as Tauri state (`get`, `load`, `update`). A file
is a code unit per responsibility: `atomic`, `backup`, `envelope`, `file`, `json_store`, `legacy`,
`migrate`, `warnings`.

- **Format**: `{ "schema_version": N, "data": ... }`, indented JSON. A file without an envelope (i.e.
  any JSON that doesn't have EXACTLY the keys `schema_version` a non-negative integer and `data`) is
  the historical format: version 0, the whole value is the data.
- **Migrations**: an ordered list of pure `Value -> Value` steps (`Migration`); a file's current
  version is the number of steps, so adding a step = incrementing the version. Step 0 -> 1 introduces
  the envelope (`adopt_envelope`, identity; `launch_settings` uses its own, which also migrates
  `builtin:orchestrator`; `launch_settings`'s step 1 -> 2, `migrate_v1`, rewrites the
  `builtin:preset:*` ids into `bot:*` ids like `workspaces::migrate_v2`; the two steps use the frozen
  table of `launch_migration/ids.rs`). On load `steps[file_version..]` are applied; a failing step
  names its index in the error.
- **Corrupt file** (non-UTF-8, non-JSON, failed migration or deserialization, failed `validated`
  semantic check): never deleted. It's renamed `<name>.bak-<YYYYMMDD-HHMMSSmmm>` (UTC, sortable) and
  the default is used; the last 5 backups per file are kept (the old `*.json.bak` of the previous
  behaviour aren't touched). The new file is born only from the first explicit save.
- **Newer version** of the app (`schema_version` > known steps): treated as corrupt (backup,
  `newer_version` warning), so a later save can't destroy it.
- **Unreadable file** (I/O error other than "not found": permissions, locked file, path that is a
  folder): the file isn't touched, the default is used, that file's saves are refused with an
  explicit error until it's fixed and the app restarts. The same applies if even the backup rename
  fails.
- **Warnings**: every anomaly produces a `StoreWarning { file, kind (corrupt | newer_version |
  unreadable | partially_read), message, backup, at }` (`partially_read`: some entries of a list were
  unusable and were excluded, the others loaded, the original file copied to a backup), written to the
  log, kept in memory (last 100), and read by the frontend with the `store_warnings` command; the
  Tauri `store-warning` event notifies it as soon as it's produced.
- **`write_atomic`**: a unique temp file, `write_all` + `sync_all`, then rename; the temp is removed
  if something fails. On Windows the rename retries up to 5 times with an increasing pause
  (antivirus/indexer can lock the file for a few ms).
- **Log**: `logging.rs` configures `tauri-plugin-log`, registered first. File `cli-companion.log` in
  the app's log folder (`LogDir`), rotation at 1 MB with 5 files kept; `Info` level in release and
  `Debug` in debug (which also writes to stdout).
- **Startup timings** (`startup.rs`): lines `startup: <step> at +N ms` from the start of `run` for
  each setup step, the start and end of every page load, and `frontend_ready` (session restored). The
  config window is born before the setup, which runs on the main thread: slow work there delays the
  first paint. The window background (`backgroundColor` in `tauri.conf.json`) is the theme colour, so
  there's no white flash while loading.
- **Migration from the old identifiers** (`store/legacy.rs`): at first launch the data folder of
  `com.jmagarelli.cli-companion` is copied whole if the new one doesn't exist, and `workspaces.json`
  of `com.jmagarelli.muse-companion` if missing; the old folders stay intact.
- **Downgrade unsupported**: a file saved with the envelope, read by an earlier app version (which
  expects the envelope-less format), is seen as corrupt/incomplete and set aside in a backup. You
  can't go back to an earlier version without restoring the data by hand.

**Agents HUB and connector data.** Agents HUB, secretaries, and connectors were removed in 0.32 (see
[design/piano-ui-essenziale.html](design/piano-ui-essenziale.html)). Whoever updates from 0.31 must
not find errors nor lose data unknowingly, so at startup:

- `hub_settings.json`, `threads/*.json`, `connectors.json`, and `connector_state/*.json` are copied
  into a dated backup next to the original with `store::backup::preserve`
  (`<name>.bak-<YYYYMMDD-HHMMSSmmm>`, at most 5 per file) and then deleted. The app no longer reads
  them; if the copy fails the original stays and it retries on the next launch;
- the `hub_attachments/` folder is emptied and removed in the background (at startup it only checks
  it's there);
- in the background, the HUB's API key (always) and the connectors' secrets are deleted from the
  keychain (the instances are read from `connectors.json` or its backups; if they're all corrupt the
  connectors' secrets stay). The backup doesn't contain them, because they aren't on disk. On Linux it
  goes through the Secret Service: if the service is missing or locked, startup continues with a log
  line and retries on the next one. When it succeeds (or at first install) the empty marker
  `legacy_secrets_removed` is created and the cleanup doesn't touch the keychain again. The accounts in
  use today (`telegram-bot-token`) have other names and are never deleted;
- the name pool and the images leave `bots.json` with a migration step; the Bots remain.

Whoever goes back to 0.31 finds the HUB empty: downgrade stays unsupported.

### `bots.rs` — Bots (global settings)

File `bots.json` in the data folder, with the same schema as `launch_settings.rs`: a static `JsonFile`
(`store/`) and a Tauri-managed `JsonStore`; a corrupt file isn't deleted but set aside as
`bots.json.bak-<timestamp>`, `update()` saves (atomic write) before updating memory. Until 0.31 the
file also held the session name pool and the bots' pixel-art images: in 0.32 they were removed and a
migration step removes them from the file.

**Agent Bots** (`agents`, schema v2). The same file holds the Bots as specialised, global agents:
`AgentBot { id, name, task, agent, model, effort, skill, enabled, preset }` (`bots/agent.rs`).
`agent: null` = the workspace's agent; `model` is `ModelChoice` (`default`: the CLI decides; `tier`:
`standard|strong`, resolved on the actual agent with `tier_models`; `id`: a concrete model, allowed
only with a fixed agent); `skill` is `SkillRef` (`plugin`: an id of `agents::presets::PRESETS`;
`user`: the name of a global skill, whose existence is verified at launch). The defaults
(`bots/presets.rs`: `general`, `intake`, `setup`, `skill-wizard`, all with the workspace's agent)
arrive with additive, frozen migration steps (`bots/migrations.rs`, v1→v2): they skip the present ids
and run once, so a deleted Bot doesn't come back. The `general` Bot is configurable but can't be
deleted or disabled; if it's missing from a hand-written file, the read puts it back
(`decode_settings`). The user's Bot ids start with `custom-`. Validation on save (`bots/validate.rs`,
pure, with the agents from `AgentCatalog`): a 1-24 character name without control characters, unique
among the Bots, a 1-300 character purpose on one line, a fixed registered and enabled agent, a model
`id` valid for the fixed agent, effort supported by the fixed agent (with the workspace's agent it's
allowed), an existing plugin skill and a valid user skill name. `bots/resolve.rs::resolve_bot` (pure)
translates a Bot into a launch's agent, model, effort, and skill: what the actual agent can't apply is
removed with an English warning. Commands (`bots/commands.rs`): `list_agent_bots`,
`create_agent_bot(draft)`, `update_agent_bot(id, draft)`, `delete_agent_bot(id)`,
`restore_agent_bot_preset(id)` (purpose, model, effort, and skill return to the preset's),
`restore_agent_bot_presets` (recreates the missing ones), and `list_bot_skills` (plugin and user
skills). An earlier app version sees a `bots.json` v2 as newer and sets it aside.

### `project/` — Project (roadmap, goals, backlog, decisions)

An optional organisational layer above the task queue, off by default
(`Workspace.project_enabled`, the `set_project_enabled` command). Off it creates no file and changes
nothing; turning it off leaves the saved data on disk. It doesn't touch execution: scheduler, queue,
branches, worktrees, and delivery don't know it (the v0.26 goals, removed in v0.28, were instead tied
to branches and delivery). One file per responsibility:

- `model` (DTOs: `Project`, `Milestone`, `ProjectGoal`, `BacklogItem`, `ProjectDecision`,
  `ProjectProposal`, `ProjectEvent`), `ops` (`ProjectOp`, operations with the `op` tag, and the
  partial patches with `null` clearing), `fields` (ids, texts, `YYYY-MM-DD` dates);
- `apply`: **the only pure function** that applies the operations, `apply_ops` (all or nothing, on a
  copy, errors `operations[i]: ...`) and `apply_one` for direct actions; `apply/replan.rs` is the
  frozen-milestone rule;
- `history` (append-only events, last `HISTORY_MAX` = 1000), `proposals` (create, replace with
  `replaces`, approve revalidating on the current state, discard; the MCP tools' `ProposalRequest`),
  `direct` (backlog from the UI: add to inbox, close);
- `links` (`TaskLinks`: the board tasks with a `goal`, for progress and for a goal's removal rule;
  `check_task_goal`: only an open goal receives tasks), `agent_view` (the compact snapshot and the
  per-id detail of the `get_project` tool), `task_source` (the source of the linked tasks, registered
  by `lib.rs`);
- `outcomes` (`TaskOutcome`, `record_task_outcome`: goal completions, follow-ups into the inbox
  without duplicates, events of concluded tasks), `goal_brief` (the `goal` block of `get_task`);
- `error` (`ProjectError`: bilingual `ValidationError` or system failure), `files`
  (`projects/<workspace_id>.json`, the `store/` envelope, schema 1), `state` (`ProjectState`: lazy
  load, one lock for saving and one short for the data, so readers don't wait on I/O), `view`
  (`ProjectView`: project + workspace + switch), `commands`.

Commands `project_get` (works even off, without creating a file), `project_proposal_decide`,
`project_backlog_add`, `project_backlog_close`; the `project-update` event (payload `ProjectView`) on
every change. `load` and `submit_proposal` read the project and register or replace a proposal for
the MCP tools (errors in English with `message_en`), reached by automation with `Host::project` and
`Host::submit_project_proposal`; `record_task_outcome` records a concluded task's outcome
(`Host::record_task_outcome`). The `get_project` and `propose_project_changes` tools (sessions only,
Project on only) and the tasks' `goal` field are in `automation/project.rs` and
`mcp/tools/project.rs`; the interactive `project-manager` Bot uses them (skill `project-manager`).
Workspace removal deletes its file like its board (`project::forget_workspace`, called by
`remove_workspace`). Model, states, and rules: [PROJECT.MD](PROJECT.MD).

### `attachments/` — session attachments

Saves, lists, and cleans up the files attached to a session. The files live in an app data folder,
never in the user's repository. Today the workers don't read it: reading the session's attachments
(without prompts and without being able to modify them, with the `readable` of worker-start point 4)
arrives with the chat, in phase 4. With the chat also returns the `opener:allow-open-path` permission
on `$APPDATA/attachments/sessions/**`, removed while nobody opens attachments. Neutral module,
extracted in 0.32 from the Agents HUB attachments before removing the HUB. The rest of the HUB
(channels, threads, secretaries, board events in threads) and the connectors (Sources like Gmail,
contact Channels like Telegram) are gone; today's `telegram/` is a new, smaller module that shares
nothing with them.

### Other modules

- `session.rs`: files in the app's data folder, written with `write_atomic`.
  - `session.json`: an opaque JSON blob (the schema is the frontend's, a `version` field), 2 MB cap.
    Commands `load_session` / `save_session`.
  - `scrollback/<tab_id>.txt`: a terminal's serialised history, 4 MB cap. `save_scrollback`,
    `load_scrollback`, `delete_scrollback`; the `tab_id` is validated with `ipc::is_valid_tab_id`.
    `prune_scrollback(keep)` deletes the files of unlisted tabs (called after restore).
- `launch_settings.rs`: the global default launch for new terminals (`"shell"`, a built-in, or an
  enabled Bot) and the `show_usage` flag; schema 2 (`migrate_v1`: the `builtin:preset:*` ids become
  `bot:*`; an earlier app version sees the file as newer and sets it aside); same schema as `bots.rs`
  (a static `JsonFile` + a Tauri-managed `JsonStore`). Commands `get_launch_settings`,
  `set_global_default_launch`, `set_show_usage`.
- `user_skills.rs` (+ `user_skills/`): pure logic over the user's global skills
  (`<app data>/user-skills/<name>/`, synchronised into `<skills dir>/<name>/` with the
  `.cli-companion-managed` marker; a folder without the marker is hand-written and is never
  overwritten nor deleted). The destinations are those declared by the integrations' `UserSkills`
  contract (Windows and WSL distros). Errors in English because the model reads them via RPC. The
  startup restore runs on a thread (`automation::skills::restore_in_background`).
- `awake.rs`: standby blocking (Windows `SetThreadExecutionState` on a dedicated thread).
- `updater.rs`: only `--check-update` from the command line; the real update is done by the GUI with
  `tauri-plugin-updater` (see [UPDATER.MD](UPDATER.MD)).
- `logging.rs`: see "`store/`", the Log entry.

### `lib.rs`

Registers the plugins (`log` first, then `opener`, `dialog`, `clipboard-manager`, `notification`,
`updater`, `process`), the shared states, the loading in `setup` (see "Startup"), and all the commands
in a single `generate_handler!`. It also holds `blocking`: it runs blocking work (external processes,
network, filesystem) with `spawn_blocking`, because synchronous Tauri commands run on the main thread
and a slow one would freeze the window; the commands that touch processes or disk are `async` and go
through it. Minimal capabilities in `capabilities/default.json`: the app's commands need no
permissions, only the plugins' and the window's (`core:window:allow-destroy` for the close after
saving, the undecorated title permissions, `opener:default`, `notification:default`,
`dialog:allow-open`, clipboard, `updater`, `process:allow-restart`).

### `notify_sounds/` — custom completion and attention sounds

Settings → App → General → Sounds lets users preview, replace or reset each sound.
`NotifySoundsSection.tsx` and `NotifySoundRow.tsx` use `stores/notifySounds.ts`. Input files are
limited to 20 MB. Microphone capture uses the webview permission prompt and `MediaRecorder`,
stops after eight seconds and requires confirmation after preview. Cleanup releases the microphone
on completion, errors and navigation; the microphone is shared with dictation (see `dictation/`). File selection remains available if permission is denied.

`lib/soundClip.ts` encodes 16-bit mono PCM WAV at 44.1 kHz. `notify_sound_set` receives the raw
body and the `x-notify-sound-kind` header. Rust checks the 1 MiB limit, RIFF/WAVE structure,
PCM fields, alignment, data size and duration (eight seconds plus 50 ms tolerance). It accepts
one or two channels, 8–96 kHz and 8/16/24/32 bits per sample. The store writes
`sounds/<ding|attention>.wav` atomically before updating `notify_sounds.json` in the same
serialized operation. `notify_sound_read` revalidates the bytes. `notify_sounds_get` falls back
to defaults for missing or invalid audio. `notify_sound_reset` restores the built-in sound.

At startup `app/actions/notifySounds.ts` decodes custom audio with `OfflineAudioContext` and
registers it in `lib/notifySound.ts`. Playback uses the synthesized sequence as a fallback.

### `dictation/` — local voice dictation

The microphone button in the chat composer records, transcribes on the PC and inserts the text at the
caret of that tab's draft. Nothing is ever sent automatically. Audio and transcribed text never leave
the PC and never reach the logs.

**Engine.** [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT), official Windows x64
binaries, run as a separate process; multilingual models `base` (default) and `small` from
`huggingface.co/ggerganov/whisper.cpp` (MIT). `catalog.rs` pins the release, the model repository
commit, and the size and SHA-256 of the archive, of every engine file and of both models. To update
the engine, change the version and all its fingerprints together. Neither the engine nor the models
are in the repository or the installer.

**Install** (`install.rs`). Only `dictation_install` downloads, and only after the user accepts in
`DictationInstallDialog.tsx`, which shows sizes and sources. Files go to
`<app_data>/dictation/staging-<pid>`, are checked against the catalog and then renamed into
`engine-<version>/` and `models/`. The mechanics are in `packages/`: its `archive.rs` extracts only the files the catalog lists, by name, so an
archive path can't escape the folder. Cancelling or failing deletes the staging folder; the startup
cleanup removes what a crash left behind. `verify.rs` rechecks the fingerprints before the files are
used, once per app run unless they change on disk.

**Transcription** (`engine.rs`). `dictation_transcribe` receives a raw 16 kHz mono 16-bit WAV of at
most five minutes (`audio.rs`) and pipes it to the engine's stdin: **no temporary audio file is ever
written**, so there is none to clean up. The model path is relative to the engine folder because the
engine crashes on absolute paths with accented characters. The process is tied to the app, uses only
part of the cores, and has a timeout proportional to the duration. `packages/jobs.rs` holds the cancellation
of the install and of the transcription; a new transcription supersedes the previous one.

**Availability.** `dictation_status` returns `unavailable_reason` on Linux and on Windows PCs without
the Microsoft Visual C++ runtime; the button stays clickable and shows the reason.

**Frontend.** `lib/microphone.ts` is the app's only access to the microphone: one use at a time, whether a
recording, a notification sound or a voice conversation, always released on completion, error, cancel and window
close. During a conversation the dictation button says who is using the microphone.
`lib/dictationSession.ts` is the sequence (record, decode, silence check, transcribe, insert) with its
I/O injected by `app/actions/dictation.ts`; the silence check matters because Whisper invents words
when there are none. `stores/dictation.ts` holds phase, problem and install progress, never the text.
Drafts (`lib/chatDrafts.ts`) and carets (`lib/composerCaret.ts`) live outside React, so the text
reaches the right tab even when its composer isn't mounted. When the chat goes out of view the
recording stops and is transcribed; closing the tab discards it. <kbd>Esc</kbd> cancels the dictation
before it can interrupt the agent. Settings → App → General → Voice dictation (`DictationSection.tsx`)
chooses model and language and frees the disk space.

### `telegram/` — personal Telegram link

A bot the user owns sends alerts about the queues, answers a few commands (`/stato`, `/workspace`,
`/coda`, `/attesa`, `/aiuto`), takes the user's decisions and, with a switch of its own, carries on the
chat with an open session (`/sessioni`, `/ferma`, `/esci`), for a single account. Off until a token is
entered in Settings → App → Telegram. It only works while the app is open and the PC is on, and messages
go through Telegram's servers: they carry workspace names, task titles, summaries, the workers' questions,
the text of a proposal when its detail is opened, with the permissions switch on the command an agent
wants to run, and with the chat switch on the messages and the agents' replies.

**Boundaries.** The module sits above `automation`, which doesn't know it: `TauriHost` reports board
changes and Project proposals to every registered `ActivityObserver` (`automation/observer.rs`): the one of
`telegram::init` and the one of `assistant::init`. An observer runs under automation locks, so this one only
compares views and queues messages. For the same reason `actions/` never calls the app while holding its own lock.
`service.rs` and everything below it know neither Tauri nor `curl`: they receive an
`AppPort`, a `SecretStore`, a clock and a `Transport`, all faked in the tests. No test uses the network or
the real keychain.

**Network.** Outgoing long polling only (`getUpdates`, 50 s): no open port, no webhook. The Bot API URL
contains the token, so `net/private_call.rs` hands curl its whole configuration on stdin, discards stderr
and reports only the exit code. `cancel` kills the running curl; the processes are also tied to the app.

**Token.** Only in the OS keychain, account `telegram-bot-token` (`token.rs`), which `legacy_cleanup`
never touches. `BotToken` has a redacted `Debug`; API errors (`api.rs`) are fixed classes without
Telegram's text. The token never goes back to the frontend. `telegram.json` holds the bot's id and
username, the linked account, the chosen alerts, the permissions and chat switches and the update offset.
Disconnecting deletes the token first: if the keychain refuses, nothing changes.

**Pairing** (`pairing.rs`). The app shows an 8-character one-time code (5 minutes, 5 wrong attempts). The
user sends it to the bot in a private chat, the app shows who wrote it, and only the confirmation in the
app creates the link. From then on only that user id in that chat is accepted: other users, groups,
channels and bots are ignored without an answer.

**Receiving** (`receiver.rs`). The first contact skips what was written while the app was closed. The
offset is saved before the commands run, so after a crash a command can be lost but never repeated;
if it can't be saved, they don't run. A command older than 2 minutes isn't run and the user is told once.

*Order.* Texts and taps of a round are handled one at a time, in the order Telegram delivers them, so a text
goes to whoever was chosen when it was written. A tap that changes where the next text goes (choosing a
session, "write the answer") only reads the app's state and takes effect on the listening thread, before the
next update. If such a button no longer works, or the session it chooses has closed, the next text goes to
nobody and the user is told: it may have been written for the new recipient, so the previous session and an
answer being written are both dropped. Everything else runs on another thread (`AppPort::run`) and the
listener never waits for it.
What is delivered to a session (texts, `/ferma`) goes through one lane per session (`actions/lanes.rs`):
each delivery starts when the previous one has finished, and different sessions don't wait for each other.

**Alerts** (`alerts.rs`). Each alert is the difference between two views of the same board: task done (only
with a worker's report), task failed (not when the user stopped it or the app restarted), worker question,
worker waiting (permission, or stopped without a report), new proposal. The first view of every board, at
startup, is the baseline, so a restart repeats nothing. They come from the backend and don't depend on the
window. They cover the queue's workers, not the sessions opened by hand.

**Decisions** (`actions/`). Everything goes through the functions the interface uses
(`automation/remote.rs`, `ChatHub::decide_remotely`), with the same validation; the module only offers
choices and reports outcomes.
- **Buttons** (`refs.rs`, `spent.rs`, `keyboard.rs`). `callback_data` is a random 128-bit reference that says
  nothing about its target. It is valid once, except for the buttons that choose a session: repeating the
  choice decides nothing, so they work until they expire. References live in memory (at most 400), so a
  restart voids them all. The buttons that change where the next text goes also carry a mark with that kind
  alone (`s.` a session, `w.` "write the answer"), so the rule under "Order" holds even for a reference that
  is used, expired or forgotten. Any other button that no longer works does nothing and keeps the chosen
  session. References last 30 minutes for the choice of a session, 24 hours for questions, proposals and
  failed tasks, 1 hour under `/coda`, 2 minutes for a stop confirmation, and as long as the request for a
  permission. Using one of several alternatives consumes them all. A tap counts only from the linked user id
  in its private chat; any other is ignored without an answer.
- **Check before acting** (`perform.rs`). The current state is read again: a question already answered, a
  task at another attempt, a queue already paused or a proposal already decided gets a reply and no
  action. A proposal that was rewritten (its fingerprint changed) is shown again instead of being decided.
- **Questions.** A suggested option, or "write the answer": then the next text within 10 minutes is the
  answer, even if the question had already closed at the tap: then it isn't sent and the user is told, unless
  a session is chosen in between. Tapping the same button twice changes nothing. A text that starts with `/`
  is always a command. Delivery is in BOARD.MD, "Answering a question".
- **Proposals.** The detail shows up to 10 tasks; accept, accept on standby or discard apply to the whole
  proposal. Settings proposals with sensitive fields (permissions, rules, commands, and `worker_rules`),
  or with changes too long to be read in full, can only be discarded. Project proposals are decided in
  the app.
- **Tasks and queues.** Retry, stop (after a confirmation), pause and resume. Nothing can be deleted.
- **Log** (`log.rs`). `telegram-actions.json` keeps the last 500 actions: when, which kind, and whether it
  was done, outdated or refused. No ids, titles, texts or commands. The app's reason for a refusal goes
  to the app log, not to Telegram, because it can name local files.

**Permissions** (`actions/permissions.rs`, `chat/remote.rs`). A switch of its own
(`remote_permissions`), off by default and off again when the account or the bot changes: whoever controls
that Telegram account can authorize commands on the PC, and the page says so. `telegram::init` registers a
`RemoteApprover` with the `ChatHub`, which doesn't know Telegram.
- *When a request is held.* With the approver available (switch on, account linked, bot not blocked and
  online) and the window not in the foreground (`WindowEvent::Focused`), a request is held even if the
  terminal is in view or the chat isn't open. Only for agents whose hook can receive the decision.
- *What can be decided.* Only "allow once" and "deny", never "always". The message shows agent,
  workspace, tool and command. If the summary is incomplete, empty or contains hidden or
  text-reordering characters, the message says so and only "deny" is offered.
- *How it ends.* The first answer wins, from the card or from Telegram, and the same message is edited with
  the outcome. When the window returns to the foreground, requests without a visible card go to the
  terminal at once; the same happens if the switch goes off, the account is unlinked or the bot is
  blocked or refused, or Telegram refuses the message. At expiry the message sends the user to the PC.
  Nothing is ever allowed without a tap.
- After a decision or an answer the backend emits `user-replied` and the tab goes back to "working".

With the switch on, the "permission waiting" alert of a worker says that the request may follow with its
buttons: the alert comes from the board, which doesn't know whether the agent's hook can be answered.

**Chat with an open session** (`actions/sessions.rs`, `session_actions.rs`, `session_texts.rs`). A switch of
its own (`remote_chat`), off by default and off again when the account or the bot changes: messages command
an agent on the PC and its replies go through Telegram's servers, and the page says so. It can't open
sessions, send attachments, or change model or permissions.
- *Choosing.* `/sessioni` lists the open sessions (workspace, title, state) with a button each. The choice
  is explicit, lives in memory and expires after 30 minutes without use; a message, `/ferma` and a reply
  count as use. The same list can be used to switch back and forth. `/esci` leaves the session, and so does
  choosing one that has closed meanwhile or tapping a button that no longer works, for a session or for
  "write the answer": the previous one isn't kept. Without a choice a text goes to nobody, and the user is told.
- *Sending.* The session is read again first. If it is closed, working, waiting for an answer in the
  terminal or on a card, or if its worker has an open question, nothing is sent: the reply says why and
  quotes the beginning of the text. Otherwise the message goes through the hub (see "Driving a chat from
  afar") and `user-replied` marks the tab as working.
- *The reply.* A `telegram-reply` thread per message waits for the end of the turn (at most 12 hours) and
  sends only its final text, headed by workspace and session: no reasoning, tool output or file contents.
  Past 12,000 characters it points to the app. It arrives once, even after `/esci`, then with a
  button to choose the session again.
- *Worker or session?* While the user is writing an answer to a worker, or if a worker's question was shown
  after the last message to the session, a text could be for either: the user is asked, and nothing
  leaves before the tap. An answer to a question that has closed or expired doesn't go to the session, unless
  the user chose the session after reading that the question was closed, or after the 10 minutes to answer.
  A text that starts with `/` is always a command.
- *`/ferma`* interrupts the turn if the agent declares it (`ChatFeatures::interrupt`), otherwise says so.
- *Switching off*, unlinking or closing the app forgets the choice, voids the buttons and cancels the
  waits: no watcher stays in the hub, and actions already queued don't run.

**Sending** (`sender.rs`, `outbox.rs`). One message every 1.1 s from a queue of at most 100, which drops the
oldest. All dynamic text is escaped (`message.rs`) and long texts are split between lines, up to 8 parts;
if Telegram rejects the HTML the same part goes out as plain text. Buttons go under the last part, and an
outcome replaces the message that carried them (a new message if it can no longer be edited). If the
network drops between delivery and reply, that message can arrive twice.

**Errors.** No network: retries with a wait that doubles from 3 s to 5 minutes. 429: waits `retry_after`
(at most an hour). 409 (the bot is read elsewhere): at least 30 s. 401/404: the link stops and the page asks
for a new token; a new token for the same bot keeps the account. 403: the page says the bot is blocked.

**Session** (`session.rs`). Two threads, one listening and one sending. Every wait can be interrupted;
`telegram::close` stops them on exit. Each status sent to the page (`telegram-status` event and command
results) has a `revision`, and `stores/telegram.ts` keeps the highest.

### `assistant/` — the assistant that drives the app

One interlocutor for the whole app, in a panel that opens from every page: the user asks in their own words what is
happening or what to do, the model picks a tool, the app does the work. It only exists while the app is open.

**Session** (`session.rs`, `process.rs`; contract `AssistantRuntime`, see
[wiki/integrare-un-coding-agent.md](wiki/integrare-un-coding-agent.md)). One dedicated process of an agent, without a
terminal: it belongs to no workspace, tab or queue. It uses the CLI the user is already signed in to, so no new key.
Every registered agent declares the contract: Claude Code, OpenCode, Pi and Codex. With OpenCode, Pi and Codex the model
is the one the user chose there, of any provider, local ones included.
The agent is the default one if it declares the contract, otherwise the first active one that does; with none, the
panel says so. Only on the app's own system, not in a WSL distro.
- *Life.* Opening the panel prepares it, so the first answer doesn't pay for the start. It closes after 15 minutes
  without use, with "Nuova conversazione", when the consent is withdrawn and on exit (`assistant::close`). The whole
  process tree ends with it (`platform/process_tree.rs`). An agent that saves its sessions gets 0.4 s to delete this one
  (`AssistantDialogue::farewell`).
- *Another agent.* If the default agent changes, the next question opens a session of the new one, which receives the
  recent exchanges like any new process.
- *A new process* (after idling, a crash or a forced stop) knows nothing: the last 6 exchanges, shortened,
  travel with the next question as data.
- *Limits.* 30 s to start, 5 minutes and 25 tool calls per answer, 4,000 characters per question.
- *"Interrompi"* asks the agent to stop and refuses its tool calls from that moment; after 3 s the process is ended.
- *Problems* (`problems.rs`): CLI missing or too old, signed out, limit reached, service unavailable, tools not connected, process
  ended. Each has its own text and "Riprova", which asks the same question again.

**Only the assistant's tools.** The process starts in an empty folder, without shell, files, web, other MCP servers,
hooks or instructions of the user or the projects. It isn't taken on trust: the session itself says which tools the model
has, no call is served before that (`AssistantSignal::ToolsVerified`), and one tool more than ours ends the session. An
agent that asks for the tools through its own protocol instead of MCP (`ToolCalled`) is served by `desk.rs` with the same
checks. On the MCP side the process has the `assistant` role with its own credential (`automation/assistant.rs`): that
role can call only the 16 methods of `AssistantTool`, and no other role can call them. They are the only methods that
cross workspaces. Who answers is a trait, `AssistantDesk`, registered by `assistant::init`: `automation` doesn't
depend on this module.

| Kind | Tools | When |
|---|---|---|
| read | `overview`, `list_waiting`, `list_sessions`, `read_session`, `read_queue`, `read_task` | at once |
| move | `go_to` | at once |
| stop | `interrupt_session`, `pause_queue` | at once |
| act | `send_message`, `answer_question`, `resume_queue`, `restore_workspace`, `decide_proposal`, `open_session`, `open_intake` | after the user's confirmation |

Agents' permissions, trusting a folder, deleting, archiving and settings are out: the assistant says so and goes to
the right page. Of an archived workspace it can do one thing, ask to restore it.

**Archived workspaces** (`restore.rs`). `AppControl::boards` and `board` leave them out, so Telegram and the other tools
don't see them; `AssistantPort::archived_boards` reads them apart, for three uses: `overview` lists id and name under
`archived`, outside the total; `restore_workspace` finds the one to restore; a spoken question gets the archived names that
resemble the words heard, marked and added after the active ones. The name is matched against active and archived
workspaces together, so the name of an active one answers "already active" and never opens a request for an archived one that
resembles it. The request shows the name and one sentence on the queue (no queued task, how many can start again, or
paused): a number and not the titles, since a path in a title would rule out "conferma". It says "can": time slots and
limits decide when.

**Confirmations are the app's** (`requests.rs`, `decisions.rs`, `desk.rs`). A tool of the last row does nothing: it
opens a request and answers `awaiting_confirmation`. The panel shows title, recipient and the exact content, and only
its button runs it, through the Tauri command `assistant_confirm`. No tool confirms, and a "yes" typed in the chat
isn't a confirmation.
- A request is worth one time, for 5 minutes; at most 5 are open. "Nuova conversazione" and withdrawing the consent
  cancel them.
- `describe` reads the situation twice, when the model asks and when the user confirms, and compares the fingerprints
  (session, its state and last message; question; proposal; queue; launch; archived workspace with its queue). If something changed nothing runs, and the
  request becomes "outdated".
- A message goes out with the rules of "Driving a chat from afar" (`control/deliver.rs`, shared with Telegram): never
  while the agent works, has an open dialog or waits for the answer to a worker's question.
- What happened to the requests reaches the model with the next question.
- A proposal has one open decision: a new one on the same proposal (`Decision::replaces`) cancels the one before. The voice
  reads the first open request, so "conferma" would otherwise do the opposite of what the user has just asked.
- The decision on a proposal also carries `proposed_tasks`: title and summary of each task, what the voice reads before
  "conferma" (see "Confirmations" under `voice/`). Only `describe_proposal` fills it, never the model. The content shows every
  title with the first 400 characters of its specification.
- *Announcements* (`announce.rs`). While the user talks with the assistant, the app itself opens the request to accept a
  proposal that has just arrived (see "Announcements" under `voice/`), through the Tauri command
  `assistant_announce_proposal`. It gets only workspace and proposal id and reads the rest again; it needs the consent, starts
  no session and no answer, and can't run the request: that is still `assistant_confirm`. It opens nothing if the proposal
  is already decided, or if the user already has an open decision on it, which it never replaces. The item is marked
  `announced`. When the proposal is decided or withdrawn elsewhere (app, Telegram, agent), an `ActivityObserver` closes the
  announcement as "outdated"; the requests of the model stay, and are checked on confirmation as always. The next question
  tells the model which proposal was announced, so "scartala" finds it.
- *Summary* (`summary.rs`, `outline.rs`, pure). Fixed rules, no model: the first paragraph or list item of the goal section
  (`## Goal`, `**Goal**:`, `- **Goal**: …`, `## Obiettivo`), otherwise the first useful text. At most two sentences and 200
  characters, cut at the end of a sentence or between words. Section names, code blocks, tables, lines of only code or paths
  and invisible characters never get in; with nothing left there is no summary. With more than 6 tasks there are none, or
  the reading would outlast the request.

**Names** (`names.rs`, `tools/lookup.rs`). The model passes the name as the user said it and the app matches it,
ignoring case, accents and small mistakes. One clear match goes ahead; several
answer `unclear` with the candidates, and the assistant asks. A single name that only resembles it is enough to read, to
move, or for a request the user reads before confirming, but not to interrupt or pause.

**Untrusted text.** Titles, reports and replies of the agents reach the model inside JSON results with a length limit,
apart from the instructions, which say to treat them as data. That lowers the odds of the model being fooled; what
protects the user is that a fooled model can still only read, move, pause, interrupt and open requests.

**Interface in the loop** (`ui.rs`). Moving, "In attesa di te" and opening a session exist only in the window. Restoring
a workspace goes through it too: it runs the same action as Settings (`restoreWorkspace`), which saves and updates the list
that sidebar and Home follow; no event does it. The backend emits `assistant-ui-request` with an id and waits for
`assistant_ui_reply` (8 s; 90 s to open a session; 60 s to restore a workspace, which waits for the save and a scheduler
round, so that a slow one isn't reported as failed); the frontend answers with the real outcome
(`app/assistantRequests.ts`), so a failure is never reported as done.

**Events** (`events.rs`, `journal.rs`). The conversation lives in memory, at most 300 items, and never on disk or in
the logs. Every change is an `assistant-event` with a sequence number: the items (question, answer, action in progress,
request, interruption, problem), the text that arrives in pieces, the phase. `assistant_view` returns everything with
the number it is up to, so a reader that misses an event reads it again.

**Consent.** Off until the user accepts, after reading that questions and what is read go to the agent's service and
consume its plan. It is given to an agent: changing the default one changes the service, so the panel asks again
(`AssistantSettings::allows`). A consent saved without agents, by earlier versions, is worth for the first registered one. Kept in `assistant.json`, which `transfer/` doesn't export: it is given on each PC. It is withdrawn in
Settings → App → General.

### `voice/` — talking to the assistant

Started once, the conversation goes on by turns without touching anything: the app understands when the user has
finished, the assistant answers aloud, the app listens again. Talking over the answer stops it. Audio stays in memory:
never on disk, in the logs or on the network. Only the transcribed text reaches the assistant, through the same
`assistant_ask` as the keyboard, so everything said is also written in the panel. The choices come from the measurements in
[analisi/assistente-vocale.md](analisi/assistente-vocale.md).

**Components** (`catalog.rs`, `files.rs`). sherpa-onnx 2.0.4 without its speech synthesis (Apache 2.0, with
ONNX Runtime, MIT), Parakeet TDT 0.6b v3 int8 (NVIDIA, CC BY 4.0) and Silero VAD v6.3 (MIT). Address, size and SHA-256
of every file are in the code; the consent dialog shows size, source and licence. They go to `<app_data>/voice` and are
checked again before each use, like those of dictation.

**Listening** (`engine/`, `session.rs`). `voice_start` runs this same executable with `--voice-engine`, so a crash of the
native library doesn't touch the app and closing the conversation gives back all its memory. The process is tied to the
app, works in the components' folder and has no window; its stderr is discarded, because it could quote what was said.
Audio goes in as binary messages on stdin, events come out as JSON lines (`protocol.rs`).
- *Turns* (`turns.rs`, pure). Blocks of 32 ms. A turn closes after 700 ms of silence (the user chooses, 500–1000), or on
  release when holding to talk. Transcription starts after 200 ms of silence and is thrown away if the user goes on, so
  when the turn closes the text is usually ready. The audio from just before the voice is kept, or the first syllable
  would be lost. Less than 64 ms of voice is noise. A turn lasts a minute at most.
- *Threads* (`worker.rs`). One hears and never waits; the other transcribes and skips what is out of date. So the `text` of
  a turn can arrive after the `heard` of the next one; texts keep the order of the turns.
- *Reset* (`protocol.rs`). The engine throws the open turn away and always answers with `reset`. Every turn therefore has an
  end the interface can see: `dropped`, `reset`, or `closed` followed by its `text`.
- *Library* (`sherpa.rs`). The DLLs are loaded at run time, by full path, only in that process.
- *Ending.* The user, an engine that dies or falls behind, the PC being locked (`platform/screen_lock.rs`, once a second),
  a page reload, the app closing.

**Speaking** (`speech.rs`). `voice_speak` returns a sentence as WAV, made in memory by the Windows voices. The chosen voice,
or the first Italian one if it's gone; with none, the app says where to add it. The rest knows only `voices` and
`speak`: another engine would change this file alone.

**The conversation** (`src/lib/voice/`, dependencies injected, tested with fake microphone, engine, voice and assistant).

| File | What it decides |
|---|---|
| `conversation.ts` | whose turn it is. The phase is always derived from what is going on (`refresh`), never set by hand |
| `turns.ts` | the user's turns as the engine hears them, in order, each with its own data until it ends |
| `ear.ts`, `uplink.ts` | when the microphone's audio reaches the engine; one send at a time, with a limit on what waits |
| `speechQueue.ts` | sentences in order, the next one prepared while one plays; pause, resume, drop |
| `reader.ts`, `proposal.ts`, `sentences.ts`, `speakable.ts`, `formatting.ts`, `slashGroups.ts`, `sayable.ts`, `dotFolders.ts`, `silentSigns.ts` | what is read: each sentence as it is complete, without paths, code and symbols |
| `hearing.ts`, `confirmation.ts` | echo, and the two words that decide |
| `openRequests.ts` | which open request is read next, and which one a word of the user is about |
| `announcements.ts` | which new task proposals the app announces by itself, in which order |

- *Interruption.* At the first hint of a voice the speech pauses; once it's surely a voice the generation stops too. If it
  was noise, the speech resumes. It stays paused as long as any turn is open or waiting for its text.
- *Closing the ear.* Without audio the engine would never end an open turn, so when listening stops, other than by releasing
  the key, the app sends `reset` right away and keeps the turn until the engine answers.
- *Echo.* The microphone is opened with the web view's echo cancellation, and the voice plays in the web view so that it
  can be cancelled. As a second line, a sentence heard while speaking whose words match what was being read isn't
  sent: from then on the app listens only after it has finished speaking, and says so. The user can choose that mode from the
  start.
- *Confirmations.* When a request opens, the app reads recipient and content, then accepts only "conferma" or "annulla", said
  alone, matched by the app and not by the model. They count only after every sentence of that request has been read to the
  end and not over the voice; otherwise it's read again. Anything else goes to the assistant. The buttons stay.
  "Conferma" also needs the reading to have said all that the panel shows, with one exception.

  *The exception: deciding a task proposal* (`proposal.ts`). Its specifications are full of paths, commands and code, so the rule
  would always leave only the buttons; the user decided that titles and summaries are enough. The app reads action, project,
  number of tasks, every title and the summaries, says that the full specifications are in the Task panel, then invites to say
  "conferma". Action, project and *all* the titles must still be said in full, or only the buttons confirm; a summary may leave
  things out. The backend chooses these requests with `proposed_tasks`: the interface doesn't guess from the title. Each text is
  prepared on its own and each task is numbered, and "conferma" counts only after the last sentence, so a title or a
  summary that imitates the app can't skip the tasks after it. The fingerprint covers the whole proposal: if it changed after
  the reading, nothing runs.

  For every other request the rule holds. `speakable.ts` (`toSpeech`), which prepares the
  text, reports whether something was left out: a part with nothing to read, or a generic word in place of code, a link or
  an identifier; `reader.ts` adds the cut of a long text. The rule is a list of what the voice is known to say, not of what it
  skips: once formatting, emoji, arrows (`→`, `⇒`, `->`) and the `\` and `~` of real paths are set aside, *every character
  left must be in the list* of `sayable.ts`, in every part of a path and in inline code too. The list has Latin letters with
  their accents, `0-9`, spaces, common punctuation and a few signs (`+ % & @ $ € £ § ° ± × ÷ ≠ ≤ ≥ ² ½ º`, and `ª` after a
  digit). Other alphabets, typographic hyphens and minuses, other arrows and currencies, full-width forms and invisible
  characters aren't in it. A letter or a sign is added only if both Italian Windows voices say it: the in-memory synthesis
  of a sentence must change size without it. They skip some accented Latin letters (`ø`, `đ`, `ā`, `š`, `ș`), which
  are therefore out.
  These count as left out too, though the app still reads what it can:
  - *a command*: inline code that is more than one name or one path;
  - *a negative number* in inline code (`-1`, `-0.5`, `-10px`), because the sign isn't said; an option (`--force`) is;
  - *a dash used as a minus* (`silentSigns.ts`): an en or em dash glued to the number after it and not to a letter or digit
    before it (`–5`). The plain `-5`, a range (`3–5`) and a dash used as a pause are fine;
  - *a hash* (`silentSigns.ts`) that isn't followed by a digit (`C#`, `#general`; `#12` is fine) and isn't the mark of a
    heading: at the start of a line, with a space and a text after it, or closing that heading (`## Title ##`). In a list, a
    quote or a line with a `|` it counts as left out;
  - *an address*: any `scheme://`, a path glued to what comes before it (`user@host:path`, `$HOME/a`), a network folder
    (`\\server\share`), a relative path whose first part looks like a domain (`example.com/a`, even if it's a folder),
    contains an `@` that isn't its first character (`user@host/a`, but not `@scope/name`) or is `localhost`. The first part
    is checked with and without the `_` around it, which may be bold or italics (`__localhost/a/b__`); the same holds for
    the option below. A real folder such as `_drafts/a/b` is fine;
  - *an option glued to a path* (`-I/usr/lib/x`), when only the last part is read; the same holds for `localhost`, since
    `localhost/a` is read in full;
  - *a path that climbs* (`dist/..`), because the part read isn't where it ends;
  - *the current folder* written alone, `.`, and *exactly two dots in a row*, alone (`..`) or glued to a name
    (`main..feature`), in a path (`../a`) and in inline code too (`dotFolders.ts`): the voice doesn't pronounce the dots.
    The full stop after a word and an ellipsis (three dots or more, `…`) are punctuation; when in doubt, they count as left
    out. A real path that climbs only in the middle (`a/../b`) is fine;
  - *a symbol*: `*`, `~`, `<`, `>`, `=`, `^`, `\` or `|` that isn't Markdown formatting (`formatting.ts`; when in doubt, it
    isn't).

  Two kinds of text with a `/` aren't read as a path (`slashGroups.ts`), and every part is said:
  - *a pair* (`e/o`, `24/7`, `src/lib`), without the slash but with the number after a colon (`dev/prod:8080` is said
    "dev prod:8080"), also when a full stop or an ellipsis follows it (`sì/no.`, `km/h...`) and inside `_` or `__` used as
    italics or bold (`_e/o_`, `_A/B test_`), that is when the opening `_` has a closing one in the same paragraph; the `_`
    of a real name (`_drafts/a`, `open_turn/a`) has none. A part with a `.` or a `_` inside (`src/main.ts`, `a_b/c_d`)
    makes it a path;
  - *a relative group with a number at one end*: the first or the last part starts with a digit, also after a `v`, whatever
    follows it. It's said as written, with each `_` as a space: `3/4/2026`, which the voice reads as a date, `3-4/5/2026`,
    `1.5/2kg`, `v1.2/v1.3`, `HTTP/1.1`, `release/1.5.0-beta`. A real path such as `2026/04/note.md` or `docs/3-note.md` is
    then said in full too, which does no harm. One with `..` in the middle (`1/../b`) stays a path, since the dots aren't
    said.

  An address is still an address (`10.0.0.1/24`, `localhost/a.`, `localhost/a:80.`), and an absolute path is still a path
  (`/1/2/3`). Three or more words (`sì/no/forse`) can't be told from folders and stay a path. Of a real path only the last
  part is said, without line and column (`src/lib/voice/reader.ts:12` is said "reader.ts"), and that leaves nothing out.

  A change of form alone (paired bold, italics and strikethrough, headings, quotes, lists, tables with their dashed row,
  arrows, an emoji next to words, the last part of a real path) leaves nothing out. If something was, the app
  reads what it can, then says and shows that only the buttons confirm it; "conferma" repeats just that notice, "annulla"
  still works. If a sentence can't be spoken, the app skips the rest of the request, says and shows that it can't be confirmed by voice, and tries again
  only after the user does something, never by itself.
- *Announcements.* A task proposal that arrives during the conversation is announced at the first free moment: nobody speaks,
  nothing is being transcribed, corrected or answered, and no other request is open. It's the same in both modes, and while
  holding to talk the microphone stays off. Only proposals of visible workspaces created after the conversation started count,
  so a queue loaded late announces nothing old. They go one at a time, the oldest first, and the request is opened only when it's
  about to be read, so it doesn't expire while waiting. It's then read and decided like any other request; "annulla" closes
  the request and leaves the proposal pending.
  Each is announced once per conversation, even if opening it fails (the error goes to the log). If the user talks about
  something else or stops the voice, the request stays in the panel and isn't read again by itself, unlike those the user asked
  for; "conferma" or "annulla" then makes the app read it again before the word counts. If the proposal is decided elsewhere, the
  backend closes the request and the voice stops reading it; one closed before being read is never mentioned.
  Nothing goes through the model, and with the conversation closed nothing changes.
- *Silence.* Two minutes without speech close the conversation and turn the microphone off. Reading an announcement counts as
  speech; waiting for its answer doesn't.
- *Corrections.* What was understood is shown. "Correggi" stops listening and puts it in the text field; the new text is
  sent as `corrected`. Whatever was said before "Correggi" is ignored, even if its text arrives after listening again.

**What the assistant knows.** `assistant_ask` takes an `origin`. For a spoken question the app adds the workspace names that
resemble the words heard (`assistant/names.rs`), as hints: the text is never changed. A hotword list for the engine isn't used, since
the analysis measured the name matching and found it enough.

**Always visible.** While the microphone is on, the title bar shows state, level and "Spegni il microfono", with the panel
closed too. Screen-reader announcements of the answers are silent while the voice reads them.
Start from the panel, the palette or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Space</kbd>; the same keys with the app in the background
are optional, off by default, and the settings say if another app has taken them (`shortcut.rs`).

**Timing.** Measured on 2026-12-19 in the app (debug build, synthetic sentences in place of the microphone, muted output, no
build or test running, Claude Code as the assistant), from the end of the last word to the first sound of the answer:
**1.59 s median (1.51–1.76, 5 turns)**, against 1.83 s (1.65–2.04, 4 turns) of the prototype in
`docs/analisi/assistente-vocale.md` with the same early transcription, and 2.20 s without it. When the assistant uses a
tool the first sound came after 1.96 s (one turn; 2.92 and 4.98 s in the prototype), because the app says that it is
checking. The delay of the sound card is not included. Talking over an answer silenced it 0.34 s after the new sentence
began. Opening a conversation takes about 3 s; the first one after the app starts also checks the fingerprints of the
components.

### `transfer/` — moving the configuration to another PC

Settings → App → "Backup e trasferimento" writes the configuration to one file and reads it back on another PC.
The import writes configuration only: it runs no command and starts no task, agent, or terminal.

**What is in it** (`data_files.rs`). Every file and folder of the data folder is declared there as included or
excluded; a test scans the sources for `JsonFile`s and fails if one is missing from the table.

| Included | Excluded |
|---|---|
| workspaces with groups, archived state, rules, launches, repositories; the workspaces still waiting for a folder | tokens and passwords (keychain) |
| defaults of new workspaces, default launch, roles (`bots.json`), active agents, hours, search folders | the Telegram link (`telegram.json`): only the chosen alerts are exported |
| notification sounds (with the WAV files), dictation and voice settings, Headroom settings without the path of its executable | the engines and models of dictation and voice; the consent to the assistant, given on each PC |
| the user's skills | open sessions, scrollback, boards, Project data, attachments, logs, caches |
| per repository: the address of `origin` and the default branch | the projects' code; the configuration of Claude Code, Git, and `gh` |

**Format** (`bundle.rs`). A JSON file, `cli-companion-<date>.json`, at most 32 MiB:

| Field | Content |
|---|---|
| `format`, `version` | `cli-companion-config`, 1. A higher version is refused |
| `app_version`, `created_at`, `platform` | where it comes from |
| `files` | for each configuration file its `store/` envelope (`schema_version`, `data`): an old export goes through the migrations of that file, and a file newer than the app is refused |
| `telegram_alerts`, `sounds`, `skills` | the chosen alerts, the WAV files in base64, the skills with their files |
| `repositories` | by workspace id, the `repositories` to clone (`repo`, `address`, `branch`) and the reasons why something must be copied by hand (`manual`) |

- **Export** (`export.rs`, `git/link/sources.rs`, `suspects.rs`). The addresses are read at that moment, without
  credentials; one that still looks like it holds a token is left out, and the project is marked as to be copied by
  hand. Free text (rules, launches, commands, skills) is exported as written: what looks like a secret is listed by
  place, never by content. The file is read back before it is offered, and what is saved is what was shown.
- **Reading** is strict: size, counts, and lengths are capped, unknown files are refused, and every value goes
  through the same checks as the interface. One refused value refuses the file, and the error never quotes it: it
  names only the workspace, role, skill, or unknown setting to look at (`ValidationError::without_value`). File paths
  never come from the frontend: the dialogs open in Rust (`commands.rs`).
- **Service folders and nested repositories** are refused. The files of a repository cloned into `.git` would become
  the Git configuration of the folder around it, commands included, so no segment of a repository's or a
  workspace's folder may be `.git` or `.worktrees`, however Windows lets it be written
  (`validate::reaches_service_folder`). This also holds after changing a root or choosing another folder
  (`Place::checked`). Two repositories of a workspace can't share a folder or be one inside the other: a symbolic
  link in the first would take the second out of the project (`git/link/sources.rs`, `checked_repositories`).
- **Destinations of a clone** (`git/link/destination.rs`). `~/.config/git` is the global Git configuration: a
  repository cloned there would run its commands in every project. So a clone is refused, before anything is
  downloaded or written, when its folder goes through `.config` (`validate::reaches_config_folder`) or a service
  folder, both as written and after following the symbolic links and junctions of the part that already exists. It
  is also refused when the path goes through a link that sits inside a repository, because whoever wrote that
  repository chose where it leads, or through a link of a WSL distro seen from Windows (`\\wsl.localhost`), which
  Windows follows when it writes but can't resolve. The user's own links outside repositories, and a project nested
  in another one without links, are fine. All the folders of a project are checked before the first download, and
  each one again right before it is written. The rule is about cloning only: a project already in `.config` is
  exported, imported, and linked to its folder like any other.
- **Places** (`places.rs`, `plan.rs`). A root, a drive, or a distro can be changed for all its projects (the most
  specific root wins), or a single folder can be chosen. Each workspace then gets an outcome: folder found, to
  clone, to choose, already here. "Already here" means the same folder, or the same id and creation date. What
  can't exist on this system (WSL on Linux, a drive letter, a Windows shell) is reported and not applied.
- **Merge** (`merge.rs`, pure). With "merge", a general setting is taken only if here it is still the factory
  one, and roles, skills, and sounds already here stay; with "replace" the file wins. A workspace already here is
  kept unless the user asks to update it. An id used by something else is regenerated, and the launches that refer
  to a role follow it. Importing the same file again changes nothing.
- **Applying** (`apply.rs`, `backup.rs`). `AutomationState::change_configuration` holds the registry: with a running
  task it refuses, and afterwards the queues with ready tasks are paused, because their commands and permissions
  may have changed. The included files are first copied to `config-backups/<date>/` (the last 5 are kept) and
  `config-backups/in-progress` marks the import as unfinished. An error restores the copy, on disk and in memory; if
  the app closes halfway, `recover_at_startup` does it before any file is read.
- **Workspaces without a folder** (`pending.rs`, `pending_workspaces.json`) are not in the workspace list. They wait
  on the same page until the user clones the project, points at its folder, or removes them.
- **Cloning** (`git/link/clone.rs`) is asked for project by project and runs one at a time, with the `gh` account that
  can access each address. It writes only to a missing or empty folder: the clone is prepared in
  `.cli-companion-clone-<name>` next to it and takes its place with a single move, so an interrupted one never looks
  complete. No submodule is downloaded and no setup command runs. The folders are checked again before the first
  download, because `pending_workspaces.json` may hold entries imported by an older version. A failure or a refused
  destination leaves the workspace waiting, and another folder can be chosen.

## Frontend (`src/`)

### Structure and conventions

```text
src/
  App.tsx            composition: starts the background hooks and lays out the areas (titlebar, sidebar, workbench, statusbar)
  stores/            app state: one store per topic + pure transitions (tested with node --test)
  app/               backend event/action handlers: module functions that read the stores with getState()
  hooks/             shared hooks: useStore/useStores, useTauriEvent, initial load, session, shortcuts, ...
  lib/               pure, React-free logic: Tauri wrappers (tauri.ts), generic store (store.ts), errors, layout, ...
  components/        React components; a feature's hooks live next to its components
  bindings/          types generated from Rust (ts-rs): never modified by hand
```

- **Stores** (`lib/store.ts`, `stores/*.ts`). `createStore(initial)` is a minimal observable store
  (`getState`, `set`, `update`, `subscribe`; no notification if the state doesn't change by
  `Object.is`). Each `stores/` file has the state, the **pure transitions** (`(state, args) => state`,
  returning the same state when nothing changes, so the store doesn't notify), and a factory that
  binds them to a store (`workspacesStore`, `tabsStore`, `runtimeStore`, `layoutStore`, `boardsStore`,
  `projectsStore`, `configStore`, `uiStore`, `usageStore`, `paneDragStore`,
  `turnEndsStore`). The tabs' identity
  (`tabs.ts`) is separated from their volatile state (`tabRuntime.ts`: OSC title, agent state, worker
  metadata, busy), so a changing title doesn't redraw what depends only on the tab list.
  `selectors.ts` has the shared pure derivations (labels, aggregate states, title-bar tabs),
  `dashboard.ts` the terminals dashboard, `view.ts` what's shown instead of the terminals, and `session.ts` the pure part of persistence.
- **Reading in components** (`hooks/useStore.ts`). `useStore(store, selector?, isEqual?)` uses
  `useSyncExternalStore`: the component redraws only when the selection changes (`shallowEqual` for
  arrays and small objects); `useStores` derives a value from multiple stores keeping the reference
  stable. No component keeps copies of state.
- **Actions** (`app/actions/*.ts`, `app/events.ts`, `app/boards.ts`, `app/usage.ts`,
  `app/lifecycle.ts`, `app/sessionSaver.ts`). Module functions (so with a stable reference) that read
  with `getState()`, call `api`, and update the stores: open/close a tab (`tabs.ts`), move panes
  (`panes.ts`), change view (`view.ts`), the settings (`settings.ts`), the workspaces
  (`workspaces.ts`).
- **Backend events** (`hooks/useTauriEvent.ts`). `useTauriEvent(event, handler)` listens for the
  component's whole life with Tauri's `listen`; the handler sits in a ref (it changes at every render
  without re-registering the listener) and `startSubscription` (`lib/subscription.ts`) guarantees that
  a cleanup arriving before the promise resolves doesn't leave an orphan listener. Names and payloads
  are in `TauriEvents` (`lib/tauri.ts`). The coding-agent and automation events are registered once by
  `hooks/useAppEvents.ts` with the handlers of `app/events.ts`.
- **Errors** (`lib/errors.ts`). An error is never ignored: `report(scope, err, { notify? })` always
  writes it to the log and, with `notify: true`, shows it as a notice (`lib/notices.ts` →
  `components/NoticeCenter.tsx`), with the scope in Italian ("loading the built-in launches"). A
  genuinely ignorable error is declared with `ignoreError("reason")`, which requires the reason and
  leaves it in the debug log. Tauri commands reject with strings: `errorMessage` normalises them.
- **Hook convention**: the app's shared React hooks live in `src/hooks/`, a feature's hooks next to
  the feature's components (e.g. `components/tasks/useTaskPanelCollapsed.ts`); `src/lib/` holds only
  pure logic / non-React modules.
- **Modules importable from tests.** `lib/` and `stores/` are zero-dependency (no import of React,
  Tauri, or CSS) and import with the `.ts` extension and only `import type` from the bindings:
  `node --test tests/*.test.mjs` loads them directly with Node's type-stripping, without a bundler. The modules of `src/app/`
  import without extensions: `tests/support/appModules.mjs` resolves them and fakes the backend.
  The functions that touch the environment (clock, random, `localStorage`) receive it as an argument
  or wrap it in try/catch (`lib/browserStorage.ts`).

### Features and components

- **Bots**. Until 0.31 every tab received a name from a pool and a pixel-art avatar, with
  per-name custom images and the Office view. In 0.32 pool, avatars, images, and Office were removed
  (see [design/piano-ui-essenziale.html](design/piano-ui-essenziale.html)).
  **Settings › General › Bots** hosts the agent Bots (`settings/bots/`: `AgentBotsSection` list,
  `AgentBotRow`, `AgentBotEditor` with `BotAgentFields`). The form logic is pure in
  `lib/botEditor.ts` (`tests/bot-editor.test.mjs`): purpose, agent ("Follows the workspace" or a fixed
  agent), model (default, tier, or a concrete id only with a fixed agent), effort (only the levels
  declared by the agent; with "Follows the workspace" a note warns it's ignored elsewhere), and skill
  (`useBotSkills`: plugin and user). `general` can't be deleted or disabled; "Restore" brings a
  default back to its configuration (including `kinds`). `BotKindsField` chooses the Bot's **Task
  kinds** (Work, Review, Planning; none = "Interactive terminals only", never chosen for tasks);
  `Reviewer` and `Planner` are defaults with `[review]` and `[plan]` (details in BOARD.MD, "Bot task
  kinds"). Backend errors are attributed to the field (`fieldOfBackendError`).
  **Bots in tasks** (`lib/taskBot.ts`, `tests/task-bot.test.mjs`): `BotBadge` (the Bot's name) on
  `KanbanCard`, `ListRow`, `ProposalCard`, and `DetailFacts`; the "Bot" selector in `NewTaskDialog`
  and `DetailTaskFields` (`botOptions`: only the enabled Bots, plus the current Bot if no longer
  selectable; "No Bot" only for old tasks; `defaultBotChoice` preselects `general` if it runs the
  kind, otherwise the first Bot that runs it; changing the kind `botAfterKindChange` keeps the Bot or
  moves to the kind's default with a warning, and `botKindError` blocks submit if no enabled Bot runs
  the kind). The badge map (Review, Planning, verdict, E2E, Bot, Agent) in BOARD.MD, "Task badges".
  With a Bot the agent selector disappears (the agent is the Bot's), the model is an optional override
  for the Bot's agent, and changing the Bot clears the model (`botChange` in `lib/taskForm.ts`). The
  backend resolves the snapshot's agent, model, effort, and skill at save, not the UI.
- `lib/layout.ts`: pure zero-dependency functions, tested by `tests/layout.test.mjs`.
  `gridRects(n)` = the automatic grid (cols = ceil(sqrt n), rows = ceil(n/cols), the incomplete last
  row widened to full width, rectangles in %), `reorderIds`, and the group state transitions
  (`openTab`, `closeTabIn`, `selectGroup`, `setActivePane`, `toggleMaximize`, `reorderTabs`,
  `computePaneLayouts`).
- **Groups per workspace**: the title bar has a tab per workspace with at least one terminal (name,
  number of terminals, aggregate state: ❗ > ✓ > yellow dot). Order = first open; opening a terminal
  activates its group; clicking a Sidebar card (not its buttons) selects the group; closing the last
  terminal makes the group disappear and selects another.
- **Panes**: every terminal has a thin header (label, state, maximise, close; `PaneHeader.tsx`).
  Clicking anywhere in the pane = active pane + xterm focus (in the Chat view the composer's, or the
  terminal pane's if clicked). If the terminal's agent declares
  `chat-bridge` the header shows the "Terminal | Chat" selector (see "A tab's chat"). Dragging the
  header onto another pane of the same group (HTML5 DnD, hence `dragDropEnabled: false` in
  `tauri.conf.json`) moves it to that position. Maximise: the button, a header double-click, or
  Ctrl+Shift+M (a capture listener on `window`; no Esc, the CLIs need it); per group, the other panes
  stay alive and hidden.
- **Terminals dashboard**: the "Terminali" item at the top of the sidebar (with the number of running terminals) and
  of the command palette opens one page with the live terminals of every non-archived workspace, workers' included.
  It replaces the old pinned "Global view". It is not a copy: it's the same `TerminalView`s with another rectangle.
  - *List and order* (`dashboardTerminals` in `stores/dashboard.ts`, `tests/stores-dashboard.test.mjs`): workspaces
    in sidebar order (groups included), then each one's panes in their own order, the user's before the workers'. A
    state change never reorders. Chat drafts not started yet (`pendingLaunch`) are left out.
  - *Grid* (`lib/dashboardGrid.ts`, `tests/dashboard-grid.test.mjs`): the automatic grid while every pane keeps
    `MIN_PANE_WIDTH` × `MIN_PANE_HEIGHT` (about 80 columns), otherwise as many columns as fit and a page that scrolls.
    When the grid changes, `followScroll` keeps the pane with the keyboard still on the screen.
  - *Own state* (`dashboardStore`, in memory only): active pane, maximised pane, panes showing the chat. The layout of
    the workspaces is never touched: `app/actions/panes.ts` sends each action to the view that is open. Nobody has
    the keyboard until the user picks a pane, and closing that terminal doesn't pass it to another one.
  - *Use*: a click gives the keyboard to one pane; Ctrl+Shift+PageDown / PageUp move to the next or previous one and
    reveal it; Ctrl+Shift+M, the header's double-click and the ⋯ menu maximise; "Apri nel workspace" in the ⋯ menu
    goes to the session in its workspace. Headers aren't draggable here. The wheel over a terminal always belongs to
    the terminal (`useWheelGuard.ts`); the page scrolls over the headers, with its scrollbar and with the two
    buttons of `DashboardBar.tsx`.
  - *View*: the terminal, even for the tabs that show the chat in their workspace. The Chat · Terminale choice made
    here is only valid here.
  - *Calculation* (`app/dashboard.ts`): shared by all the panes and redone only when the tabs, the layout, the
    workspaces or the dashboard's state change; each pane reads just its own rectangle (`useShownPane`), so an agent
    changing state redraws only its pane.
  - The saved navigation can hold `terminals`, but the app always restarts on the Home.
- **No remounting**: all the `TerminalView`s of all the groups are direct children of a single
  container, with `key` = tabId and in creation order. Reorder, group change, maximise, and restore
  change only the style (rectangle in % / `display: none`), never the DOM tree: unmounting a
  `TerminalView` closes the pty. `active` = visible (active group and not hidden by a maximise),
  `focused` = receives the keyboard.
- **Persistence** (`lib/session.ts`, zero-dependency, `tests/session.test.mjs`; the pure part of tab
  save/restore is in `stores/session.ts`, the debounce in `app/sessionSaver.ts`, the link to the
  backend and to window close in `hooks/useSessionPersistence.ts`): schema `{ version: 1,
  activeWorkspaceId, groups: [{ workspaceId, order, activeTabId, maximizedTabId }], tabs: [{ tabId,
  workspaceId, launchId?, command, title?, agentId?, agentSessionId?, botName? }] }` (`botName`
  optional, no version bump). Saved with a 500 ms debounce at every change and at close
  (`onCloseRequested`, with a 3 s cap). `parseSession` tolerates garbage, unknown versions, invalid
  ids, and tabs of vanished workspaces (it discards them, rebuilding the groups). At first launch
  after loading the workspaces the tabs are recreated with the same tabIds: every `TerminalView`
  first writes the saved history and the `— session restored —` line, then starts the pty. The command
  is `restoreCommand(tab)`: with a valid `agentSessionId` and a `claude`/`claude.exe` command it's the
  original command without `--resume/-r/--continue/-c` plus `--resume <id>`; with an id but without a
  claude command it's `claude --resume <id>`; otherwise the original command. Then `prune_scrollback`.
- **Scrollback**: `@xterm/addon-serialize` (last 2000 lines with colours, no alternate buffer or
  modes) saved ~5 s after output and at app close; deleted at tab close (even if the shell exits on
  its own).
- **Undecorated window** (`decorations: false`, `shadow: true`; the border resize is handled by tao):
  `components/TitleBar.tsx` (44px) has the logo, the group tabs (the
  workspaces; the active tab fused with the content below, orange tint if an answer is needed;
  horizontal scroll on overflow) and the minimise / maximise-restore / close buttons (46px, close
  red). The free zones are `data-tauri-drag-region` (drag; double-click = maximise); the controls
  aren't. Close uses `close()`, so it goes through the `onCloseRequested` registered by
  `hooks/useSessionPersistence.ts` (`flushBeforeExit`: saves session and scrollback), never a direct
  `destroy()`. Capabilities: `core:window:allow-{minimize, toggle-maximize, close, start-dragging,
  is-maximized}`.
- `components/WorkspaceSearchField.tsx`: the "Cerca workspace…" field under the sidebar header and next to
  the "Workspace" title of the Home (`shell/HomeView.tsx`), each with its own search
  (`hooks/useWorkspaceSearch.ts`). It filters as you type by workspace name, folder name (the last path
  segment, not the whole path: "projects" would match everything), git user, or group, ignoring case and accents
  and keeping the user's order (`lib/workspaceSearch.ts`; words and normalisation in `lib/textSearch.ts`, shared with
  the command palette). Enter opens the first workspace shown, Esc or the × clears the field; without
  workspaces the field is not shown. `components/WorkspaceSearchBar.tsx` puts it next to the filter menu
  (`components/WorkspaceFilterMenu.tsx`, one group per kind of filter): "Al lavoro o finiti da poco" keeps
  the workspaces with an activity dot, whatever its state; "Utenti" lists the git users found in the
  workspaces, with multiple choice (a workspace of any of them), plus "Senza utente" (read and without a
  user; a workspace not read yet matches no choice). Filters (`lib/workspaceFilters.ts`,
  `tests/workspace-filters.test.mjs`) combine with the text, are independent between sidebar and Home, and
  are not saved; while one is on, the button is highlighted and a chip under the field removes it. A chosen
  user that no workspace has any more stays in the menu ("non più presente") and among the chips, and the
  empty list says so. Dragging a row with a filter on reorders the full list: only the dragged workspace
  moves, the hidden ones keep their order.
- **Workspace groups** (`lib/workspaceGroups.ts`, `tests/workspace-groups.test.mjs`): `workspaceBlocks` turns the
  list into blocks, each group standing where its first non-archived member is. A block keeps all its members (for
  the icon, the dot and the counters) apart from those to list, which pass search and filters; a group without
  results disappears. Archived workspaces keep their group but don't keep it visible.
  - Sidebar (`sidebar/GroupSection.tsx`): the header opens and closes the group and has the "⋯" menu (Rename, with
    a confirmation to merge when the name belongs to another group, and Dissolve); closed, it also shows how many
    workspaces it has and how many things await the user, and is highlighted if it contains the workspace on
    screen. The closed groups are in `stores/nav.ts` (`closedGroups`, saved with the session; a new group starts
    open). While a search or a filter is on, every group is shown open and the header can't close it: the saved
    state doesn't change. The button next to "+" in the "Workspace" header (`sidebar/GroupsToggle.tsx`,
    `toggleAllGroups` in `stores/nav.ts`) opens all the groups if at least one is closed, otherwise closes them all;
    the workspaces inside stay open or closed as they were. It is hidden without groups, and disabled, with the
    reason in its tooltip, while a search or a filter is on. Opening a workspace from anywhere (`revealWorkspace`
    in `app/actions/view.ts`) opens its group.
  - A workspace changes group from "Gruppo" in its "⋯" menu (`sidebar/GroupSubmenu.tsx`). "Nuovo gruppo…" opens
    `components/NewGroupDialog.tsx`, which preselects the workspaces whose name starts with the text typed; a manual
    choice always wins.
  - Dragging (`planMove` in `lib/workspaceOrder.ts`, `tests/workspace-order.test.mjs`; handlers in
    `sidebar/useWorkspaceReorder.ts`): next to a workspace, the dragged one takes its group, or none; on a header it
    goes before the group (upper third) or into it; below the last row it goes last, outside any group. A group is
    dragged by its header, whole, and never enters another one.
  - Home (`shell/WorkspaceSections.tsx`): one section per group, then "Altri workspace"; without groups, just the
    grid. The Home has no maximum width: wider windows get more columns of cards, and in "Sessioni attive" the
    session name takes the space the other columns leave.
- **Workspace activity dot** (`lib/workspaceActivity.ts`, `tests/workspace-activity.test.mjs`): the same
  rule in the sidebar rows, the Home cards, and the filter. The first true condition wins:
  `just-finished` (something ended less than 5 minutes ago, even if other work is going on: green, ringed,
  pulsing), `working` (a `running` task, or a session with tone `run` or `wait`: solid green, never
  pulsing), `recently-finished` (something ended less than 24 hours ago: yellow, hollow), otherwise no dot.
  "Ended" means a `done` task or a coding agent's turn concluded in a manual session; failed tasks don't
  count, and in a worker's tab only the task's outcome does. The end of a manual turn is recorded by
  `app/events.ts` in `stores/turnEnds.ts`, per workspace and in memory only: it survives the closing of the
  session, not a restart of the app. `activitySignals` derives from the stores what doesn't depend on the
  time (`working`, `finishedAt`) and `activityState(signal, now)` applies the rule, so the dot also changes
  when a threshold expires, at the next tick of `usePanelNow` (30 s). `hooks/useWorkspaceActivity.ts` shares
  one computation among all the rows and gives each a stable signal. `components/ActivityDot.tsx` always
  has a tooltip and an accessible label ("Al lavoro", "Finito 2 min fa"); the shapes differ as well as the
  colours, and with `prefers-reduced-motion` the ring stays and the pulse stops. The colours
  (`--activity-live`, `--activity-recent`) belong to the workspace dot only: those of sessions and tasks
  (`lib/status.ts`, `StatusDot.tsx`) are separate. In a Home card a running task shows its word without a
  dot, to avoid two dots of different colours for the same state. `sidebar/StatusLegend.tsx` explains both
  families.
- **Group activity dot** (`lib/groupActivity.ts`, `tests/group-activity.test.mjs`): in the group's header, in the
  sidebar (open or closed) and on the Home. It sums up the dots of all its non-archived workspaces, hidden ones
  included, and the first state present wins in this order: `working`, `just-finished`, `recently-finished`. It is
  deliberately not the order of the single workspace, where `just-finished` comes first: of a group, what matters
  most is whether work is still going on. The tooltip and the accessible label count the workspaces in each state
  ("2 workspace al lavoro, 1 appena finito").
- **Git user of a workspace** (`components/WorkspaceUserLabel.tsx`): the identity git actually uses in that
  folder, `includeIf` included, under the name in the sidebar row, at the bottom of the Home card, and as a
  chip in the workspace header. A verified login is written `@login`; a `user.name` that matches no known
  account is in italics without the at sign ("identità git" in the filter menu). Several users: the first one
  and "+N". The tooltip says where each comes from and, with several repositories, in which ones
  (`lib/workspaceUsers.ts`, `tests/workspace-users.test.mjs`).
  - Rule (`src-tauri/src/git/identity.rs`): the account chosen when linking the repository
    (`cli-companion.account`); then `github.user`; then the login in an
    `...@users.noreply.github.com` email; then `user.name` if it equals, ignoring case, an account known to
    `gh auth status --json hosts`; otherwise `user.name` as an unverified identity. The active `gh` account is
    never used: it is global and says nothing about the project. Nor is the remote's host: it may be an SSH
    alias. Only those four keys are read, never the whole configuration. The email doesn't leave the module,
    not even in an error, and a `user.name` containing an address is not shown.
  - Repositories (`git/workspace_identities.rs`, command `git_identities`): the root or, if it isn't inside a
    repository, the detected ones (`Host::list_repos`), so a workspace can have several users. `git rev-parse`
    comes before `git config`, which outside a repository would answer with the global identity. An unreadable
    repository is logged and doesn't hide the others.
  - `gh` accounts (`git/gh_accounts.rs`): logins only, without `--show-token`, read when a `user.name` has to
    be compared, once per environment (Windows or distro) and shared by concurrent requests, for 5 minutes.
    `gh` missing, old, or logged out means no accounts, not an error. Everything is read-only.
  - Reads (`app/gitIdentities.ts`, `hooks/useGitIdentitySync.ts`, `stores/gitIdentities.ts`): at startup, when
    the list or a workspace's folder changes (`visibleFoldersKey`: only the new or moved ones), and on focus
    for data older than 10 minutes, and right after linking a repository (`refreshIdentities`); at most 4 workspaces at a time (`createConcurrencyLimit` in
    `lib/gitRefresh.ts`, where `planFolderReads` decides what to read).
- `components/sidebar/Sidebar.tsx` (260px; `AppSidebar.tsx` mounts it): a "WORKSPACE" header + "+"
  (add workspace) and the search field; a row = environment chip (`WIN`/`WSL`), name, mono path. The non-active rows are
  compact (on hover: "+" new terminal, folder, the "⋯" menu); the selected workspace is a card with
  the list of its terminals (state, label, pin; click uses `focusTab`) and the split "+ Terminal"
  button (default launch) with a caret for the launches menu. The "⋯" menu: launches, "Manage
  launches…", Rename, "Change folder…" (`WorkspaceLocationDialog`, the location choice shared with the
  add dialog in `components/workspace-location/`), Group, Archive, Delete (`DropdownMenu modal={false}`; the
  Settings open with a `setTimeout` on menu close). Inline rename, delete with double confirmation.
  Footer: Settings (an accent dot if there's an update) and version (`getVersion()`). Until 0.31 there
  were also the "Office" button and, with the Agents HUB on, the worlds bar (Terminals and HUB,
  Ctrl+Shift+H): in 0.32 they were removed with the HUB and the Office (see
  [design/piano-ui-essenziale.html](design/piano-ui-essenziale.html)).
- `components/PaneHeader.tsx` (38px): state, title, agent, branch and time; the Chat · Terminale selector, the
  files button and the ⋯ menu (`PaneMenu.tsx`) with the pane's actions. In the terminals dashboard (`project`) the
  project's icon and name come first, then the title: in narrow panes agent, branch, time and the buttons' labels
  give way before them, the full text is in the tooltip, and a session that awaits the user has an amber header and
  border. The pane area on `--pane-area` with a 6px margin; the
  active pane with an accent border; the drag target dashed with "Drop here to move"; the empty state
  with the logo. Still valid: the `TerminalView`s are direct children of a single fixed container.
- `components/StatusBar.tsx` (26px): "N terminals", "K awaiting an answer", and, on the right, the
  environments with the installed package (`installedAgentsSummary`) of only the enabled integrations.
  The integrations are in `configStore.integrations` (`integrations_list` launches processes: read at
  startup by `useIntegrationsSync`, reread at every `integrations-changed` event and after
  install/remove, see `src/app/actions/integrations.ts`); the components read the selectors
  `enabledIntegrations`, `defaultIntegration`, and `enabledEnvs`, never the raw list.
- **Theme and brand**: a single dark theme in `src/index.css` (palette `base`, `surface`,
  `surface-2`, `border-strong`, `text-secondary`, `faint` (decorative only), `pane-area`,
  `pane-header`, states `status-running/attention/finished`, workspace activity
  `activity-live/activity-recent`), bundled Geist / Geist Mono fonts
  (offline), the "C" logo in `components/Logo.tsx` (icons in `src-tauri/icons`, sources in
  `icons/source`).
- `components/AddWorkspaceDialog.tsx`: a modal with a Windows/WSL toggle, empty at every opening. Local
  environment: first the projects not added yet (`new-projects/NewProjectPicker.tsx`), one alphabetical
  list for all the search folders with a filter; choosing one fills in folder and name, both editable. The
  search restarts at every opening and with "Aggiorna", never in the background; each folder shows its own
  progress or error. State in `stores/projectDiscovery.ts`, actions in `app/actions/projectDiscovery.ts`,
  order and messages in `lib/newProjects.ts` (`tests/new-projects.test.mjs`). The search folders are edited
  here and in App › Workspace (`settings/SearchFoldersGroup.tsx`) with the same
  `new-projects/SearchFolderList.tsx`. Below, the native folder
  picker (`@tauri-apps/plugin-dialog`) or a manual path. WSL: a distro list with async loading, a path
  input with a "Verify" button and "Browse" (starting from `\\wsl$\<distro>`). The pasted, chosen, or
  typed path goes through `toWslPath` (`lib/wslPath.ts`, `tests/wsl-path.test.mjs`): backslash →
  slash, `\\wsl.localhost\<distro>\...` → Linux path and selected distro, `C:\...` → `/mnt/c/...`.
  "Repository Git (opzionale)" shows what the folder is linked to and can link it. Adding and linking are two
  steps: if the second fails, the workspace stays and the dialog offers only to retry the link or close.
- `components/git-link/`: the link of a folder, shared by the add dialog and Workspace › Repository
  (`settings/RepoLinkSection.tsx`). `FolderLinks.tsx` lists the repositories with address and user; `LinkForm.tsx`
  has the three ways (address, choice from GitHub, creation) and the confirmation with the old and the new address.
  `useFolderLinkChoice.ts` reads the folder and holds the draft, `useConnectRepository.ts` runs and cancels. Rules
  and texts in `lib/gitLink.ts` (`tests/git-link.test.mjs`), actions in `app/actions/gitLink.ts`.
- `components/assistant/`: the assistant's panel, a sibling of the main area that takes its space without covering it.
  It opens from the title bar, the palette and Ctrl+Shift+A (not with a dialog open); Esc stops the answer, or closes the
  panel and gives the keyboard back. `AssistantConsent` before the first use, `AssistantConversation`,
  `AssistantRequestCard` (Conferma · Annulla), `AssistantComposer`. The model's text is shown as plain text, never as
  HTML or links. A hidden `role="status"` announces finished answers and requests, not the pieces. Pure rules in
  `lib/assistant.ts`, state in `stores/assistant.ts` (`tests/assistant.test.mjs`), actions in `app/actions/assistant.ts`.
  `VoiceBar` (start, state, what was understood, "Correggi") and `VoiceIndicator` (title bar) show the voice conversation: rules in
  `lib/voice/`, state in `stores/voice.ts`, browser audio in `app/voice/`, actions in `app/actions/voice.ts` and `voiceSetup.ts`
  (`tests/voice-*.test.mjs`).
- `components/SettingsDialog.tsx`: a dialog with the App · Workspace switch and the pages of the
  chosen scope (defined in `lib/settingsPages.ts`, tested by `tests/settings-pages.test.mjs`). The
  requested page and workspace are in `uiStore.settings` (`openSettings(tab, workspaceId)`). App:
  General (default launch, notifications with test, usage limits, the assistant's consent, voice conversation, voice dictation, sounds), Agents
  (`settings/IntegrationsPage.tsx`: one box per agent with active, default, and, per environment,
  Install/Update; under "Advanced", Headroom), Roles (`settings/bots/`), Schedule, Workspace
  (`settings/WorkspacesPage.tsx`: the defaults for new workspaces, the folders searched for new projects, then all the workspaces, archived ones too; with at least one archived, the palette has an entry that opens it), Telegram (`settings/TelegramPage.tsx`),
  Backup and transfer (`settings/TransferPage.tsx`), Updates. Workspace: General
  (name, folder, shell, archive, remove), Sessions, Automation, Delivery (with the Plan), Repository. Single save: every change saves itself (switches
  and choices on change, text fields on field exit with `settings/SaveFields.tsx`) and goes through
  `trackSave` (`app/actions/settingsSave.ts`, state in `stores/settingsSave.ts`, rules in
  `lib/settingsSave.ts`, test `tests/settings-save.test.mjs`): a single "Saved" confirmation
  (`settings/SaveStatus.tsx`) at the top of the page, which also shows the error. No page has a Save
  button; the switches are `ui/switch.tsx`.
  - Backup and transfer (`settings/transfer/`, also reachable from the palette): the preview of an export, the one of
    an import (folders, outcome of each workspace, commands and permissions), the summary, and the workspaces to
    complete. Choices and texts in `lib/transfer.ts`, state in `stores/transfer.ts` (`tests/transfer.test.mjs`),
    actions in `app/actions/transfer.ts`. Every choice asks the backend for a new plan, and the answer to a
    superseded choice is discarded. Clones are queued in the store, so they go on with the Settings closed. Nothing
    here goes through `trackSave`: an import is confirmed, not saved as you type.
  - Workspace order (`settingsWorkspaces` in `lib/settingsWorkspaces.ts`, `tests/settings-workspaces.test.mjs`): the
    drop-down of the Workspace scope (`settings/WorkspaceSelect.tsx`) and the App › Workspace page list the workspaces
    alphabetically, not in the user's order. A group counts with its name, in one sequence with the workspaces
    without a group, and its members are alphabetical too. The archived ones are all at the end, under "Archiviati",
    even those with a group, and on the page their row names the group they will go back to. Italian collation,
    ignoring case and accents, with numbers in natural order; equal names are ordered by id. It is display only: the
    saved order, the sidebar, and the Home don't change, and the workspace selected on opening doesn't depend on it.
- `lib/agents.ts`: pure zero-dependency logic (environment labels, the per-tab agent state machine,
  notification texts), tested by `tests/agents.test.mjs`; `lib/integrations.ts` (contract labels,
  per-environment state and actions, enabled/default, disable impact), tested by
  `tests/integrations.test.mjs`. Per-tab state in `stores/tabRuntime.ts` (`agent` field, key =
  `tab_id`, updated by `app/events.ts`): `session-start` marks the tab as an agent (idle) and saves
  `agentSessionId`; Enter -> running; `finished` -> ✓; `needs-input` -> ❗; any input removes it. For
  agent tabs it replaces the busy/idle dot. Events with a `tab_id` without a tab are ignored (except
  `test`: sound only). Sounds in `notifySound.ts` (`playDing`, `playAttention`); with the window
  unfocused also a system notification (`systemNotify.ts`, `tauri-plugin-notification`).
- **Automatic sessions** (`lib/automation.ts`, zero-dependency, `tests/automation.test.mjs`):
  status labels/colours, tooltips, automatic tab filter. `app/events.ts` handles `automation-spawn`
  (opens the tab with `startCommand` = launch command, `cwd`, and `automation` in `tabRuntime` with
  title/state; uses `openTabBackground` of `layout.ts`, which adds the pane to the workspace's group
  without changing the active group or focus), `automation-close` (the same path as `closeTab`), and
  `automation-update` (state and last report); on closing an automatic tab it calls
  `automation_tab_closed`. At startup `automation_sessions()` realigns the state. `PaneHeader` shows
  the AUTO badge (INTAKE for tabs started by a Bot with the Task Intake skill) and the status word.
  Automatic tabs are excluded from session and scrollback save and aren't restored.
- **Tasks Manager** (`components/tasks/`, `lib/board.ts`, `lib/boardLayout.ts`,
  `hooks/useBoards.ts`, `stores/boards.ts`): `lib/board.ts` (zero-dependency, tested) has the contract
  types (`BoardView`, `Task`, `Proposal`, `Delivery`), the five states (+ "Needs attention" and
  "Awaiting an answer", for a task with a pending question: the `question` state of `displayStatus`,
  distinct from attention) with labels and colours, selectors, search/filters, duration and delivery
  formats, `mergeBoard` for `rev`. `useBoardsSync` (mounted by `App`) loads `board_get` and listens
  for `board-update`, `useTaskNotify` listens for `task-notify` (system notification); the components
  call `api` and pass the returned `BoardView` to `storeBoard` (`app/boards.ts`, which writes into
  `boardsStore`: an older `rev` doesn't replace the known one). The task actions show the buttons from
  the view's `allowed_actions`, `can_edit`, and `can_reorder`: the frontend has no transition table of
  its own. `TaskPanel` / `GlobalTaskPanel` sit to the left of the terminal grid (compressed/expanded
  per workspace in localStorage, `lib/taskPanelPrefs.ts`; active tab and width per workspace and tab,
  `lib/taskPanelView.ts`; the tabs register in `components/tasks/panelTabRegistry.tsx`). The **Git** tab
  (`components/git/GitTab.tsx`, read-only, only in the workspace panel) has the Commit | Branch | PR
  sub-views: the history is paged by 50 (`useGitLog`), virtualised at fixed rows (`CommitList`,
  `lib/virtualWindow.ts`) with the SVG mini-graph computed by `lib/gitGraph.ts`; `lib/gitTaskLinks.ts`
  links commits and `task/<id>` branches to the task (and its bot), `lib/gitBranches.ts` groups the
  branches and builds the filter, `lib/gitPullRequests.ts` the check, review, and empty-state texts
  (`gh` absent, not authenticated, no GitHub remote, `local_merge` delivery). A click on a commit
  widens the panel (`setWidth` of the tab context) and shows message, files, and diff on the right
  (`CommitDetail`); multiple repositories in the workspace: a selector on top. The root's open-PR
  count is `gitStore`'s; "Refresh" rereads history, branches, and PRs skipping the backend's 60 s
  cache (`app/git.ts::refreshOpenPullRequests`). The **File** tab (`components/files/FileTab.tsx`,
  read-only, only in the workspace panel) shows the tree of every repository's checkout or of an
  active task's worktree (View selector): folders are read one at a time (`useFileTree`,
  `files_list`), the rows are virtualised (`hooks/useWindowedList.ts`), `lib/fileTree.ts` builds the
  rows and applies the filter, `lib/fileGit.ts` propagates the git badges to folders,
  `lib/fileTreeNav.ts` handles the arrows. A click on a file widens the panel and shows the preview
  (`FilePreview`, `files_read`); copy path, open, and show in folder go through the backend
  (`files_open`); "Open" is disabled for the types the backend doesn't open (`openable` of
  `files_read`). `TasksManager` (Ctrl+Shift+B or the sidebar's "Tasks" button) covers panel and grid:
  the `TerminalView`s stay mounted (the DOM rule above). `DependencyGraph` = React Flow
  (`@xyflow/react`) + auto-layout with `@dagrejs/dagre` (`boardLayout.ts`). "Task Intake" (`openIntake`
  in `app/actions/tabs.ts`) opens a new tab of the first enabled Bot with the `task-intake` skill
  (`spawnBotFromMenu`) at every request (several chats in parallel); `isIntakeLaunch(launchId,
  agentBots)` (`lib/automation.ts`) is true when the tab's Bot (`bot:<id>`) has that skill
  (`INTAKE_SKILL`), and drives `PaneHeader`'s INTAKE badge (prop `intake`, `tabBadge({automation,
  intake})`). In the config store `sharedLaunchesFor(s, ws)` (built-ins + workspace Bot launches) and
  `defaultLaunchFor(s, ws)` replace `agentLaunches`/`launchesFor`; `spawnTab` with a Bot default
  launch goes through `spawnBotFromMenu`, and the settings pages offer the Bots in a "Bots" group
  (`components/settings/DefaultLaunchOptions.tsx`). The tabs restored with an old `launchId`
  `builtin:preset:*` are mapped at read (`lib/legacyLaunch.ts::currentLaunchId`, used by
  `lib/session.ts`); the saved restore command doesn't change. Details in [BOARD.MD](BOARD.MD).
- **Project** (`components/project/`, `lib/project.ts`, `lib/projectOps.ts`, `hooks/useProject.ts`,
  `stores/project.ts`, `app/project.ts`; backend in `project/`, interface described in
  [PROJECT.MD](PROJECT.MD), "Interface"). Only with `Workspace.project_enabled`: when off nothing is
  read, shown, or listened to, so the interface is identical to before. `useProjectSync` (mounted by
  `App`) loads `project_get` for the workspaces that have it enabled (and again when it's re-enabled)
  and listens for `project-update`; `storeProject` (`app/project.ts`) writes into `projectsStore`,
  where a `ProjectView` with an `updated_at` older than the known one doesn't replace it.
  `useProjectOf` / `useProjectProposals` read it (the proposals are empty with the Project off). The
  pure logic is in `lib/project.ts` (goal progress with the same rule as `TaskLinks::progress`,
  roadmap grouping, lateness, filtered backlog, decisions, history, labels) and `lib/projectOps.ts`
  (the operations of a proposal in Italian and the replans), covered by `tests/project*.test.mjs`.
  `TasksManager` adds the `project` view (`availableViews` / `effectiveView` in `lib/taskViews.ts`: a
  remembered but no-longer-available view falls back to Kanban) with `ProjectOverview`: proposals,
  `ProjectRoadmap`, `ProjectBacklog` (with the `BacklogAddForm` and "Close"), `ProjectDecisions`,
  `ProjectHistory`, or `ProjectEmpty`, whose button opens a Project Manager tab (`openProjectManager`
  in `app/actions/tabs.ts`, like `openIntake`, with `isProjectManagerLaunch`). The goal chips
  (`GoalChip`) on a task's card, row, and detail read `GoalLinksContext`, which the manager provides
  only with the Project on; the click opens the Project view and brings the goal into view. Pending
  proposals also appear in "Needs you" (`needsYou(board, projectProposals)`, `project` entry). The
  switch is in `components/settings/DeliveryPage.tsx` (Plan row). The UI doesn't modify roadmap,
  milestones, goals, or decisions: it adds and closes backlog items and decides proposals.
- `components/ui/dropdown-menu.tsx`: a shadcn wrapper of Radix, used by the workspace card's "⋯"
  menu.
- `lib/launch.ts`: pure zero-dependency functions (sanitise, trigger, pty input with
  <del>, timing constants, `defaultLaunch`), covered by `tests/launch.test.mjs`.
- `components/TerminalView.tsx`: one xterm instance per tab, with its frame (absolute position from
  `rect`, header, highlighted border when active). The launch command (captured at mount,
  `initialCommand`) is injected via `pty_write` at the shell's first output + 150 ms, with a 2.5 s
  fallback for cold starts; a single injection per tab, timers cleaned at unmount.
  - The Campbell theme in `src/lib/terminalTheme.ts` (the same 16 ANSI as Windows Terminal); the
    xterm host is an inner div without padding (FitAddon measures the container: outer padding would
    push the last line out of view). Recovery refit after the spawn and when fonts are ready.
  - The spawn happens at mount; inactive tabs stay mounted but hidden (`display: none`) so as not to
    lose the shell's state; every visible pane fits (`fit()` + `pty_resize`) when its rectangle
    changes.
  - `ResizeObserver` + the "active again" event keep xterm and PTY sizes in sync through one shared queue
    (`lib/fitBatch.ts`, instance in `app/fitBatch.ts`, `tests/fit-batch.test.mjs`): it measures all the panes
    first and then resizes them, at most every 100 ms, and `pty_resize` is sent only if rows or columns changed.
  - xterm draws with its DOM renderer: no WebGL contexts, so no limit on how many terminals are on screen together.
    A pane scrolled out of view stops painting but keeps receiving its output.
  - Full cleanup at unmount (unlisten, `dispose`, session release).
  - The tab's session goes through `ptyKeeper` (`lib/ptyKeeper.ts`, instance in `app/ptyKeeper.ts`,
    tests in `tests/pty-keeper.test.mjs`): at unmount the close (`pty_close`) is deferred one event
    loop round and a remount of the same tab meanwhile (StrictMode's double-mount in dev, Fast
    Refresh) resumes the same shell, with the output arrived in between and the launch command
    injected once. Before, the second spawn found the tab's slot still reserved by the first, in
    flight ("the tab already has a session") and the first, discarded, closed its shell: a tab
    without a terminal and, for a worker, backend-prepared variables already consumed. A new spawn of
    a tab only starts once the previous close finished. The backend doesn't change: within the
    frontend's life the session ids are known by the frontend, which reattaches without an extra
    command.

## Known choices and limits

- Only Windows + WSL for now: the WSL/PTY code is Windows-first (`wsl.exe`, ConPTY via portable-pty).
- The boards are JSON files per workspace (`boards/`), like the workspace list, on the same `store/`;
  the concluded tasks beyond the 200 most recent move to a `.jsonl` archive the app doesn't reread.
- The schedule is a separate file (`schedule.json`): the windows are global, each workspace chooses
  whether to respect them (`use_schedule`).
- JSON instead of SQLite: adequate for a few hundred workspaces; persistence is isolated in `store/`
  and in its users (`workspaces/store.rs`, `board/persist.rs`), so it's migratable in the future.
- No data encryption: the paths are local, non-sensitive data. The hooks' and MCP's local channel is
  instead authenticated per session (a random secret per terminal, `automation/auth.rs`) and listens
  only on `127.0.0.1`.
- Downgrade unsupported: a file with an envelope read by an earlier version is set aside as corrupt
  (see "`store/`").
- The Telegram link lives inside the app: with the app closed or the PC off there are no alerts, and
  the commands sent meanwhile are skipped. One bot and one account. After a restart the buttons already
  sent no longer work: `/attesa` and `/coda` send new ones. The session chosen for the chat is forgotten too,
  and a reply still awaited isn't sent: it is in the app.
- The assistant's agent runs on the app's own system, not in a WSL distro. Its conversation ends with the app; with
  OpenCode, which always saves its sessions, one interrupted by a crash stays in its archive until the assistant is
  opened again.
- Voice dictation is Windows-only: the app pins only the official Windows x64 build of whisper.cpp.
- The voice conversation is Windows-only too, for its engine and for the voice. A very short "Sì" is often
  misheard; the words that decide, "conferma" and "annulla", are not.
- JS bundle ~1.2 MB (React, xterm.js, React Flow): acceptable for a desktop app, code-splitting worth
  evaluating if it grows.

## Useful commands

- `npm run tauri dev` — start the app in development
- `npm run build` — typecheck + frontend build
- `cargo check` (in `src-tauri/`) — backend typecheck
- All the others (lint, format, typecheck, test, bindings, bump) are listed in
  [CONTRIBUTING.md](../CONTRIBUTING.md).
